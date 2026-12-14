use super::super::types::RankedContextFact;
use super::acquisition::{
    SALE_TERMS, content_asserts_calendar_acquisition,
    content_asserts_requested_calendar_acquisition, query_requests_acquisition,
};
use super::references::strip_url_tokens;
use super::{
    AdmissionIntent, CalendarPeriod, QueryEvidence, has_sufficient_content_support_for_text,
};
use crate::shared::search::{search_query_term_set, search_query_terms};
use chrono::{DateTime, Datelike, Utc};
use std::collections::HashSet;

pub(super) fn has_timeline_topic_support(
    query: &QueryEvidence,
    candidate: &RankedContextFact,
) -> bool {
    has_timeline_topic_support_for_text(query, &candidate.fact.content)
        || candidate
            .fact
            .index_keys
            .iter()
            .any(|key| has_timeline_topic_support_for_text(query, key))
}

fn has_timeline_topic_support_for_text(query: &QueryEvidence, content: &str) -> bool {
    let content_terms = search_query_term_set(&strip_url_tokens(content));

    query.content_terms.iter().any(|term| {
        !is_timeline_narration_term(term)
            && !query
                .calendar_period
                .is_some_and(|period| is_calendar_period_component(term, period))
            && content_terms.contains(term)
    })
}

fn is_timeline_narration_term(term: &str) -> bool {
    matches!(
        term,
        "timeline"
            | "timelines"
            | "history"
            | "chronology"
            | "chronological"
            | "sequence"
            | "sequences"
            | "change"
            | "changes"
            | "changed"
            | "changing"
            | "update"
            | "updates"
            | "updated"
            | "updating"
            | "event"
            | "events"
            | "occur"
            | "occurred"
            | "happen"
            | "happened"
            | "after"
            | "before"
            | "by"
            | "during"
            | "from"
            | "over"
            | "since"
            | "through"
            | "until"
            | "within"
    )
}

pub(super) fn has_calendar_period_and_topic_support(
    query: &QueryEvidence,
    content: &str,
    reference_time: Option<DateTime<Utc>>,
    semantic_similarity: Option<f64>,
    semantic_threshold: f64,
) -> bool {
    let Some(period) = query.calendar_period else {
        return true;
    };
    if query.content_terms.is_empty() {
        return candidate_matches_calendar_period(period, content, reference_time);
    }

    let sentences = content
        .split(['.', '!', '?', '\n'])
        .filter(|sentence| !sentence.trim().is_empty())
        .collect::<Vec<_>>();
    let has_explicit_calendar_period = sentences
        .iter()
        .any(|sentence| parse_calendar_period(sentence).is_some());
    let source_speaker_matches_query = content
        .split_once(':')
        .map(|(speaker, _)| search_query_terms(speaker))
        .is_some_and(|speaker_terms| {
            speaker_terms.len() == 1
                && (query.content_terms.contains(&speaker_terms[0])
                    || query.subject_terms.contains(&speaker_terms[0]))
        });

    sentences.into_iter().any(|sentence| {
        if query.intent == AdmissionIntent::Timeline {
            return sentence_refers_to_calendar_period(sentence, period, reference_time)
                && has_timeline_topic_support_for_text(query, sentence);
        }

        if let Some(content_period) = parse_calendar_period(sentence) {
            return period.contains_period(content_period)
                && (has_sufficient_content_support_for_text(query, sentence)
                    || has_semantic_calendar_topic_support(
                        query,
                        sentence,
                        source_speaker_matches_query,
                        semantic_similarity,
                        semantic_threshold,
                    ));
        }

        if has_explicit_calendar_period {
            return false;
        }

        sentence_refers_to_calendar_period(sentence, period, reference_time)
            && (has_sufficient_content_support_for_text(query, sentence)
                || has_semantic_calendar_topic_support(
                    query,
                    sentence,
                    source_speaker_matches_query,
                    semantic_similarity,
                    semantic_threshold,
                ))
    })
}

pub(super) fn has_calendar_acquisition_support(
    query: &QueryEvidence,
    candidate: &RankedContextFact,
) -> bool {
    let Some(period) = query.calendar_period else {
        return false;
    };
    if !query_requests_acquisition(query)
        || !candidate_matches_calendar_period(
            period,
            &candidate.fact.content,
            Some(candidate.fact.t_valid),
        )
    {
        return false;
    }

    let source_matches_requested_subject = query.subject_terms.is_empty()
        || candidate
            .fact
            .content
            .split_once(':')
            .map(|(speaker, _)| search_query_terms(speaker))
            .is_some_and(|speaker_terms| {
                query
                    .subject_terms
                    .iter()
                    .any(|subject| speaker_terms.contains(subject))
            });

    source_matches_requested_subject
        && content_asserts_requested_calendar_acquisition(query, &candidate.fact.content)
}

