//! Pick a contiguous source passage after selection. Never change eligibility or rank.
use std::collections::{HashMap, HashSet, VecDeque};

pub(in crate::memory) struct PreviewTerms(HashSet<String>);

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
        Self(
            query
                .split_whitespace()
                .flat_map(terms)
                .filter(|s| !s.is_empty())
                .map(str::to_lowercase)
                .collect(),
        )
    }

    /// The densest cluster of distinct query terms gets half the width.
    /// Keep the rest for surrounding qualifications. On ties keep the earliest.
    pub(in crate::memory) fn offset(&self, source: &str, width: usize) -> usize {
        if self.0.is_empty() || source.len() <= width {
            return 0;
        }
        let mut active = VecDeque::new();
        let mut counts = HashMap::new();
        let mut position = 0;
        let mut best = (0, 0);
        let mut literals = 0usize;
        let numeric = |term: &str| usize::from(term.bytes().any(|b| b.is_ascii_digit()));
        let mut center = 0;
        for token in source.split_inclusive(char::is_whitespace) {
            let start = position;
            position += token.chars().count();
            for term in terms(token).filter_map(|part| self.0.get(&part.to_lowercase())) {
                active.push_back((start, term));
                *counts.entry(term).or_insert_with(|| {
                    literals += numeric(term);
                    0usize
                }) += 1;
                while let Some(&(left, key)) = active.front() {
                    if position - left <= width / 2 || active.len() == 1 {
                        if (literals, counts.len()) > best {
                            best = (literals, counts.len());
                            center = left + (position - left) / 2;
                        }
                        break;
                    }
                    active.pop_front();
                    if let Some(count) = counts.get_mut(key) {
                        *count -= 1;
                        if *count == 0 {
                            literals -= numeric(key);
                            counts.remove(key);
                        }
                    }
                }
            }
        }
        center
            .saturating_sub(width / 2)
            .min(position.saturating_sub(width))
    }
}
