use super::super::tests::episode_item;
use super::*;
#[test]
fn query_requests_multiple_evidence_for_plural_targets_and_cross_person_questions() {
    for query in [
        "What programming languages has James worked with?",
        "What pets does Jolene have?",
        "What types of movies does Nate enjoy watching the most?",
        "Where has Evan been on roadtrips with his family?",
        "What items did Calvin buy in March 2023?",
        "How do Jon and Gina both like to destress?",
        "Which body measurements and diagnostics does the HTTP plan require?",
    ] {
        assert!(
            query_requests_multiple_evidence(query),
            "the query requests multiple pieces of evidence: {query}"
        );
    }
}

#[test]
fn query_requests_multiple_evidence_rejects_singular_questions_and_proper_names() {
    for query in [
        "What did the charity race raise awareness for?",
        "What is John's main focus in local politics?",
        "Which year did Audrey adopt the first three of her dogs?",
        "What type of car did Evan get after his old Prius broke down?",
        "What type of movies does Nate enjoy watching the most?",
        "Which team did John sign with on 21 May, 2023?",
    ] {
        assert!(
            !query_requests_multiple_evidence(query),
            "the query requests one answer: {query}"
        );
    }
}

#[test]
fn singular_query_keeps_only_the_highest_ranked_item_per_source_group() {
    let mut primary = episode_item("best match");
    primary.source_episode = "episode:primary".to_string();
    let mut distractor = episode_item("weaker related match");
    distractor.source_episode = "episode:distractor".to_string();
    let mut separate_session = episode_item("different conversation session");
    separate_session.source_episode = "episode:separate".to_string();
    let groups = HashMap::from([
        ("episode:primary".to_string(), "session:a".to_string()),
        ("episode:distractor".to_string(), "session:a".to_string()),
        ("episode:separate".to_string(), "session:b".to_string()),
    ]);

    let selected = retain_best_source_group_items(
        vec![primary, distractor, separate_session],
        &groups,
        &HashSet::new(),
        &HashMap::new(),
    );

    assert_eq!(
        selected
            .iter()
            .map(|item| item.source_episode.as_str())
            .collect::<Vec<_>>(),
        ["episode:primary", "episode:separate"]
    );
}

#[test]
fn direct_source_question_bundle_survives_singular_group_deduplication() {
    let mut answer = episode_item("answer");
    answer.source_episode = "episode:answer".to_string();
    let mut antecedent = episode_item("query related antecedent");
    antecedent.source_episode = "episode:antecedent".to_string();
    let mut distractor = episode_item("unrelated source turn");
    distractor.source_episode = "episode:distractor".to_string();
    let groups = HashMap::from([
        ("episode:answer".to_string(), "session:a".to_string()),
        ("episode:antecedent".to_string(), "session:a".to_string()),
        ("episode:distractor".to_string(), "session:a".to_string()),
    ]);
    let direct_bundle = HashSet::from([
        ("session:a".to_string(), "episode:answer".to_string()),
        ("session:a".to_string(), "episode:antecedent".to_string()),
    ]);

    let selected = retain_best_source_group_items(
        vec![answer, antecedent, distractor],
        &groups,
        &direct_bundle,
        &HashMap::new(),
    );

    assert_eq!(
        selected
            .iter()
            .map(|item| item.source_episode.as_str())
            .collect::<Vec<_>>(),
        ["episode:answer", "episode:antecedent"]
    );
}

#[test]
fn direct_lexical_evidence_precedes_a_higher_scoring_graph_neighbor_in_the_same_group() {
    let mut graph_neighbor = episode_item("semantically related graph neighbor");
    graph_neighbor.source_episode = "episode:graph".to_string();
    graph_neighbor.retrieval_tier = Some("graph".to_string());
    graph_neighbor.provenance["retrieval_admission"] = serde_json::json!({"basis": "semantic"});
    graph_neighbor.provenance["reranking"] = serde_json::json!({"relevance_logit": 1.19});

    let mut direct = episode_item("direct lexical answer");
    direct.source_episode = "episode:direct".to_string();
    direct.retrieval_tier = Some("direct".to_string());
    direct.provenance["retrieval_admission"] = serde_json::json!({
        "basis": "lexical",
        "matched_content_terms": ["charity", "race", "awareness"]
    });
    direct.provenance["reranking"] = serde_json::json!({"relevance_logit": 1.02});

    let groups = HashMap::from([
        ("episode:graph".to_string(), "session:a".to_string()),
        ("episode:direct".to_string(), "session:a".to_string()),
    ]);

    let selected = retain_best_source_group_items(
        vec![graph_neighbor, direct],
        &groups,
        &HashSet::new(),
        &HashMap::new(),
    );

    assert_eq!(
        selected
            .iter()
            .map(|item| item.source_episode.as_str())
            .collect::<Vec<_>>(),
        ["episode:direct"]
    );
}

#[test]
fn source_answer_must_belong_to_a_named_subject_in_the_query() {
    let subjects = vec!["evan".to_string()];

    assert!(episode_speaker_matches_subject(
        "Evan: We went to the Rockies.",
        &subjects
    ));
    assert!(!episode_speaker_matches_subject(
        "Sam: We went to the Rockies.",
        &subjects
    ));
}