fn has_semantic_calendar_topic_support(
    query: &QueryEvidence,
    sentence: &str,
    source_speaker_matches_query: bool,
    semantic_similarity: Option<f64>,
    semantic_threshold: f64,
) -> bool {
    if !semantic_similarity.is_some_and(|score| score >= semantic_threshold) {
        return false;
    }

    let sentence_terms = search_query_terms(&strip_url_tokens(sentence));
    let has_lexical_topic_anchor = source_speaker_matches_query
        || query
            .content_terms
            .iter()
            .any(|term| sentence_terms.contains(term));
    let sentence_mentions_acquisition = content_asserts_calendar_acquisition(sentence);
    let query_mentions_acquisition = query_requests_acquisition(query);
    let query_mentions_sale = query
        .content_terms
        .iter()
        .any(|term| SALE_TERMS.contains(&term.as_str()));
    let sentence_mentions_sale = sentence_terms
        .iter()
        .any(|term| SALE_TERMS.contains(&term.as_str()));

    if query_mentions_acquisition {
        return sentence_mentions_acquisition
            && content_asserts_requested_calendar_acquisition(query, sentence);
    }
    if query_mentions_sale {
        return sentence_mentions_sale;
    }

    has_lexical_topic_anchor && has_explicit_event_time(sentence)
}

pub(super) fn asks_for_event_time(normalized_query: &str) -> bool {
    let normalized_query =
        normalized_query.trim_start_matches(|character: char| !character.is_alphanumeric());
    // "When X, which options ...?" describes a condition, not a request
    // for the date of X. Keep genuine date questions in the main clause.
    let when_auxiliary = normalized_query
        .strip_prefix("when ")
        .and_then(|clause| clause.split_whitespace().next())
        .is_some_and(|word| {
            matches!(
                word,
                "did"
                    | "does"
                    | "do"
                    | "was"
                    | "were"
                    | "is"
                    | "are"
                    | "has"
                    | "have"
                    | "had"
                    | "will"
                    | "would"
                    | "can"
                    | "could"
                    | "should"
            )
        });
    if normalized_query.starts_with("when ")
        && !when_auxiliary
        && let Some((_, question)) = normalized_query.split_once(',')
        && ["what ", "which ", "where ", "who ", "how "]
            .iter()
            .any(|starter| question.trim_start().starts_with(starter))
    {
        return asks_for_event_time(question.trim_start());
    }
    normalized_query.starts_with("when ")
        || normalized_query.starts_with("what year ")
        || normalized_query.starts_with("what date ")
        || normalized_query.starts_with("what month ")
        || normalized_query.starts_with("which year ")
        || normalized_query.starts_with("which date ")
        || normalized_query.starts_with("how long ")
        || normalized_query.starts_with("on what date ")
        || ["years", "months", "weeks", "days", "hours", "minutes"]
            .iter()
            .any(|unit| normalized_query.starts_with(&format!("how many {unit} ")))
}

pub(super) fn parse_explicit_calendar_date(raw: &str) -> Option<chrono::NaiveDate> {
    let tokens = raw
        .split(|character: char| !character.is_alphanumeric() && character != '-')
        .filter(|token| !token.is_empty())
        .map(str::to_lowercase)
        .collect::<Vec<_>>();

    for (index, token) in tokens.iter().enumerate() {
        if let Ok(date) = chrono::NaiveDate::parse_from_str(token, "%Y-%m-%d") {
            return Some(date);
        }
        let Some(month) = super::super::temporal::month_number(token) else {
            continue;
        };
        let day_after_month = tokens
            .get(index + 1)
            .and_then(|day| day.parse::<u32>().ok())
            .zip(
                tokens
                    .get(index + 2)
                    .and_then(|year| year.parse::<i32>().ok()),
            );
        let day_before_month = index
            .checked_sub(1)
            .and_then(|day_index| tokens.get(day_index))
            .and_then(|day| day.parse::<u32>().ok())
            .zip(
                tokens
                    .get(index + 1)
                    .and_then(|year| year.parse::<i32>().ok()),
            );
        let (day, year) = day_after_month.or(day_before_month)?;
        if (1900..=2200).contains(&year) {
            return chrono::NaiveDate::from_ymd_opt(year, month, day);
        }
    }
    None
}

