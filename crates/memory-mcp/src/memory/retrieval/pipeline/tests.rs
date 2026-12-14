use super::*;
use crate::memory::retrieval::types::RetrievalTier;
use crate::models::Fact;

fn create_test_fact(fact_id: &str, content: &str, t_valid: chrono::DateTime<chrono::Utc>) -> Fact {
    Fact {
        fact_id: fact_id.to_string(),
        fact_type: "note".to_string(),
        content: content.to_string(),
        quote: content.to_string(),
        source_episode: "episode:test".to_string(),
        t_valid,
        t_ingested: t_valid,
        t_invalid: None,
        t_invalid_ingested: None,
        confidence: 1.0,
        index_keys: vec![],
        access_count: 0,
        last_accessed: None,
        entity_links: vec![],
        scope: "org".to_string(),
        policy_tags: vec![],
        provenance: crate::models::Provenance::manual(),
        ft_score: 0.0,
    }
}

fn create_ranked_test_fact(
    fact_id: &str,
    content: &str,
    tier: RetrievalTier,
    t_valid: chrono::DateTime<chrono::Utc>,
) -> RankedContextFact {
    RankedContextFact {
        fact: create_test_fact(fact_id, content, t_valid),
        evidence: crate::memory::retrieval::types::CandidateEvidence::default(),
        rationale: "test rationale".to_string(),
        retrieval_tier: tier,
        fusion_score: 1.0,
        source_priority: 0,
        decayed_confidence: 1.0,
        query_alignment_factor: 1.0,
        grounding_score: 1.0,
        semantic_available: false,
        matched_query_terms: Vec::new(),
        graph_trace: None,
    }
}

pub(super) fn episode_item(content: &str) -> AssembledContextItem {
    AssembledContextItem {
        fact_id: "episode_fallback:episode:july".to_string(),
        content: content.to_string(),
        quote: content.to_string(),
        source_episode: "episode:july".to_string(),
        confidence: 1.0,
        provenance: serde_json::json!({"episode_fallback": true}),
        rationale: "fallback".to_string(),
        retrieval_tier: Some("fallback".to_string()),
        ..Default::default()
    }
}

#[test]
fn selected_context_carries_episode_fallback_decision() {
    let selection = SelectedContext {
        selected: Vec::new(),
        ranked_candidates: Vec::new(),
        episode_fallback_items: Vec::new(),
        episode_fallback_source_anchors: Vec::new(),
        prefer_episode_content: true,
    };
    assert!(selection.prefer_episode_content);
}

fn query_terms() -> Vec<String> {
    crate::shared::search::search_query_terms("platform planning notes july 2025")
}

#[test]
fn decide_uses_episodes_when_episode_overlap_is_stronger() {
    let fact_time = chrono::DateTime::parse_from_rfc3339("2025-07-13T10:00:00Z")
        .expect("fact timestamp")
        .with_timezone(&chrono::Utc);
    // The ranked fact has no lexical overlap with the query terms.
    let selected = vec![create_ranked_test_fact(
        "fact:noise",
        "Acme Corp quarterly renewal workflow.",
        RetrievalTier::Direct,
        fact_time,
    )];
    let episodes = vec![episode_item(
        "Platform planning notes July 2025: release scope, integrations, and response workflow updates.",
    )];

    let decision = EpisodeFallbackStrategy.decide(&selected, &episodes, &query_terms());
    assert_eq!(decision, FallbackDecision::UseEpisodes);
}

#[test]
fn decide_uses_ranked_when_fact_overlap_is_equal_or_better() {
    let fact_time = chrono::DateTime::parse_from_rfc3339("2025-07-13T10:00:00Z")
        .expect("fact timestamp")
        .with_timezone(&chrono::Utc);
    // The ranked fact directly matches the query terms.
    let selected = vec![create_ranked_test_fact(
        "fact:strong",
        "Platform planning notes July 2025 for release scope and integrations.",
        RetrievalTier::Direct,
        fact_time,
    )];
    let episodes = vec![episode_item(
        "Platform notes July 2025 with rollout reminders.",
    )];

    let decision = EpisodeFallbackStrategy.decide(&selected, &episodes, &query_terms());
    assert_eq!(decision, FallbackDecision::UseRanked);
}

#[test]
fn decide_uses_ranked_when_no_episode_items_exist() {
    let fact_time = chrono::DateTime::parse_from_rfc3339("2025-07-13T10:00:00Z")
        .expect("fact timestamp")
        .with_timezone(&chrono::Utc);
    let selected = vec![create_ranked_test_fact(
        "fact:weak",
        "Acme Corp quarterly renewal workflow.",
        RetrievalTier::Direct,
        fact_time,
    )];

    let decision = EpisodeFallbackStrategy.decide(&selected, &[], &query_terms());
    assert_eq!(decision, FallbackDecision::UseRanked);
}

#[test]
fn decide_uses_ranked_when_graph_tier_is_present() {
    let fact_time = chrono::DateTime::parse_from_rfc3339("2025-07-13T10:00:00Z")
        .expect("fact timestamp")
        .with_timezone(&chrono::Utc);
    // Graph-expanded facts block the episode rescue regardless of overlap.
    let selected = vec![create_ranked_test_fact(
        "fact:graph",
        "Acme Corp quarterly renewal workflow.",
        RetrievalTier::GraphExpanded,
        fact_time,
    )];
    let episodes = vec![episode_item(
        "Platform planning notes July 2025: release scope, integrations, and response workflow updates.",
    )];

    let decision = EpisodeFallbackStrategy.decide(&selected, &episodes, &query_terms());
    assert_eq!(decision, FallbackDecision::UseRanked);
}
