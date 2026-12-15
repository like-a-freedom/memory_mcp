//! Locate a compact cluster of search terms in the original text.
use super::{has_ascii_digit, observation_literal_pattern};
use crate::shared::search::word_stem;
use std::collections::{HashMap, HashSet, VecDeque};

pub(in crate::memory) struct PreviewTerms {
    all: HashSet<String>,
    required: HashSet<String>,
    literals: Option<regex::Regex>,
    stemmed: bool,
}

fn terms(token: &str) -> impl Iterator<Item = &str> {
    let term = super::trim_observation_term(token);
    // Never score fragments of a literal as independent words.
    let split = term.contains(super::WORD_HYPHENS)
        && term
            .chars()
            .all(|c| c.is_alphabetic() || super::WORD_HYPHENS.contains(&c));
    term.split(move |c| split && super::WORD_HYPHENS.contains(&c))
}

impl PreviewTerms {
    pub(in crate::memory) fn new(query: &str) -> Self {
        Self::from_terms(query, None)
    }

    pub(in crate::memory) fn for_search(query: Option<&str>, hints: Option<&str>) -> Option<Self> {
        Some(Self::from_terms(
            hints.or(query)?,
            query.filter(|_| hints.is_some()),
        ))
    }

    fn from_terms(text: &str, required: Option<&str>) -> Self {
        let collect = |s: &str| {
            s.split_whitespace()
                .flat_map(terms)
                .filter(|s| !s.is_empty())
                .map(str::to_lowercase)
                .collect::<HashSet<_>>()
        };
        let mut all = collect(text);
        let required = required.map(collect).unwrap_or_default();
        all.extend(required.iter().cloned());
        let mut spellings = all
            .iter()
            .map(String::as_str)
            .filter(|s| has_ascii_digit(s))
            .collect::<Vec<_>>();
        spellings.sort_unstable_by_key(|s| std::cmp::Reverse(s.len()));
        // The ordinary whole-token path still works if the regex compiler
        // rejects an oversized alternation.
        let literals = if spellings.is_empty() {
            None
        } else {
            regex::Regex::new(&observation_literal_pattern(spellings)).ok()
        };
        Self {
            all,
            required,
            literals,
            stemmed: false,
        }
    }

    /// Only for an excerpt with no exact anchor. Reuse the same window and
    /// required-word priority. Never split or approximate a numeric spelling.
    fn word_forms(&self) -> Self {
        let stems = |words: &HashSet<String>| {
            words
                .iter()
                .filter(|s| s.chars().all(char::is_alphabetic))
                .map(|s| word_stem(s).into_owned())
                .collect()
        };
        Self {
            all: stems(&self.all),
            required: stems(&self.required),
            literals: None,
            stemmed: true,
        }
    }

    /// Keep a running byte and scalar position so even dense structured
    /// text can locate a spelling without rescanning the prefix per hit.
    fn occurrences<'a>(
        &'a self,
        token: &'a str,
        start: usize,
        end: usize,
    ) -> impl Iterator<Item = (usize, usize, &'a String)> {
        let mut words = terms(token)
            .filter_map(|part| {
                let word = part.to_lowercase();
                if self.stemmed {
                    self.all.get(word_stem(&word).as_ref())
                } else {
                    self.all.get(&word)
                }
            })
            .map(move |term| (start, end, term))
            .peekable();
        // Keep the original token span on direct hits. Only look inside
        // a surrounding field when no whole query term matched.
        let embedded = self
            .literals
            .as_ref()
            .filter(|_| has_ascii_digit(token) && words.peek().is_none());
        let mut byte = 0;
        let mut scalar = start;
        let literals = embedded
            .into_iter()
            .flat_map(move |re| re.captures_iter(token))
            .filter_map(move |captures| {
                let hit = captures.get(1)?;
                let left = scalar + token[byte..hit.start()].chars().count();
                byte = hit.end();
                scalar = left + hit.as_str().chars().count();
                self.all
                    .get(&hit.as_str().to_lowercase())
                    .map(|term| (left, scalar, term))
            });
        words.chain(literals)
    }

    /// The densest cluster of distinct query terms gets half the width.
    /// Keep the rest for surrounding qualifications. On ties keep the earliest.
    pub(in crate::memory) fn offset(&self, source: &str, width: usize) -> usize {
        if self.all.is_empty() || source.len() <= width {
            return 0;
        }
        let (mut center, hits, length) = self.best_cluster(source, width / 2);
        if hits == 0 && length > width {
            let forms = self.word_forms();
            if !forms.all.is_empty() {
                center = forms.best_cluster(source, width / 2).0;
            }
        }
        center
            .saturating_sub(width / 2)
            .min(length.saturating_sub(width))
    }

    /// A strict match already covers all indexed forms. If the entire
    /// source fits the cluster, stemming cannot make it a scattered hit.
    pub(in crate::memory) fn together(&self, source: &str) -> bool {
        let span = crate::memory::api::RecallDetail::Overview.scalar_limit() / 2;
        source.chars().nth(span).is_none() || self.best_cluster(source, span).1 == self.all.len()
    }

    // Return the center, number of distinct terms and source length in scalars.
    fn best_cluster(&self, source: &str, span: usize) -> (usize, usize, usize) {
        let mut active = VecDeque::new();
        let mut counts = HashMap::new();
        let mut position = 0;
        let mut best = (0, 0, 0);
        let mut required = 0usize;
        let mut literals = 0usize;
        let mut center = 0;
        for token in source.split_inclusive(char::is_whitespace) {
            let start = position;
            position += token.chars().count();
            for (start, end, term) in self.occurrences(token, start, position) {
                active.push_back((start, term));
                *counts.entry(term).or_insert_with(|| {
                    literals += usize::from(has_ascii_digit(term));
                    required += usize::from(self.required.contains(term));
                    0usize
                }) += 1;
                while let Some(&(left, key)) = active.front() {
                    if end - left <= span || active.len() == 1 {
                        if (required, literals, counts.len()) > best {
                            best = (required, literals, counts.len());
                            center = left + (end - left) / 2;
                        }
                        break;
                    }
                    active.pop_front();
                    if let Some(count) = counts.get_mut(key) {
                        *count -= 1;
                        if *count == 0 {
                            literals -= usize::from(has_ascii_digit(key));
                            required -= usize::from(self.required.contains(key));
                            counts.remove(key);
                        }
                    }
                }
            }
        }
        (center, best.2, position)
    }
}