pub(super) fn parse_calendar_period(raw: &str) -> Option<CalendarPeriod> {
    use chrono::NaiveDate;

    if let Some(date) = parse_explicit_calendar_date(raw) {
        return Some(CalendarPeriod {
            start: date,
            end_exclusive: date.checked_add_days(chrono::Days::new(1))?,
        });
    }

    let tokens = raw
        .split(|character: char| !character.is_alphanumeric() && character != '-')
        .filter(|token| !token.is_empty())
        .map(str::to_lowercase)
        .filter(|token| token != "and")
        .collect::<Vec<_>>();
    for window in tokens.array_windows::<3>() {
        let (Some(first_month), Some(second_month), Ok(year)) = (
            super::super::temporal::month_number(&window[0]),
            super::super::temporal::month_number(&window[1]),
            window[2].parse::<i32>(),
        ) else {
            continue;
        };
        if second_month != first_month + 1 || !(1900..=2200).contains(&year) {
            continue;
        }
        let (end_year, end_month) = if second_month == 12 {
            (year.checked_add(1)?, 1)
        } else {
            (year, second_month + 1)
        };
        return Some(CalendarPeriod {
            start: NaiveDate::from_ymd_opt(year, first_month, 1)?,
            end_exclusive: NaiveDate::from_ymd_opt(end_year, end_month, 1)?,
        });
    }
    for (index, token) in tokens.iter().enumerate() {
        if let Some(quarter) = quarter_number(token)
            && let Some(year) = tokens
                .get(index + 1)
                .and_then(|value| value.parse::<i32>().ok())
                .or_else(|| {
                    index
                        .checked_sub(1)
                        .and_then(|prior| tokens.get(prior))
                        .and_then(|value| value.parse::<i32>().ok())
                })
            && (1900..=2200).contains(&year)
        {
            let start_month = (quarter - 1) * 3 + 1;
            let start = NaiveDate::from_ymd_opt(year, start_month, 1)?;
            let end_month = start_month + 3;
            let (end_year, end_month) = if end_month > 12 {
                (year.checked_add(1)?, end_month - 12)
            } else {
                (year, end_month)
            };
            return Some(CalendarPeriod {
                start,
                end_exclusive: NaiveDate::from_ymd_opt(end_year, end_month, 1)?,
            });
        }

        if let Some(month) = super::super::temporal::month_number(token)
            && let Some(year) = tokens
                .get(index + 1)
                .and_then(|value| value.parse::<i32>().ok())
            && (1900..=2200).contains(&year)
        {
            let start = NaiveDate::from_ymd_opt(year, month, 1)?;
            let (end_year, end_month) = if month == 12 {
                (year.checked_add(1)?, 1)
            } else {
                (year, month + 1)
            };
            return Some(CalendarPeriod {
                start,
                end_exclusive: NaiveDate::from_ymd_opt(end_year, end_month, 1)?,
            });
        }
    }

    tokens.iter().find_map(|token| {
        let year = token.parse::<i32>().ok()?;
        if token.len() != 4 || !(1900..=2200).contains(&year) {
            return None;
        }
        Some(CalendarPeriod {
            start: NaiveDate::from_ymd_opt(year, 1, 1)?,
            end_exclusive: NaiveDate::from_ymd_opt(year.checked_add(1)?, 1, 1)?,
        })
    })
}

fn quarter_number(token: &str) -> Option<u32> {
    let normalized = token.to_ascii_lowercase();
    let quarter = normalized.strip_prefix('q')?.parse::<u32>().ok()?;
    (1..=4).contains(&quarter).then_some(quarter)
}

