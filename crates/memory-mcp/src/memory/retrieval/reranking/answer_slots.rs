use super::{QUESTION_FUNCTION_TERMS, canonical_question_term, source_assertion_text};
use std::collections::HashSet;

/// A specific "what/which <noun phrase>" query asks for a value of that
/// phrase's head type. Requiring the source question to share the head keeps a
/// nearby question about the same broad topic from supplying a different kind
/// of answer (for example, motivation instead of programming languages).
struct QuestionAnswerSlot {
    head: String,
    modifiers: HashSet<String>,
    relation: Option<String>,
    subject_terms: HashSet<String>,
}

pub(super) fn has_question_answer_slot(query: &str, subject_terms: &[String]) -> bool {
    question_answer_slot(query, subject_terms).is_some()
}

fn question_answer_slot(query: &str, subject_terms: &[String]) -> Option<QuestionAnswerSlot> {
    const PREPOSITION_BOUNDARIES: &[&str] = &[
        "about", "at", "by", "for", "from", "in", "of", "on", "to", "with",
    ];
    const PREDICATE_BOUNDARIES: &[&str] = &[
        "am", "are", "be", "been", "being", "can", "could", "did", "do", "does", "had", "has",
        "have", "is", "may", "might", "must", "shall", "should", "was", "were", "will", "would",
    ];
    const GENERIC_SLOT_MODIFIERS: &[&str] = &["category", "kind", "sort", "type", "variety"];
    const SUBJECT_PRONOUNS: &[&str] = &[
        "he", "her", "hers", "him", "his", "i", "me", "mine", "my", "she", "they", "them", "their",
        "theirs", "we", "us", "our", "ours", "you", "your", "yours",
    ];
    let original_tokens = query
        .split(|character: char| !character.is_alphabetic())
        .filter(|token| !token.is_empty())
        .collect::<Vec<_>>();
    let tokens = original_tokens
        .iter()
        .map(|token| token.to_ascii_lowercase())
        .collect::<Vec<_>>();
    let mut token_start = 1;
    if !matches!(tokens.first()?.as_str(), "what" | "which") {
        return None;
    }
    let copular = tokens
        .get(token_start)
        .is_some_and(|token| matches!(token.as_str(), "is" | "are" | "was" | "were"));
    if copular {
        token_start += 1;
    }
    let mut subject_terms = subject_terms
        .iter()
        .map(|term| canonical_question_term(term))
        .collect::<HashSet<_>>();
    let boundary = (token_start..tokens.len()).find(|index| {
        PREDICATE_BOUNDARIES.contains(&tokens[*index].as_str())
            || copular && PREPOSITION_BOUNDARIES.contains(&tokens[*index].as_str())
    });
    if let Some(boundary) = boundary {
        subject_terms.extend(
            original_tokens[boundary + 1..]
                .iter()
                .filter(|token| token.chars().next().is_some_and(char::is_uppercase))
                .flat_map(|token| crate::shared::search::search_query_terms(token))
                .map(|term| canonical_question_term(&term)),
        );
    }
    let slot_end = boundary.unwrap_or(tokens.len());
    let slot_terms = tokens[token_start..slot_end]
        .iter()
        .flat_map(|token| crate::shared::search::search_query_terms(token))
        .map(|term| canonical_question_term(&term))
        .collect::<Vec<_>>();
    let head = slot_terms.last()?.clone();
    let modifiers = slot_terms
        .iter()
        .take(slot_terms.len().saturating_sub(1))
        .filter(|term| {
            let term = term.as_str();
            !GENERIC_SLOT_MODIFIERS.contains(&term)
                && !SUBJECT_PRONOUNS.contains(&term)
                && !subject_terms.contains(term)
        })
        .cloned()
        .collect::<HashSet<_>>();
    let relation = boundary.and_then(|boundary| {
        tokens[boundary + 1..].iter().find_map(|token| {
            if matches!(
                token.as_str(),
                "have" | "has" | "had" | "own" | "owns" | "owned"
            ) {
                return Some("possess".to_string());
            }
            let term = crate::shared::search::search_query_terms(token)
                .into_iter()
                .next()
                .map(|term| canonical_question_term(&term))?;
            if term == "keep" {
                return Some("possess".to_string());
            }
            if PREDICATE_BOUNDARIES.contains(&token.as_str())
                || QUESTION_FUNCTION_TERMS.contains(&token.as_str())
                || SUBJECT_PRONOUNS.contains(&token.as_str())
                || subject_terms.contains(&term)
            {
                return None;
            }
            Some(term)
        })
    });

    Some(QuestionAnswerSlot {
        head,
        modifiers,
        relation,
        subject_terms,
    })
}

