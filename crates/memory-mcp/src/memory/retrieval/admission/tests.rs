use super::*;
use crate::memory::retrieval::query_mode::QueryFlags;
use crate::memory::retrieval::types::{CandidateEvidence, RetrievalTier};
use crate::models::{Fact, Provenance};

fn candidate(content: &str, similarity: Option<f64>) -> RankedContextFact {
    let t_valid = Utc::now() - chrono::Duration::minutes(1);
    RankedContextFact {
        fact: Fact {
            fact_id: "fact:component".to_string(),
            fact_type: "note".to_string(),
            content: content.to_string(),
            quote: content.to_string(),
            source_episode: "episode:component".to_string(),
            t_valid,
            t_ingested: t_valid,
            t_invalid: None,
            t_invalid_ingested: None,
            confidence: 0.9,
            index_keys: Vec::new(),
            access_count: 0,
            last_accessed: None,
            entity_links: Vec::new(),
            scope: String::new(),
            policy_tags: Vec::new(),
            provenance: Provenance::manual(),
            ft_score: 0.0,
        },
        evidence: CandidateEvidence {
            semantic_similarity: similarity,
            ..CandidateEvidence::default()
        },
        rationale: String::new(),
        retrieval_tier: if similarity.is_some() {
            RetrievalTier::SemanticExpanded
        } else {
            RetrievalTier::Direct
        },
        fusion_score: 0.5,
        source_priority: 0,
        decayed_confidence: 0.9,
        query_alignment_factor: 0.9,
        grounding_score: 0.0,
        semantic_available: true,
        matched_query_terms: Vec::new(),
        graph_trace: None,
    }
}

fn query(raw: &str) -> QueryEvidence {
    build_query_evidence(Some(raw), Vec::new(), &[], &QueryFlags::default())
}

fn query_with_mentioned_subject(raw: &str, subject: &str) -> QueryEvidence {
    build_query_evidence(
        Some(raw),
        Vec::new(),
        &[subject.to_string()],
        &QueryFlags::default(),
    )
}

fn timeline_query(raw: &str) -> QueryEvidence {
    let flags = QueryFlags {
        wants_timeline: true,
        ..QueryFlags::default()
    };
    build_query_evidence(Some(raw), Vec::new(), &[], &flags)
}

#[test]
fn calendar_month_and_day_are_not_mandatory_identifiers() {
    assert!(
        query("Which activity was James pursuing on March 16, 2022?")
            .mandatory_reference_alternatives
            .is_empty()
    );
}

#[test]
fn exact_calendar_date_admits_semantic_topic_paraphrase_with_subject_anchor() {
    let query = query("Which recreational activity was James pursuing on March 16, 2022?");
    let mut fact = candidate(
        "James: By the way, yesterday I went bowling and got 2 strikes. I love bowling!",
        Some(0.8),
    );
    fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2022-03-17T15:47:00Z")
        .expect("valid source timestamp")
        .with_timezone(&Utc);
    fact.fact.t_ingested = fact.fact.t_valid;
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(
        0.7,
        chrono::DateTime::parse_from_rfc3339("2022-03-18T00:00:00Z")
            .expect("valid cutoff")
            .with_timezone(&Utc),
        &access,
    );

    assert_eq!(
        evaluate_candidate(&query, &fact, &policy),
        AdmissionDecision::Admit(AdmissionBasis::Semantic)
    );
}

