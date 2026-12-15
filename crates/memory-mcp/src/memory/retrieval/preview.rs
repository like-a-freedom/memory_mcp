//! Locate a compact cluster of search terms in the original text.
use std::collections::{HashMap, HashSet, VecDeque};

pub(in crate::memory) struct PreviewTerms {
    all: HashSet<String>,
    required: HashSet<String>,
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
        Self {
            all: query
                .split_whitespace()
                .flat_map(terms)
                .filter(|s| !s.is_empty())
                .map(str::to_lowercase)
                .collect(),
            required: HashSet::new(),
        }
    }

    pub(in crate::memory) fn for_search(query: Option<&str>, hints: Option<&str>) -> Option<Self> {
        let mut terms = Self::new(hints.or(query)?);
        if let (Some(q), Some(_)) = (query, hints) {
            terms.required = Self::new(q).all;
            terms.all.extend(terms.required.iter().cloned());
        }
        Some(terms)
    }

    /// The densest cluster of distinct query terms gets half the width.
    /// Keep the rest for surrounding qualifications. On ties keep the earliest.
    pub(in crate::memory) fn offset(&self, source: &str, width: usize) -> usize {
        if self.all.is_empty() || source.len() <= width {
            return 0;
        }
        let (center, _, length) = self.best_cluster(source, width / 2);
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
        let numeric = |term: &str| usize::from(term.bytes().any(|b| b.is_ascii_digit()));
        let mut center = 0;
        for token in source.split_inclusive(char::is_whitespace) {
            let start = position;
            position += token.chars().count();
            for term in terms(token).filter_map(|part| self.all.get(&part.to_lowercase())) {
                active.push_back((start, term));
                *counts.entry(term).or_insert_with(|| {
                    literals += numeric(term);
                    required += usize::from(self.required.contains(term));
                    0usize
                }) += 1;
                while let Some(&(left, key)) = active.front() {
                    if position - left <= span || active.len() == 1 {
                        if (required, literals, counts.len()) > best {
                            best = (required, literals, counts.len());
                            center = left + (position - left) / 2;
                        }
                        break;
                    }
                    active.pop_front();
                    if let Some(count) = counts.get_mut(key) {
                        *count -= 1;
                        if *count == 0 {
                            literals -= numeric(key);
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