/// Apply explicit type-and-relation checks for answer slots whose values have
/// a bounded, well-known vocabulary. A reranker score is still useful for
/// ordering, but topical similarity alone cannot establish that a passage
/// contains a language or an owned pet.
pub(in crate::memory::retrieval) fn typed_answer_slot_support(
    query: &str,
    content: &str,
    subject_terms: &[String],
) -> Option<bool> {
    let slot = question_answer_slot(query, subject_terms)?;
    match slot.head.as_str() {
        "language" if slot.modifiers.contains("programming") => {
            programming_language_slot_supported(&slot, content)
        }
        "pet" => Some(pet_slot_supported(&slot, content)),
        _ => None,
    }
}

fn programming_language_slot_supported(slot: &QuestionAnswerSlot, content: &str) -> Option<bool> {
    let relation = slot.relation.as_deref()?;
    let programming_relations = ["work", "use", "know", "code", "program"];
    let learning_relations = ["learn", "study"];
    let accepted_relations = if learning_relations.contains(&relation) {
        &learning_relations[..]
    } else if programming_relations.contains(&relation) {
        &programming_relations[..]
    } else {
        // The slot parser does not understand every natural-language relation.
        // An unknown relation is not evidence that the candidate is wrong.
        return None;
    };
    const LANGUAGE_VALUES: &[&str] = &[
        "bash",
        "c++",
        "c#",
        "cobol",
        "dart",
        "elixir",
        "erlang",
        "fortran",
        "golang",
        "haskell",
        "java",
        "javascript",
        "kotlin",
        "lua",
        "matlab",
        "objective-c",
        "perl",
        "php",
        "python",
        "ruby",
        "rust",
        "scala",
        "sql",
        "swift",
        "typescript",
        "visual basic",
    ];
    let assertion = source_assertion_text(content).to_ascii_lowercase();
    let mut matching_relation = false;
    let has_supported_language = assertion.split(['.', '!', '?', '\n']).any(|sentence| {
        let words = sentence
            .split(|character: char| !character.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .map(str::to_ascii_lowercase)
            .map(|word| canonical_question_term(&word))
            .collect::<Vec<_>>();
        let states_requested_relation = words
            .iter()
            .any(|word| accepted_relations.contains(&word.as_str()));
        if !states_requested_relation {
            return false;
        }
        matching_relation = true;
        let names_programming_language = LANGUAGE_VALUES.iter().any(|value| {
            if value.contains(['+', '#', '-', ' ']) {
                assertion_contains_phrase(sentence, value)
            } else {
                words.iter().any(|word| word == value)
            }
        });
        let explicitly_limits_programming_languages = {
            let words = sentence
                .split(|character: char| !character.is_alphanumeric())
                .filter(|word| !word.is_empty())
                .map(str::to_ascii_lowercase)
                .collect::<Vec<_>>();
            words
                .array_windows::<2>()
                .any(|pair| *pair == ["programming", "languages"])
                && words
                    .iter()
                    .any(|word| matches!(word.as_str(), "any" | "other" | "none" | "no" | "only"))
        };
        names_programming_language || explicitly_limits_programming_languages
    });
    if has_supported_language {
        Some(true)
    } else if matching_relation {
        // A supported relation with an unlisted value is unresolved, not a
        // contradiction. Let ordinary retrieval and ranking decide whether it
        // is useful evidence.
        None
    } else {
        Some(false)
    }
}

fn pet_slot_supported(slot: &QuestionAnswerSlot, content: &str) -> bool {
    if slot.relation.as_deref() != Some("possess") {
        return false;
    }
    const PET_TYPES: &[&str] = &[
        "bird", "cat", "chicken", "dog", "ferret", "fish", "frog", "gecko", "gerbil", "guinea",
        "hamster", "hedgehog", "horse", "iguana", "lizard", "mouse", "mice", "parrot", "pig",
        "pony", "rabbit", "rat", "snake", "spider", "tortoise", "turtle",
    ];
    const FIRST_PERSON_POSSESSIVES: &[&str] = &["my", "our"];
    const POSSESSIVE_MODIFIERS: &[&str] = &[
        "first", "one", "second", "third", "fourth", "fifth", "pet", "two", "three", "four",
        "five", "six", "seven", "eight", "nine", "ten",
    ];
    const OWNERSHIP_VERBS: &[&str] = &[
        "adopt", "adopted", "have", "has", "had", "keep", "keeps", "kept", "own", "owns", "owned",
        "rescue", "rescued",
    ];
    const FIRST_PERSON_SUBJECTS: &[&str] = &["i", "we"];

    let assertion = source_assertion_text(content);
    let speaker_matches_subject = assertion.split_once(':').is_some_and(|(speaker, _)| {
        let speaker_terms = speaker
            .split(|character: char| !character.is_alphabetic())
            .filter(|term| !term.is_empty())
            .map(|term| canonical_question_term(&term.to_ascii_lowercase()))
            .collect::<HashSet<_>>();
        slot.subject_terms
            .iter()
            .any(|term| speaker_terms.contains(&canonical_question_term(term)))
    });
    let subject_terms = slot
        .subject_terms
        .iter()
        .map(|term| canonical_question_term(term))
        .collect::<HashSet<_>>();

    assertion.split(['.', '!', '?', '\n']).any(|sentence| {
        let words = sentence
            .split(|character: char| !character.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .map(str::to_ascii_lowercase)
            .collect::<Vec<_>>();
        words.iter().enumerate().any(|(pet_index, word)| {
            let pet_type = canonical_question_term(word);
            if !PET_TYPES.contains(&pet_type.as_str()) {
                return false;
            }
            let ownership_verb = words[..pet_index]
                .iter()
                .rposition(|word| OWNERSHIP_VERBS.contains(&word.as_str()));
            if let Some(verb_index) = ownership_verb {
                let Some(owner_index) = verb_index.checked_sub(1) else {
                    return false;
                };
                let owner = words[owner_index].as_str();
                return subject_terms.contains(&canonical_question_term(owner))
                    || speaker_matches_subject && FIRST_PERSON_SUBJECTS.contains(&owner);
            }

            if !speaker_matches_subject {
                return false;
            }
            let preceding = words[..pet_index]
                .iter()
                .rev()
                .take(3)
                .map(String::as_str)
                .collect::<Vec<_>>();
            preceding.iter().enumerate().any(|(distance, word)| {
                FIRST_PERSON_POSSESSIVES.contains(word)
                    && preceding[..distance]
                        .iter()
                        .all(|modifier| POSSESSIVE_MODIFIERS.contains(modifier))
            })
        })
    })
}

fn assertion_contains_phrase(text: &str, phrase: &str) -> bool {
    text.match_indices(phrase).any(|(start, matched)| {
        let end = start + matched.len();
        let left_is_boundary = start == 0 || !text.as_bytes()[start - 1].is_ascii_alphanumeric();
        let right_is_boundary = end == text.len() || !text.as_bytes()[end].is_ascii_alphanumeric();
        left_is_boundary && right_is_boundary
    })
}

pub(super) fn source_question_matches_answer_slot(
    query: &str,
    question: &str,
    subject_terms: &[String],
) -> bool {
    let Some(query_slot) = question_answer_slot(query, subject_terms) else {
        return false;
    };
    let Some(source_slot) = question_answer_slot(question, subject_terms) else {
        return false;
    };
    if query_slot.head != source_slot.head
        || !query_slot.modifiers.is_subset(&source_slot.modifiers)
    {
        return false;
    }

    match (&query_slot.relation, &source_slot.relation) {
        (Some(query), Some(source)) => {
            super::super::admission::source_question_predicates_compatible(query, source)
        }
        (Some(_), None) => false,
        (None, _) => true,
    }
}

pub(super) fn source_answer_mentions_query_slot(answer: &str, query: &str) -> bool {
    let Some(slot_head) = question_answer_slot(query, &[]).map(|slot| slot.head) else {
        return false;
    };
    let body = source_assertion_text(answer)
        .split_once(':')
        .map_or(source_assertion_text(answer), |(_, body)| body);
    body.split(|character: char| !character.is_alphabetic())
        .filter(|token| !token.is_empty())
        .any(|token| {
            let token = token.to_ascii_lowercase();
            crate::shared::search::search_query_terms(&token)
                .iter()
                .any(|term| canonical_question_term(term) == slot_head)
                || token
                    .strip_prefix(&slot_head)
                    .is_some_and(|suffix| matches!(suffix, "s" | "es" | "ed" | "ing"))
        })
}