fn has_explicit_event_time(content: &str) -> bool {
    let tokens = content
        .split(|character: char| !character.is_alphanumeric() && character != '-')
        .filter(|token| !token.is_empty())
        .map(str::to_lowercase)
        .collect::<Vec<_>>();

    if tokens.iter().any(|token| {
        matches!(
            token.as_str(),
            "yesterday" | "today" | "tomorrow" | "recently" | "ago" | "earlier" | "previously"
        ) || super::super::temporal::month_number(token).is_some()
            || matches!(
                token.as_str(),
                "monday" | "tuesday" | "wednesday" | "thursday" | "friday" | "saturday" | "sunday"
            )
            || chrono::NaiveDate::parse_from_str(token, "%Y-%m-%d").is_ok()
            || (token.len() == 4
                && token
                    .parse::<i32>()
                    .is_ok_and(|year| (1900..=2200).contains(&year)))
    }) {
        return true;
    }

    for (index, token) in tokens.iter().enumerate() {
        let next = tokens.get(index + 1).map(String::as_str);
        let after_next = tokens.get(index + 2).map(String::as_str);
        if matches!(token.as_str(), "last" | "next" | "this")
            && next.is_some_and(|next| {
                matches!(
                    next,
                    "day"
                        | "week"
                        | "month"
                        | "year"
                        | "morning"
                        | "afternoon"
                        | "evening"
                        | "monday"
                        | "tuesday"
                        | "wednesday"
                        | "thursday"
                        | "friday"
                        | "saturday"
                        | "sunday"
                )
            })
        {
            return true;
        }
        if matches!(token.as_str(), "for" | "during" | "within")
            && next.is_some_and(|next| {
                matches!(
                    next,
                    "a" | "an"
                        | "one"
                        | "two"
                        | "three"
                        | "four"
                        | "five"
                        | "six"
                        | "seven"
                        | "eight"
                        | "nine"
                        | "ten"
                        | "several"
                        | "few"
                ) || next.chars().any(|character| character.is_ascii_digit())
            })
            && after_next.is_some_and(|unit| {
                matches!(
                    unit,
                    "day"
                        | "days"
                        | "week"
                        | "weeks"
                        | "month"
                        | "months"
                        | "year"
                        | "years"
                        | "hour"
                        | "hours"
                        | "minute"
                        | "minutes"
                )
            })
        {
            return true;
        }
        if token == "at" && next.is_some_and(|next| next == "age") && after_next.is_some() {
            return true;
        }
    }

    false
}

pub(super) fn has_topically_grounded_event_time(
    query: &QueryEvidence,
    content: &str,
    reference_time: Option<DateTime<Utc>>,
    semantic_similarity: Option<f64>,
    semantic_threshold: f64,
) -> bool {
    content.split(['.', '!', '?', '\n']).any(|sentence| {
        let matches_requested_date = query.calendar_period.is_some_and(|period| {
            sentence_refers_to_calendar_period(sentence, period, reference_time)
        });
        let speaker_terms = sentence
            .split_once(':')
            .map(|(speaker, _)| search_query_terms(speaker))
            .filter(|terms| {
                terms.len() == 1
                    && (query.content_terms.contains(&terms[0])
                        || query.subject_terms.contains(&terms[0]))
            })
            .unwrap_or_default();
        if (query.calendar_period.is_some() && !matches_requested_date)
            || (query.calendar_period.is_none() && !has_explicit_event_time(sentence))
        {
            return false;
        }
        let topic_terms = query
            .content_terms
            .iter()
            .filter(|term| {
                !speaker_terms.contains(term)
                    && !is_event_time_query_cue(term)
                    && !query
                        .calendar_period
                        .is_some_and(|period| is_calendar_period_component(term, period))
            })
            .collect::<Vec<_>>();
        if topic_terms.is_empty() {
            return false;
        }

        let sentence_terms = search_query_terms(sentence)
            .into_iter()
            .collect::<HashSet<_>>();
        let matched_terms = topic_terms
            .iter()
            .filter(|term| sentence_terms.contains(term.as_str()))
            .count();
        if matches_requested_date
            && semantic_similarity.is_some_and(|score| score >= semantic_threshold)
            && matched_terms > 0
        {
            return true;
        }
        let minimum_hits = if topic_terms.len() == 1 { 1 } else { 2 };
        let coverage = matched_terms as f64 / topic_terms.len() as f64;
        if matched_terms >= minimum_hits && coverage >= 0.25 {
            return true;
        }

        !speaker_terms.is_empty()
            && has_anaphoric_event_reference(sentence)
            && topic_terms.iter().any(|query_term| {
                sentence_terms
                    .iter()
                    .any(|sentence_term| event_time_terms_match(query_term, sentence_term))
            })
    })
}