#[test]
fn exact_calendar_date_semantic_match_does_not_cross_subjects() {
    let query = query("Which recreational activity was James pursuing on March 16, 2022?");
    let mut fact = candidate(
        "Bob: By the way, yesterday I went bowling and got 2 strikes. I love bowling!",
        Some(0.99),
    );
    fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2022-03-17T15:47:00Z")
        .expect("valid source timestamp")
        .with_timezone(&Utc);
    fact.fact.t_ingested = fact.fact.t_valid;
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(
        0.7,
        chrono::DateTime::parse_from_rfc3339("2022-03-18T00:00:00Z")
            .expect("valid cutoff")
            .with_timezone(&Utc),
        &access,
    );

    assert_eq!(
        evaluate_candidate(&query, &fact, &policy),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn named_subject_query_rejects_a_similar_fact_spoken_by_another_person() {
    let query =
        query_with_mentioned_subject("What programming languages has James worked with?", "James");
    let fact = candidate(
        "John: I've worked with Python and C++ on programming projects.",
        None,
    );
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);

    assert_eq!(
        evaluate_candidate(&query, &fact, &policy),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn named_subject_query_keeps_a_fact_spoken_by_the_requested_person() {
    let query =
        query_with_mentioned_subject("What programming languages has James worked with?", "James");
    let fact = candidate(
        "James: I've worked with Python and C++ on programming projects.",
        None,
    );
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);

    assert_eq!(
        evaluate_candidate(&query, &fact, &policy),
        AdmissionDecision::Admit(AdmissionBasis::Lexical)
    );
}

#[test]
fn query_infers_a_named_speaker_subject_from_the_question_text() {
    let query = query("What programming languages has James worked with?");

    assert_eq!(query.subject_terms, vec!["jame"]);
}

#[test]
fn title_case_search_phrase_does_not_infer_a_named_speaker_subject() {
    let query = query("Delta Enrollment");

    assert!(query.subject_terms.is_empty());
}

#[test]
fn explicit_subject_does_not_absorb_a_proper_noun_from_a_later_sentence() {
    let raw = "Which conflicting clearance measurements are recorded for Slate Basin Spillway 58? No source identifies an explicit correction.";

    assert_eq!(
        explicit_query_subject(raw).as_deref(),
        Some("Slate Basin Spillway 58")
    );
    assert_eq!(query(raw).subject_terms, vec!["slate", "basin", "spillway"]);
}

#[test]
fn explicit_subject_remains_ambiguous_when_separate_clauses_name_different_entities() {
    assert_eq!(
        explicit_query_subject("Which records mention Redwood Lock? Does Slate Basin differ?"),
        None
    );
}

#[test]
fn natural_language_subject_rejects_a_matching_topic_from_another_speaker() {
    let query = query("What pets does Jolene have?");
    let fact = candidate("Deborah: Cool, Jolene! Pets bring so much happiness.", None);
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);

    assert_eq!(
        evaluate_candidate(&query, &fact, &policy),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn exact_calendar_date_semantics_do_not_substitute_for_the_requested_action() {
    let query = query("What did Calvin buy on March 21, 2023?");
    let mut fact = candidate(
        "Calvin: On March 21, 2023, the music festival was my favorite.",
        Some(0.99),
    );
    fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2023-03-21T12:00:00Z")
        .expect("valid source timestamp")
        .with_timezone(&Utc);
    fact.fact.t_ingested = fact.fact.t_valid;
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(
        0.7,
        chrono::DateTime::parse_from_rfc3339("2023-03-22T00:00:00Z")
            .expect("valid cutoff")
            .with_timezone(&Utc),
        &access,
    );

    assert_eq!(
        evaluate_candidate(&query, &fact, &policy),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn calendar_purchase_query_rejects_get_to_experience_as_an_acquisition() {
    let query = query("What items did Calvin buy in March 2023?");
    let mut fact = candidate(
        "Calvin: Yeah, it's always a dream to see your favorites doing their thing! So glad you got to experience that.",
        Some(0.99),
    );
    fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2023-03-14T12:00:00Z")
        .expect("valid source timestamp")
        .with_timezone(&Utc);
    fact.fact.t_ingested = fact.fact.t_valid;
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(
        0.7,
        chrono::DateTime::parse_from_rfc3339("2023-04-01T00:00:00Z")
            .expect("valid cutoff")
            .with_timezone(&Utc),
        &access,
    );

    assert_eq!(
        evaluate_candidate(&query, &fact, &policy),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn calendar_purchase_query_accepts_direct_get_object_evidence() {
    let query = query("What items did Calvin buy in March 2023?");
    let mut fact = candidate("Calvin: I got a new car in March!", Some(0.99));
    fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2023-03-14T12:00:00Z")
        .expect("valid source timestamp")
        .with_timezone(&Utc);
    fact.fact.t_ingested = fact.fact.t_valid;
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(
        0.7,
        chrono::DateTime::parse_from_rfc3339("2023-04-01T00:00:00Z")
            .expect("valid cutoff")
            .with_timezone(&Utc),
        &access,
    );

    assert_eq!(
        evaluate_candidate(&query, &fact, &policy),
        AdmissionDecision::Admit(AdmissionBasis::CalendarAcquisition)
    );
}

#[test]
fn calendar_purchase_query_accepts_a_newly_owned_property() {
    let query = query("What items did Calvin buy in March 2023?");
    let mut fact = candidate(
        "Calvin: Something really exciting happened to me - I just had a big life change! Here's my new mansion - pretty cool huh?",
        Some(0.8),
    );
    fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2023-03-23T11:53:00Z")
        .expect("valid source timestamp")
        .with_timezone(&Utc);
    fact.fact.t_ingested = fact.fact.t_valid;
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(
        0.7,
        chrono::DateTime::parse_from_rfc3339("2023-04-01T00:00:00Z")
            .expect("valid cutoff")
            .with_timezone(&Utc),
        &access,
    );

    assert_eq!(
        evaluate_candidate(&query, &fact, &policy),
        AdmissionDecision::Admit(AdmissionBasis::CalendarAcquisition)
    );
}

#[test]
fn calendar_purchase_query_uses_direct_new_property_evidence_without_embedding_score() {
    let query = query("What items did Calvin buy in March 2023?");
    let mut fact = candidate(
        "Calvin: I just had a big life change! Here's my new mansion.",
        None,
    );
    fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2023-03-23T11:53:00Z")
        .expect("valid source timestamp")
        .with_timezone(&Utc);
    fact.fact.t_ingested = fact.fact.t_valid;
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(
        0.7,
        chrono::DateTime::parse_from_rfc3339("2023-04-01T00:00:00Z")
            .expect("valid cutoff")
            .with_timezone(&Utc),
        &access,
    );

    assert_eq!(
        evaluate_candidate(&query, &fact, &policy),
        AdmissionDecision::Admit(AdmissionBasis::CalendarAcquisition)
    );
}

#[test]
fn calendar_purchase_query_does_not_treat_getting_a_chance_as_an_acquisition() {
    let query = query("What items did Calvin buy in March 2023?");
    let mut fact = candidate(
        "Calvin: I got a chance to learn about Japanese culture in March.",
        None,
    );
    fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2023-03-23T11:53:00Z")
        .expect("valid source timestamp")
        .with_timezone(&Utc);
    fact.fact.t_ingested = fact.fact.t_valid;
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(
        0.7,
        chrono::DateTime::parse_from_rfc3339("2023-04-01T00:00:00Z")
            .expect("valid cutoff")
            .with_timezone(&Utc),
        &access,
    );

    assert_eq!(
        evaluate_candidate(&query, &fact, &policy),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn calendar_purchase_query_does_not_treat_a_new_job_as_property() {
    let query = query("What items did Calvin buy in March 2023?");
    let mut fact = candidate(
        "Calvin: I am excited about my new job and the opportunities ahead.",
        Some(0.99),
    );
    fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2023-03-23T11:53:00Z")
        .expect("valid source timestamp")
        .with_timezone(&Utc);
    fact.fact.t_ingested = fact.fact.t_valid;
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(
        0.7,
        chrono::DateTime::parse_from_rfc3339("2023-04-01T00:00:00Z")
            .expect("valid cutoff")
            .with_timezone(&Utc),
        &access,
    );

    assert_eq!(
        evaluate_candidate(&query, &fact, &policy),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn calendar_month_and_year_are_not_mandatory_identifiers() {
    assert!(
        query("What items did Calvin buy in March 2023?")
            .mandatory_reference_alternatives
            .is_empty()
    );
}

#[test]
fn quarter_period_is_not_mistaken_for_an_identifier() {
    let query = query("Q1 2026");

    assert!(query.mandatory_reference_alternatives.is_empty());
    assert_eq!(
        query.calendar_period,
        Some(CalendarPeriod {
            start: chrono::NaiveDate::from_ymd_opt(2026, 1, 1).expect("valid start"),
            end_exclusive: chrono::NaiveDate::from_ymd_opt(2026, 4, 1).expect("valid end"),
        })
    );
}

#[test]
fn fourth_quarter_period_ends_at_the_next_year_boundary() {
    let query = query("Q4 2026");

    assert_eq!(
        query.calendar_period,
        Some(CalendarPeriod {
            start: chrono::NaiveDate::from_ymd_opt(2026, 10, 1).expect("valid start"),
            end_exclusive: chrono::NaiveDate::from_ymd_opt(2027, 1, 1).expect("valid end"),
        })
    );
}

#[test]
fn quarter_period_accepts_the_year_before_the_quarter() {
    let query = query("2026 Q2");

    assert_eq!(
        query.calendar_period,
        Some(CalendarPeriod {
            start: chrono::NaiveDate::from_ymd_opt(2026, 4, 1).expect("valid start"),
            end_exclusive: chrono::NaiveDate::from_ymd_opt(2026, 7, 1).expect("valid end"),
        })
    );
}

#[test]
fn quarter_period_accepts_the_year_before_the_quarter_with_trailing_topic_terms() {
    let query = query("timeline of 2026 Q2 Atlas changes");

    assert_eq!(
        query.calendar_period,
        Some(CalendarPeriod {
            start: chrono::NaiveDate::from_ymd_opt(2026, 4, 1).expect("valid start"),
            end_exclusive: chrono::NaiveDate::from_ymd_opt(2026, 7, 1).expect("valid end"),
        })
    );
}

#[test]
fn timeline_admits_a_topically_supported_fact_inside_the_requested_quarter() {
    let query = timeline_query("timeline of Atlas changes in Q1 2026");
    let mut fact = candidate("Atlas planning started.", None);
    fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2026-01-05T09:00:00Z")
        .expect("valid reference date")
        .with_timezone(&Utc);
    fact.fact.t_ingested = fact.fact.t_valid;
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

    assert!(query.mandatory_reference_alternatives.is_empty());
    std::assert_matches!(
        evaluate_candidate(&query, &fact, &policy),
        AdmissionDecision::Admit(_)
    );
}

#[test]
fn timeline_rejects_a_topically_supported_fact_outside_the_requested_quarter() {
    let query = timeline_query("timeline of Atlas changes in Q1 2026");
    let mut fact = candidate("Atlas planning started.", None);
    fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2026-04-01T09:00:00Z")
        .expect("valid reference date")
        .with_timezone(&Utc);
    fact.fact.t_ingested = fact.fact.t_valid;
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

    assert_eq!(
        evaluate_candidate(&query, &fact, &policy),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn timeline_rejects_an_unrelated_fact_inside_the_requested_quarter() {
    let query = timeline_query("timeline of Atlas changes in Q1 2026");
    let mut fact = candidate("Northwind planning started.", None);
    fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2026-01-05T09:00:00Z")
        .expect("valid reference date")
        .with_timezone(&Utc);
    fact.fact.t_ingested = fact.fact.t_valid;
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

    assert_eq!(
        evaluate_candidate(&query, &fact, &policy),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn timeline_rejects_an_unrelated_project_sharing_only_the_generic_change_term() {
    let query = timeline_query("timeline of Atlas changes in Q1 2026");
    let mut fact = candidate("Trackly changes were approved.", None);
    fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2026-01-05T09:00:00Z")
        .expect("valid reference date")
        .with_timezone(&Utc);
    fact.fact.t_ingested = fact.fact.t_valid;
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

    assert_eq!(
        evaluate_candidate(&query, &fact, &policy),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn timeline_rejects_a_cross_project_release_note_with_shared_temporal_language() {
    let query = timeline_query("Show the timeline of Atlas changes during Q1 2026.");
    let mut fact = candidate(
        "Trackly route editor release note, 31 March 2026: During Q1 2026, the import queue moved from an in-memory list to IndexedDB. The change shipped on 24 March.",
        Some(0.85),
    );
    fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2026-03-31T16:00:00Z")
        .expect("valid reference date")
        .with_timezone(&Utc);
    fact.fact.t_ingested = fact.fact.t_valid;
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

    assert_eq!(
        evaluate_candidate(&query, &fact, &policy),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn timeline_rejects_a_conflicting_quarter_even_when_the_content_ends_with_punctuation() {
    let query = timeline_query("timeline of Atlas changes in Q1 2026");
    let mut fact = candidate("Atlas release completed in Q2 2026.", None);
    fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2026-01-05T09:00:00Z")
        .expect("valid reference date")
        .with_timezone(&Utc);
    fact.fact.t_ingested = fact.fact.t_valid;
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

    assert_eq!(
        evaluate_candidate(&query, &fact, &policy),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn calendar_month_rejects_a_relative_event_outside_the_requested_month() {
    let query = query("What bicycle did Mara buy in April 2023?");
    let mut fact = candidate("Mara just bought a bicycle yesterday.", None);
    fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2023-04-01T12:00:00Z")
        .expect("valid fact reference time")
        .with_timezone(&Utc);
    fact.fact.t_ingested = fact.fact.t_valid;
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, fact.fact.t_valid, &access);

    assert_eq!(
        evaluate_candidate(&query, &fact, &policy),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn calendar_month_admits_a_relative_event_inside_the_requested_month() {
    let query = query("What bicycle did Mara buy in March 2023?");
    let mut fact = candidate("Mara just bought a bicycle yesterday.", None);
    fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2023-04-01T12:00:00Z")
        .expect("valid fact reference time")
        .with_timezone(&Utc);
    fact.fact.t_ingested = fact.fact.t_valid;
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, fact.fact.t_valid, &access);

    std::assert_matches!(
        evaluate_candidate(&query, &fact, &policy),
        AdmissionDecision::Admit(_)
    );
}

#[test]
fn calendar_month_rejects_an_event_described_as_last_week_outside_the_requested_month() {
    let query = query("What bicycle did Mara buy in April 2023?");
    let mut fact = candidate("Mara just bought a bicycle last week.", None);
    fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2023-04-01T12:00:00Z")
        .expect("valid fact reference time")
        .with_timezone(&Utc);
    fact.fact.t_ingested = fact.fact.t_valid;
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, fact.fact.t_valid, &access);

    assert_eq!(
        evaluate_candidate(&query, &fact, &policy),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn calendar_month_admits_an_event_described_as_last_week_inside_the_requested_month() {
    let query = query("What bicycle did Mara buy in March 2023?");
    let mut fact = candidate("Mara just bought a bicycle last week.", None);
    fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2023-04-01T12:00:00Z")
        .expect("valid fact reference time")
        .with_timezone(&Utc);
    fact.fact.t_ingested = fact.fact.t_valid;
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, fact.fact.t_valid, &access);

    std::assert_matches!(
        evaluate_candidate(&query, &fact, &policy),
        AdmissionDecision::Admit(_)
    );
}

#[test]
fn calendar_month_rejects_conflicting_relative_days() {
    let query = query("What bicycle did Mara buy in April 2023?");
    let mut fact = candidate("Mara bought a bicycle yesterday and today.", None);
    fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2023-04-01T12:00:00Z")
        .expect("valid fact reference time")
        .with_timezone(&Utc);
    fact.fact.t_ingested = fact.fact.t_valid;
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, fact.fact.t_valid, &access);

    assert_eq!(
        evaluate_candidate(&query, &fact, &policy),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn iso_date_is_not_a_mandatory_identifier() {
    assert!(
        query("Which activity was James pursuing on 2022-03-16?")
            .mandatory_reference_alternatives
            .is_empty()
    );
}

fn evaluate(raw: &str, content: &str, similarity: Option<f64>) -> AdmissionDecision {
    let fact = candidate(content, similarity);
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);
    evaluate_candidate(&query(raw), &fact, &policy)
}

#[test]
fn russian_filler_words_do_not_admit_unrelated_fact() {
    assert_eq!(
        evaluate("Ну вот объект?", "Ну вот и отпуск.", None),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn zero_grounding_paraphrase_is_admitted_by_semantic_evidence() {
    assert_eq!(
        evaluate(
            "How does the service find conceptually related recollections?",
            "HNSW vectors retrieve stored facts by cosine similarity.",
            Some(0.9),
        ),
        AdmissionDecision::Admit(AdmissionBasis::Semantic)
    );
}

#[test]
fn task_reference_conflict_beats_high_semantic_similarity() {
    assert_eq!(
        evaluate(
            "Task 16 licenses",
            "Task 17 tracks sixteen active licenses.",
            Some(0.99),
        ),
        AdmissionDecision::Reject(RejectReason::ReferenceConflict)
    );
}

#[test]
fn explicit_negative_project_membership_beats_a_matching_task_number() {
    assert_eq!(
        evaluate(
            "HTTP bounded memory Task 16 diagnostics",
            "Task 16 validates touch gestures. It belongs to Trackly, not Memory MCP HTTP.",
            Some(0.99)
        ),
        AdmissionDecision::Reject(RejectReason::ReferenceConflict)
    );
}

#[test]
fn explicit_negative_project_membership_excludes_unqualified_content_queries() {
    assert_eq!(
        evaluate(
            "Which body measurements and diagnostics does the HTTP bounded memory plan require?",
            "Task 16 checks KML point import and touch gestures. It belongs to Trackly, not Memory MCP HTTP.",
            Some(0.99)
        ),
        AdmissionDecision::Reject(RejectReason::ReferenceConflict)
    );
}

#[test]
fn a_qualified_identifier_needs_topical_support_when_query_has_topic_terms() {
    assert_eq!(
        evaluate(
            "Task 16 in the Trackly mobile route editor plan",
            "Memory MCP HTTP bounded memory Task 16 checks body preflight diagnostics and refusal metrics.",
            Some(0.99)
        ),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn event_time_question_rejects_a_topically_related_fact_without_event_time() {
    assert_eq!(
        evaluate(
            "When did Caroline go to the LGBTQ support group?",
            "Caroline chose an adoption agency because it helps LGBTQ+ people. Its inclusivity and support spoke to her.",
            Some(0.99)
        ),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn event_time_question_rejects_a_different_topically_related_event_with_a_date() {
    assert_eq!(
        evaluate(
            "When did Caroline go to the LGBTQ support group?",
            "Melanie: Hey Caroline, since we last chatted, I ran a charity race for mental health last Saturday.",
            Some(0.99)
        ),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn event_time_must_share_a_sentence_with_topical_evidence() {
    assert_eq!(
        evaluate(
            "When did Caroline go to the LGBTQ support group?",
            "Caroline went to an LGBTQ support group. She ran a charity race last Saturday.",
            Some(0.99)
        ),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn event_time_rejects_a_different_event_even_when_the_queried_person_said_it() {
    assert_eq!(
        evaluate(
            "When did Caroline go to the LGBTQ support group?",
            "Caroline: I ran a charity race for mental health last Saturday.",
            Some(0.99)
        ),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn calendar_period_qualifier_does_not_change_a_content_question_to_event_time() {
    let query = query("What items did Calvin buy in March 2023?");
    assert_eq!(query.intent, AdmissionIntent::Content);
    assert!(query.content_terms.iter().any(|term| term == "buy"));
    assert!(!query.content_terms.iter().any(|term| term == "2023"));
}

#[test]
fn adjacent_month_calendar_browse_covers_both_months_without_a_topic_filter() {
    let query = query("Show records from March and April 2026");

    assert_eq!(
        query.calendar_period,
        Some(CalendarPeriod {
            start: chrono::NaiveDate::from_ymd_opt(2026, 3, 1).expect("valid start"),
            end_exclusive: chrono::NaiveDate::from_ymd_opt(2026, 5, 1).expect("valid end"),
        })
    );
    assert!(query.content_terms.is_empty());
}

#[test]
fn calendar_browse_keeps_a_specific_requested_topic() {
    let query = query("Show records about dogs from March and April 2026");

    assert_eq!(query.content_terms, vec!["dogs"]);
}

#[test]
fn month_year_content_query_admits_a_paraphrased_acquisition_in_that_period() {
    let query = query("What items did Calvin buy in March 2023?");
    let mut fact = candidate("Calvin: I just got a new car.", Some(0.99));
    fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2023-03-26T12:00:00Z")
        .expect("valid reference date")
        .with_timezone(&Utc);
    fact.fact.t_ingested = fact.fact.t_valid;
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

    assert_eq!(
        evaluate_candidate(&query, &fact, &policy),
        AdmissionDecision::Admit(AdmissionBasis::CalendarAcquisition)
    );
}

#[test]
fn calendar_period_only_query_admits_facts_whose_valid_time_is_in_period() {
    let query = query("March 2026");
    let mut fact = candidate("Quarterly launch review finalized.", None);
    fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2026-03-15T09:00:00Z")
        .expect("valid reference date")
        .with_timezone(&Utc);
    fact.fact.t_ingested = fact.fact.t_valid;
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

    assert_eq!(
        evaluate_candidate(&query, &fact, &policy),
        AdmissionDecision::Admit(AdmissionBasis::CalendarPeriod)
    );
}

#[test]
fn calendar_period_only_query_rejects_facts_outside_the_period() {
    let query = query("March 2026");
    let mut fact = candidate("Quarterly launch review finalized.", None);
    fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2026-04-15T09:00:00Z")
        .expect("valid reference date")
        .with_timezone(&Utc);
    fact.fact.t_ingested = fact.fact.t_valid;
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

    assert_eq!(
        evaluate_candidate(&query, &fact, &policy),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn calendar_period_and_topical_support_must_come_from_the_same_sentence() {
    let query = query("Atlas release in March 2026");
    let mut fact = candidate(
        "Atlas release happened in April 2026. Trackly release happened in March 2026.",
        None,
    );
    fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2026-04-15T09:00:00Z")
        .expect("valid reference date")
        .with_timezone(&Utc);
    fact.fact.t_ingested = fact.fact.t_valid;
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

    assert_eq!(
        evaluate_candidate(&query, &fact, &policy),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn episode_fallback_rejects_a_matching_topic_with_an_explicit_conflicting_period() {
    let query = query("Atlas cache updates in March 2026");
    let recorded_in_march = chrono::DateTime::parse_from_rfc3339("2026-03-15T09:00:00Z")
        .expect("valid reference date")
        .with_timezone(&Utc);

    assert!(!episode_candidate_is_admitted_at_reference_time(
        &query,
        "Atlas cache updates completed in April 2026.",
        Some(recorded_in_march),
    ));
}

#[test]
fn episode_fallback_keeps_an_explicit_matching_event_date_after_later_ingestion() {
    let query = query("Atlas cache updates in March 2026");
    let recorded_in_april = chrono::DateTime::parse_from_rfc3339("2026-04-15T09:00:00Z")
        .expect("valid reference date")
        .with_timezone(&Utc);

    assert!(episode_candidate_is_admitted_at_reference_time(
        &query,
        "Atlas cache updates completed in March 2026.",
        Some(recorded_in_april),
    ));
}

#[test]
fn relative_week_is_resolved_inside_a_month_year_query() {
    let query = query("What engineering project did Jolene finish in January 2023?");
    let mut fact = candidate(
        "Jolene: I finished an electrical engineering project last week.",
        Some(0.99),
    );
    fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2023-01-23T12:00:00Z")
        .expect("valid reference date")
        .with_timezone(&Utc);
    fact.fact.t_ingested = fact.fact.t_valid;
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

    assert_eq!(
        evaluate_candidate(&query, &fact, &policy),
        AdmissionDecision::Admit(AdmissionBasis::Lexical)
    );
}

#[test]
fn a_relative_week_does_not_establish_an_exact_calendar_date() {
    let query = query("What engineering project did Jolene finish on January 20, 2023?");
    let mut fact = candidate(
        "Jolene: I finished an electrical engineering project last week.",
        Some(0.99),
    );
    fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2023-01-23T12:00:00Z")
        .expect("valid reference date")
        .with_timezone(&Utc);
    fact.fact.t_ingested = fact.fact.t_valid;
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

    assert_eq!(
        evaluate_candidate(&query, &fact, &policy),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn explicit_date_and_matching_speaker_do_not_admit_an_unrelated_event() {
    let query = query("What did Calvin buy on March 21, 2023?");
    let mut fact = candidate("Calvin: The music festival was my favorite.", Some(0.99));
    fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2023-03-21T12:00:00Z")
        .expect("valid reference date")
        .with_timezone(&Utc);
    fact.fact.t_ingested = fact.fact.t_valid;
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

    assert_eq!(
        evaluate_candidate(&query, &fact, &policy),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn explicit_date_and_matching_subject_do_not_admit_the_opposite_transaction() {
    let query = query("What did Mara sell on March 31, 2023?");
    let mut fact = candidate("Mara: I bought a bicycle yesterday.", Some(0.99));
    fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2023-04-01T12:00:00Z")
        .expect("valid reference date")
        .with_timezone(&Utc);
    fact.fact.t_ingested = fact.fact.t_valid;
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

    assert_eq!(
        evaluate_candidate(&query, &fact, &policy),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn event_time_admits_an_elliptical_answer_with_a_matching_speaker_and_action() {
    assert_eq!(
        evaluate(
            "When did Morgan donate the family vehicle to a local charity?",
            "Morgan: I donated it yesterday.",
            Some(0.99)
        ),
        AdmissionDecision::Admit(AdmissionBasis::Semantic)
    );
}

#[test]
fn event_time_question_admits_a_fact_with_an_explicit_event_time() {
    assert_eq!(
        evaluate(
            "When did Caroline go to the LGBTQ support group?",
            "Caroline went to an LGBTQ support group yesterday.",
            Some(0.99)
        ),
        AdmissionDecision::Admit(AdmissionBasis::Lexical)
    );
}

#[test]
fn explicit_calendar_date_question_admits_relative_event_time_at_the_matching_reference_date() {
    let query = query("When did James go bowling on March 16, 2022?");
    assert_eq!(query.intent, AdmissionIntent::EventTime);
    let mut fact = candidate("James: Yesterday I went bowling.", Some(0.99));
    fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2022-03-17T12:00:00Z")
        .expect("valid reference date")
        .with_timezone(&Utc);
    fact.fact.t_ingested = fact.fact.t_valid;
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

    assert_eq!(
        evaluate_candidate(&query, &fact, &policy),
        AdmissionDecision::Admit(AdmissionBasis::Lexical)
    );
}

#[test]
fn explicit_calendar_date_question_rejects_relative_event_resolved_to_another_day() {
    let query = query("When did James go bowling on March 16, 2022?");
    let mut fact = candidate("James: Yesterday I went bowling.", Some(0.99));
    fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2022-03-18T12:00:00Z")
        .expect("valid reference date")
        .with_timezone(&Utc);
    fact.fact.t_ingested = fact.fact.t_valid;
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

    assert_eq!(
        evaluate_candidate(&query, &fact, &policy),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn event_time_episode_fallback_rejects_a_different_dated_event() {
    let evidence = query("When did Joanna first watch Eternal Sunshine of the Spotless Mind?");
    assert!(!episode_candidate_is_admitted(
        &evidence,
        "Joanna: Woo! I finally finished my first full screenplay and printed it last Tuesday."
    ));
}

#[test]
fn event_time_episode_fallback_admits_the_directly_supported_event() {
    let evidence = query("When did Joanna first watch Eternal Sunshine of the Spotless Mind?");
    assert!(episode_candidate_is_admitted(
        &evidence,
        "Joanna: I first watched Eternal Sunshine of the Spotless Mind last Tuesday."
    ));
}

#[test]
fn negative_project_membership_does_not_exclude_the_positive_project() {
    assert_eq!(
        evaluate(
            "Trackly Task 16 touch gestures",
            "Task 16 validates touch gestures. It belongs to Trackly, not Memory MCP HTTP.",
            Some(0.99)
        ),
        AdmissionDecision::Admit(AdmissionBasis::Reference)
    );
}

#[test]
fn negative_logging_rule_is_not_negative_project_membership() {
    assert_eq!(
        evaluate(
            "HTTP bounded memory Task 16 diagnostics",
            "Task 16 HTTP memory diagnostics must not log raw request content.",
            Some(0.99)
        ),
        AdmissionDecision::Admit(AdmissionBasis::Reference)
    );
}

#[test]
fn missing_specific_reference_is_not_admitted() {
    assert_eq!(
        evaluate(
            "Task 99999999 licenses",
            "The memory service manages customer licenses.",
            Some(0.99),
        ),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn exact_technical_identifier_survives() {
    assert_eq!(
        evaluate(
            "memory_mcp",
            "The memory_mcp binary starts the service.",
            None
        ),
        AdmissionDecision::Admit(AdmissionBasis::Reference)
    );
}

#[test]
fn exact_task_reference_alone_does_not_supply_topical_support() {
    assert_eq!(
        evaluate("Task 16 licensing", "Task 16 is important.", None),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
    assert_eq!(
        evaluate("Task 16 licenses", "Task 16 grants licenses.", None),
        AdmissionDecision::Admit(AdmissionBasis::Reference)
    );
}

#[test]
fn exact_reference_uses_topical_hits_without_dilution_from_long_query_filler() {
    let query = query(
        "Current approved implementation plan HTTP bounded memory progress Task 16 preflight metrics, warnings, worktree status and rulings",
    );
    let fact = candidate(
        "Task 16: HTTP preflight diagnostics record refused requests and observed body size.",
        None,
    );
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);

    assert_eq!(
        evaluate_candidate(&query, &fact, &policy),
        AdmissionDecision::Admit(AdmissionBasis::Reference)
    );
}

#[test]
fn source_expanded_fact_inherits_reference_from_its_admitted_episode() {
    let query = query(
        "Current approved implementation plan HTTP bounded memory progress Task 16 preflight metrics, warnings, worktree status and rulings",
    );
    let mut sibling = candidate(
        "HTTP preflight refused events log the request id and observed body length.",
        None,
    );
    sibling.fact.source_episode = "episode:task-16".to_string();
    sibling.retrieval_tier = RetrievalTier::SourceExpanded;
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);

    assert_eq!(
        evaluate_candidate(&query, &sibling, &policy),
        AdmissionDecision::Admit(AdmissionBasis::QualifiedSourceEpisode)
    );
}

#[test]
fn direct_fact_cannot_inherit_a_qualified_episode_reference() {
    let query = query("Task 16 HTTP access log fields");
    let fact = candidate(
        "HTTP access logs should include request_id and duration_ms.",
        None,
    );
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);

    assert_eq!(
        evaluate_candidate(&query, &fact, &policy),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn source_expansion_does_not_admit_an_unrelated_sibling() {
    let query = query("Task 16 HTTP access log fields");
    let mut sibling = candidate("The support team scheduled a customer interview.", None);
    sibling.retrieval_tier = RetrievalTier::SourceExpanded;
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);

    assert_eq!(
        evaluate_candidate(&query, &sibling, &policy),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn url_scheme_alone_is_not_content_evidence() {
    assert_eq!(
        evaluate(
            "https://docs.example.com/guide",
            "https://docs.example.com/guide",
            None
        ),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn short_exact_query_is_admitted_without_global_bypass() {
    assert_eq!(
        evaluate("tracing", "Tracing records stage durations.", None),
        AdmissionDecision::Admit(AdmissionBasis::Lexical)
    );
    assert_eq!(
        evaluate("tracing", "The team uses a memory server.", None),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn native_full_text_match_admits_a_single_stemmed_term() {
    let mut gazprom = candidate("Иван работает в Газпроме.", None);
    gazprom.evidence.native_full_text_match = true;
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);

    assert_eq!(
        evaluate_candidate(&query("Газпром"), &gazprom, &policy),
        AdmissionDecision::Admit(AdmissionBasis::Lexical)
    );
}

#[test]
fn exact_index_key_terms_are_lexical_admission_evidence() {
    let mut person = candidate("Quarterly launch review finalized.", None);
    person.fact.index_keys = vec!["Alice Smith".to_string()];
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);

    assert_eq!(
        evaluate_candidate(&query("Alice Smith"), &person, &policy),
        AdmissionDecision::Admit(AdmissionBasis::Lexical)
    );
}

#[test]
fn exact_source_episode_reference_matches_candidate_identity() {
    let mut episode_fact = candidate(
        "Checklist entry: cert rotation scheduled, token refresh in progress, ports 5223 and 443 open",
        None,
    );
    episode_fact.fact.source_episode = "episode:fts_test_2".to_string();
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);

    assert_eq!(
        evaluate_candidate(
            &query("mobile certs tokens ports episode:fts_test_2"),
            &episode_fact,
            &policy,
        ),
        AdmissionDecision::Admit(AdmissionBasis::Reference)
    );
}

#[test]
fn multi_term_lexical_admission_requires_at_least_two_content_hits() {
    assert_eq!(
        evaluate(
            "tracing database recovery policy",
            "Tracing records spans.",
            None,
        ),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
    assert_eq!(
        evaluate(
            "tracing database recovery policy",
            "Tracing recovery emits spans.",
            None,
        ),
        AdmissionDecision::Admit(AdmissionBasis::Lexical)
    );
}

#[test]
fn bare_count_number_is_not_promoted_to_a_task_reference() {
    let evidence = query("How many 16 licenses are active?");
    assert_eq!(evidence.intent, AdmissionIntent::Count);
    assert!(evidence.mandatory_reference_alternatives.is_empty());
}

#[test]
fn project_alias_is_not_used_as_content_support() {
    assert_eq!(
        evaluate(
            "In the Memory MCP project, why does tracing fail?",
            "Tracing fails when the HNSW index is unavailable.",
            None,
        ),
        AdmissionDecision::Admit(AdmissionBasis::Lexical)
    );
    assert_eq!(
        evaluate(
            "In the Memory MCP project, why does tracing fail?",
            "The Memory MCP project maintains glossary records.",
            None,
        ),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn empty_query_preserves_browse_behavior() {
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);
    assert_eq!(
        evaluate_candidate(&query("  "), &candidate("Any stored fact.", None), &policy),
        AdmissionDecision::Admit(AdmissionBasis::Browse)
    );
}

#[test]
fn unicode_qualified_reference_requires_an_exact_target() {
    assert_eq!(
        evaluate("Задача-42 доступ", "Задача-42: доступ включён.", None),
        AdmissionDecision::Admit(AdmissionBasis::Reference)
    );
    assert_eq!(
        evaluate("Задача-42 доступ", "Задача-43: доступ включён.", Some(0.99)),
        AdmissionDecision::Reject(RejectReason::ReferenceConflict)
    );
}

#[test]
fn stale_and_denied_candidates_are_rejected_before_relevance() {
    let mut stale = candidate("tracing records stage durations", Some(0.99));
    stale.fact.t_valid = Utc::now() + chrono::Duration::days(1);
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);
    assert_eq!(
        evaluate_candidate(&query("tracing"), &stale, &policy),
        AdmissionDecision::Reject(RejectReason::AccessOrTime)
    );

    let mut denied = candidate("tracing records stage durations", Some(0.99));
    denied.fact.policy_tags = vec!["secret".to_string()];
    let restricted = AccessPayload {
        allowed_tags: Some(vec!["public".to_string()]),
        ..AccessPayload::default()
    };
    let restricted_policy = AdmissionPolicy::new(0.7, Utc::now(), &restricted);
    assert_eq!(
        evaluate_candidate(&query("tracing"), &denied, &restricted_policy),
        AdmissionDecision::Reject(RejectReason::AccessOrTime)
    );
}

#[test]
fn graph_expansion_alone_is_not_admission_evidence() {
    let mut fact = candidate("An unrelated stored note.", None);
    fact.retrieval_tier = RetrievalTier::GraphExpanded;
    fact.graph_trace = Some(crate::memory::retrieval::graph::GraphTrace {
        anchor_entity_id: "entity:tracing".to_string(),
        anchor_origin: crate::memory::retrieval::types::GraphAnchorOrigin::QueryEntity {
            entity_id: "entity:tracing".to_string(),
        },
        anchor_canonical_name: "Tracing".to_string(),
        hop_count: 1,
        path: vec!["entity:tracing".to_string(), "entity:other".to_string()],
    });
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);
    assert_eq!(
        evaluate_candidate(&query("tracing reliability"), &fact, &policy),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn non_finite_semantic_scores_are_never_admitted() {
    assert_eq!(
        evaluate(
            "tracing reliability",
            "A relevant tracing note.",
            Some(f64::NAN)
        ),
        AdmissionDecision::Reject(RejectReason::NonFiniteScore)
    );
}

#[test]
fn entity_match_does_not_admit_an_unrelated_attribute_question() {
    let mut fact = candidate("Mara is a product manager for the launch.", None);
    fact.fact.entity_links = vec!["entity:mara".into()];
    let evidence = build_query_evidence(
        Some("What is Mara's favourite cuisine?"),
        vec!["entity:mara".into()],
        &[],
        &QueryFlags::default(),
    );
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);
    assert_eq!(
        evaluate_candidate(&evidence, &fact, &policy),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn resolved_entity_link_is_retained_as_candidate_evidence() {
    let mut linked = candidate("A product manager owns the launch plan.", None);
    linked.fact.entity_links = vec!["entity:ana".to_string()];
    let query = build_query_evidence(
        Some("Ana"),
        vec!["entity:ana".to_string()],
        &[],
        &QueryFlags::default(),
    );
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);
    assert_eq!(
        evaluate_candidate(&query, &linked, &policy),
        AdmissionDecision::Admit(AdmissionBasis::Entity)
    );

    let admitted = admit_ranked_candidates(
        &query,
        vec![linked],
        &policy,
        #[cfg(feature = "eval-support")]
        None,
    );
    assert_eq!(admitted.len(), 1);
    assert_eq!(admitted[0].evidence.resolved_entity_ids, vec!["entity:ana"]);
    assert_eq!(
        admitted[0].evidence.admission_basis,
        Some(AdmissionBasis::Entity)
    );
}

#[test]
fn relationship_intent_accepts_graph_evidence_with_known_anchor_origin() {
    let query = build_query_evidence(
        Some("What is the connection path between Alice and Atlas?"),
        Vec::new(),
        &[],
        &QueryFlags {
            wants_graph_path: true,
            ..QueryFlags::default()
        },
    );
    assert_eq!(query.intent, AdmissionIntent::Relationship);

    let mut graph_candidate = candidate("An unrelated stored note.", None);
    graph_candidate.evidence.graph_anchor_origin = Some(
        crate::memory::retrieval::types::GraphAnchorOrigin::QueryEntity {
            entity_id: "entity:alice".to_string(),
        },
    );
    graph_candidate.evidence.hop_count = Some(2);
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);

    assert_eq!(
        evaluate_candidate(&query, &graph_candidate, &policy),
        AdmissionDecision::Admit(AdmissionBasis::GraphRelationship)
    );
}

#[test]
fn graph_seed_limit_is_32_and_keeps_stable_admitted_order() {
    let query = query("alpha beta context");
    let mut facts = vec![candidate("alpha only", None).fact];
    for index in 1..=40 {
        let mut fact = candidate(&format!("alpha beta context evidence {index}"), None).fact;
        fact.fact_id = format!("fact:seed-{index:02}");
        facts.push(fact);
    }

    let selected = crate::memory::retrieval::graph::admitted_graph_seed_facts(&query, &facts);

    assert_eq!(selected.len(), 32);
    let selected_ids = selected
        .iter()
        .map(|fact| fact.fact_id.as_str())
        .collect::<Vec<_>>();
    let expected_ids = (1..=32)
        .map(|index| format!("fact:seed-{index:02}"))
        .collect::<Vec<_>>();
    assert_eq!(
        selected_ids,
        expected_ids.iter().map(String::as_str).collect::<Vec<_>>()
    );
}

#[test]
fn graph_evidence_does_not_admit_general_content_queries() {
    let mut graph_candidate = candidate("An unrelated stored note.", None);
    graph_candidate.evidence.graph_anchor_origin = Some(
        crate::memory::retrieval::types::GraphAnchorOrigin::QueryEntity {
            entity_id: "entity:alice".to_string(),
        },
    );
    graph_candidate.evidence.hop_count = Some(1);
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);

    assert_eq!(
        evaluate_candidate(&query("tracing reliability"), &graph_candidate, &policy),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn matched_community_summary_admits_its_linked_member_fact() {
    let mut linked = candidate("An unrelated stored note.", None);
    linked.fact.entity_links = vec!["entity:alpha".to_string()];
    linked.evidence.community = Some(super::super::types::CommunityAdmissionEvidence {
        community_id: "community:alpha".to_string(),
        member_entity_id: "entity:alpha".to_string(),
        summary_terms: vec![
            "alpha".to_string(),
            "launch".to_string(),
            "workstream".to_string(),
        ],
        matched_summary_terms: vec!["launch".to_string(), "workstream".to_string()],
    });
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);

    assert_eq!(
        evaluate_candidate(&query("launch workstream"), &linked, &policy),
        AdmissionDecision::Admit(AdmissionBasis::CommunitySummary)
    );
}

#[test]
fn community_summary_cannot_admit_a_fact_outside_its_membership() {
    let mut unlinked = candidate("An unrelated stored note.", None);
    unlinked.fact.entity_links = vec!["entity:beta".to_string()];
    unlinked.evidence.community = Some(super::super::types::CommunityAdmissionEvidence {
        community_id: "community:alpha".to_string(),
        member_entity_id: "entity:alpha".to_string(),
        summary_terms: vec![
            "alpha".to_string(),
            "launch".to_string(),
            "workstream".to_string(),
        ],
        matched_summary_terms: vec!["launch".to_string(), "workstream".to_string()],
    });
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);

    assert_eq!(
        evaluate_candidate(&query("launch workstream"), &unlinked, &policy),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn community_summary_must_meet_the_query_content_floor() {
    let mut linked = candidate("An unrelated stored note.", None);
    linked.fact.entity_links = vec!["entity:alpha".to_string()];
    linked.evidence.community = Some(super::super::types::CommunityAdmissionEvidence {
        community_id: "community:alpha".to_string(),
        member_entity_id: "entity:alpha".to_string(),
        summary_terms: vec!["alpha".to_string(), "launch".to_string()],
        matched_summary_terms: vec!["launch".to_string()],
    });
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);

    assert_eq!(
        evaluate_candidate(&query("launch workstream"), &linked, &policy),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn repeated_query_topic_admits_experience_with_matching_index_keys() {
    let mut experience = candidate("I prefer quiet hotels away from nightlife.", None);
    experience.fact.fact_type = "experience".to_string();
    experience.fact.index_keys = vec!["conference".to_string(), "hotel".to_string()];
    let mut query = query("conference venue");
    query.repeated_topics = vec![super::super::types::RepeatedTopicEvidence {
        term: "hotel".to_string(),
        supporting_fact_ids: vec![
            "fact:conference-one".to_string(),
            "fact:conference-two".to_string(),
        ],
    }];
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);

    assert_eq!(
        evaluate_candidate(&query, &experience, &policy),
        AdmissionDecision::Admit(AdmissionBasis::RepeatedTopic)
    );
}

#[test]
fn one_fact_cannot_establish_a_repeated_topic_experience_path() {
    let mut experience = candidate("I prefer quiet hotels away from nightlife.", None);
    experience.fact.fact_type = "experience".to_string();
    experience.fact.index_keys = vec!["conference".to_string(), "hotel".to_string()];
    let mut query = query("conference venue");
    query.repeated_topics = vec![super::super::types::RepeatedTopicEvidence {
        term: "hotel".to_string(),
        supporting_fact_ids: vec!["fact:conference-one".to_string()],
    }];
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);

    assert_eq!(
        evaluate_candidate(&query, &experience, &policy),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn relationship_intent_rejects_graph_evidence_without_anchor_origin() {
    let query = build_query_evidence(
        Some("What is the connection path between Alice and Atlas?"),
        Vec::new(),
        &[],
        &QueryFlags {
            wants_graph_path: true,
            ..QueryFlags::default()
        },
    );
    let mut graph_candidate = candidate("An unrelated stored note.", None);
    graph_candidate.evidence.hop_count = Some(2);
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);

    assert_eq!(
        evaluate_candidate(&query, &graph_candidate, &policy),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn adjacent_month_query_admits_an_april_fact() {
    let mut fact = candidate("The annual review was approved.", None);
    fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2026-04-15T09:00:00Z")
        .expect("valid reference date")
        .with_timezone(&Utc);
    fact.fact.t_ingested = fact.fact.t_valid;
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

    assert_eq!(
        evaluate_candidate(
            &query("Show records from March and April 2026"),
            &fact,
            &policy,
        ),
        AdmissionDecision::Admit(AdmissionBasis::CalendarPeriod)
    );
}

#[test]
fn adjacent_month_query_admits_a_december_fact_at_year_end() {
    let query = query("November December 2026");
    let mut fact = candidate("The annual review was approved.", None);
    fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2026-12-31T23:59:00Z")
        .expect("valid reference date")
        .with_timezone(&Utc);
    fact.fact.t_ingested = fact.fact.t_valid;
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

    assert_eq!(
        evaluate_candidate(&query, &fact, &policy),
        AdmissionDecision::Admit(AdmissionBasis::CalendarPeriod)
    );
}

#[test]
fn adjacent_month_query_rejects_a_fact_after_the_year_boundary() {
    let query = query("November December 2026");
    let mut fact = candidate("The annual review was approved.", None);
    fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2027-01-01T00:00:00Z")
        .expect("valid reference date")
        .with_timezone(&Utc);
    fact.fact.t_ingested = fact.fact.t_valid;
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

    assert_eq!(
        evaluate_candidate(&query, &fact, &policy),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn semantic_calendar_admission_rejects_getting_a_chance_as_a_purchase() {
    let mut fact = candidate(
        "Calvin: I'm so excited to learn about Japanese culture and get a chance to expand.",
        Some(0.99),
    );
    fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2023-03-23T12:00:00Z")
        .expect("valid source reference date")
        .with_timezone(&Utc);
    fact.fact.t_ingested = fact.fact.t_valid;
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

    assert_eq!(
        evaluate_candidate(
            &query("What items did Calvin buy in March 2023?"),
            &fact,
            &policy,
        ),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn purchase_query_accepts_getting_a_new_item_in_the_requested_period() {
    let mut fact = candidate("Calvin: I just got a new car and it's amazing.", Some(0.99));
    fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2023-03-26T12:00:00Z")
        .expect("valid source reference date")
        .with_timezone(&Utc);
    fact.fact.t_ingested = fact.fact.t_valid;
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

    assert_eq!(
        evaluate_candidate(
            &query("What items did Calvin buy in March 2023?"),
            &fact,
            &policy,
        ),
        AdmissionDecision::Admit(AdmissionBasis::CalendarAcquisition)
    );
}

#[test]
fn calendar_purchase_admission_rejects_a_different_requested_object() {
    let mut fact = candidate("Calvin: I bought a new bicycle in March 2023.", Some(0.99));
    fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2023-03-26T12:00:00Z")
        .expect("valid source reference date")
        .with_timezone(&Utc);
    fact.fact.t_ingested = fact.fact.t_valid;
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

    assert_eq!(
        evaluate_candidate(
            &query("Which car did Calvin buy in March 2023?"),
            &fact,
            &policy
        ),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn calendar_purchase_admission_requires_the_requested_reference() {
    let mut fact = candidate("Calvin: I bought a new car in March 2023.", Some(0.99));
    fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2023-03-26T12:00:00Z")
        .expect("valid source reference date")
        .with_timezone(&Utc);
    fact.fact.t_ingested = fact.fact.t_valid;
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

    assert_eq!(
        evaluate_candidate(
            &query("Which car did Calvin buy for task OPS-42 in March 2023?"),
            &fact,
            &policy,
        ),
        AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
    );
}

#[test]
fn explicit_requested_subject_assertion_is_not_rejected_for_a_different_speaker() {
    let fact = candidate("Deborah: Jolene has two cats.", Some(0.99));
    let query = build_query_evidence(
        Some("What pets does Jolene have?"),
        Vec::new(),
        &["Jolene".to_string()],
        &QueryFlags::default(),
    );
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);

    std::assert_matches!(
        evaluate_candidate(&query, &fact, &policy),
        AdmissionDecision::Admit(_)
    );
}

#[test]
fn a_vocative_does_not_make_a_different_speakers_fact_about_the_subject() {
    let fact = candidate("Deborah: Jolene, I have two pets.", Some(0.99));
    let query = build_query_evidence(
        Some("What pets does Jolene have?"),
        Vec::new(),
        &["Jolene".to_string()],
        &QueryFlags::default(),
    );
    let access = AccessPayload::default();
    let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);

    std::assert_matches!(
        evaluate_candidate(&query, &fact, &policy),
        AdmissionDecision::Reject(_)
    );
}

#[test]
fn raw_episode_fallback_must_not_mistake_a_vocative_for_subject_attribution() {
    let query = build_query_evidence(
        Some("What pets does Jolene have?"),
        Vec::new(),
        &["Jolene".to_string()],
        &QueryFlags::default(),
    );
    let advice = "Deborah: Jolene, I have two pets.";

    assert!(!episode_candidate_is_admitted_at_reference_time(
        &query, advice, None
    ));
    assert!(!episode_candidate_is_rerankable_at_reference_time(
        &query, advice, None
    ));
}
