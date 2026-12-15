//! Pick a contiguous source passage after selection. Never change eligibility or rank.
use std::collections::{HashMap, HashSet, VecDeque};

pub(in crate::memory) struct PreviewTerms(HashSet<String>);

fn word(token: &str) -> &str {
    token
        .trim()
        .trim_matches([
            '"', '\'', '(', ')', '[', ']', '{', '}', ',', ':', ';', '!', '?', '«', '»',
        ])
        .trim_end_matches('.')
}

impl PreviewTerms {
    pub(in crate::memory) fn new(query: &str) -> Self {
        Self(
            query
                .split_whitespace()
                .map(word)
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
            let Some(term) = self.0.get(&word(token).to_lowercase()) else {
                continue;
            };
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
        center
            .saturating_sub(width / 2)
            .min(position.saturating_sub(width))
    }
}