fn sentence_refers_to_calendar_period(
    sentence: &str,
    period: CalendarPeriod,
    reference_time: Option<DateTime<Utc>>,
) -> bool {
    if let Some(content_period) = parse_calendar_period(sentence) {
        return period.contains_period(content_period);
    }
    let tokens = sentence
        .split(|character: char| !character.is_alphanumeric())
        .map(str::to_lowercase)
        .collect::<Vec<_>>();
    let Some(reference_date) = reference_time.map(|time| time.date_naive()) else {
        return false;
    };
    let relative_days = tokens
        .iter()
        .filter_map(|token| match token.as_str() {
            "yesterday" => Some(-1),
            "today" => Some(0),
            "tomorrow" => Some(1),
            _ => None,
        })
        .map(|offset| reference_date + chrono::Duration::days(offset))
        .collect::<HashSet<_>>();
    if relative_days.len() > 1 {
        return false;
    }
    let relative_week = relative_week_period(&tokens, reference_date);
    let has_unresolved_relative_period = tokens.array_windows::<2>().any(|pair| {
        matches!(pair[0].as_str(), "last" | "next" | "this")
            && matches!(
                pair[1].as_str(),
                "day"
                    | "week"
                    | "weekend"
                    | "month"
                    | "year"
                    | "monday"
                    | "tuesday"
                    | "wednesday"
                    | "thursday"
                    | "friday"
                    | "saturday"
                    | "sunday"
            )
            && pair[1] != "week"
    });
    if has_unresolved_relative_period
        || (relative_week.is_none()
            && tokens.array_windows::<2>().any(|pair| {
                matches!(pair[0].as_str(), "last" | "next" | "this") && pair[1] == "week"
            }))
    {
        return false;
    }

    match (relative_days.iter().next(), relative_week) {
        (Some(day), Some(week)) => week.contains(*day) && period.contains(*day),
        (Some(day), None) => period.contains(*day),
        (None, Some(week)) => period.contains_period(week),
        (None, None) => period.contains(reference_date),
    }
}

fn candidate_matches_calendar_period(
    period: CalendarPeriod,
    content: &str,
    reference_time: Option<DateTime<Utc>>,
) -> bool {
    content
        .split(['.', '!', '?', '\n'])
        .filter(|sentence| !sentence.trim().is_empty())
        .any(|sentence| sentence_refers_to_calendar_period(sentence, period, reference_time))
}

fn relative_week_period(
    tokens: &[String],
    reference_date: chrono::NaiveDate,
) -> Option<CalendarPeriod> {
    use chrono::Duration;

    let qualifiers = tokens
        .array_windows::<2>()
        .filter(|pair| matches!(pair[0].as_str(), "last" | "this" | "next") && pair[1] == "week")
        .map(|pair| pair[0].as_str())
        .collect::<Vec<_>>();
    let first_qualifier = *qualifiers.first()?;
    let current_week_start =
        reference_date - Duration::days(i64::from(reference_date.weekday().num_days_from_monday()));
    let period_for = |qualifier| {
        let offset = match qualifier {
            "last" => -7,
            "this" => 0,
            "next" => 7,
            _ => return None,
        };
        let start = current_week_start.checked_add_signed(Duration::days(offset))?;
        let end_exclusive = start.checked_add_signed(Duration::days(7))?;
        Some(CalendarPeriod {
            start,
            end_exclusive,
        })
    };
    let first_period = period_for(first_qualifier)?;
    qualifiers
        .iter()
        .all(|qualifier| period_for(qualifier) == Some(first_period))
        .then_some(first_period)
}

fn has_anaphoric_event_reference(sentence: &str) -> bool {
    sentence
        .split(|character: char| !character.is_alphanumeric())
        .any(|token| {
            matches!(
                token.to_lowercase().as_str(),
                "it" | "this" | "that" | "one"
            )
        })
}

fn is_event_time_query_cue(term: &str) -> bool {
    matches!(
        term,
        "first" | "last" | "year" | "date" | "month" | "week" | "day" | "hour" | "minute" | "long"
    )
}

pub(super) fn is_calendar_period_component(term: &str, period: CalendarPeriod) -> bool {
    term == period.start.year().to_string()
        || super::super::temporal::month_number(term).is_some_and(|month| {
            [period.start.year(), period.start.year() + 1]
                .into_iter()
                .filter_map(|year| {
                    let first_day = chrono::NaiveDate::from_ymd_opt(year, month, 1)?;
                    let (next_year, next_month) = if month == 12 {
                        (year + 1, 1)
                    } else {
                        (year, month + 1)
                    };
                    let next_month = chrono::NaiveDate::from_ymd_opt(next_year, next_month, 1)?;
                    Some((first_day, next_month))
                })
                .any(|(first_day, next_month)| {
                    first_day < period.end_exclusive && next_month > period.start
                })
        })
        || quarter_number(term)
            .is_some_and(|quarter| ((period.start.month() - 1) / 3) + 1 == quarter)
        || (period.is_single_day() && term == period.start.day().to_string())
}

fn event_time_terms_match(query_term: &str, sentence_term: &str) -> bool {
    if query_term == sentence_term {
        return true;
    }

    let sentence_stem = sentence_term
        .strip_suffix("ed")
        .or_else(|| sentence_term.strip_suffix("ing"))
        .unwrap_or(sentence_term);
    sentence_stem == query_term || query_term.strip_suffix('e') == Some(sentence_stem)
}
