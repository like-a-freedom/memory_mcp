//! Integration regressions at ingest → extract → recall, independent of NER labels.
use memory_mcp::service::MemoryService;
use memory_mcp::service::memory_container_shims::{
    memory_capabilities_assemble_context::AssembleContextCapability,
    memory_capabilities_extract::ExtractCapability, memory_capabilities_ingest::IngestCapability,
};
use serde_json::json;

async fn store_source(service: &MemoryService, id: &str, content: &str) -> String {
    let request = serde_json::from_value(json!({"source_type":"document","source_id":id,"content":content,"t_ref":"2026-11-29T10:00:00Z"})).unwrap();
    let episode = IngestCapability::ingest_from_service(service, request, None)
        .await
        .unwrap();
    ExtractCapability::extract_from_service(service, &episode, None, None)
        .await
        .unwrap();
    episode
}

#[tokio::test]
async fn verification_recalls_a_numbered_source_without_requiring_its_ner_label() {
    let service = eval_harness::test_support::make_service().await;
    let episode = store_source(&service, "reopened", "Studio 54 reopened.").await;
    store_source(&service, "closed", "Studio 55 closed.").await;
    let request =
        serde_json::from_value(json!({"query":"Did Studio 54 reopen?","budget":1})).unwrap();
    let items = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        AssembleContextCapability::assemble_context_from_service(&service, request),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(
        items.iter().any(
            |item| item.source_episode == episode && item.quote.contains("Studio 54 reopened.")
        ),
        "verification needs the source even if its derived entities are absent: {items:?}"
    );
}

#[tokio::test]
async fn verification_can_recall_evidence_against_its_false_premise() {
    let service = eval_harness::test_support::make_service().await;
    let episode = store_source(&service, "open", "Studio 54 reopened.").await;
    store_source(&service, "other-closed", "Studio 55 closed.").await;
    let request =
        serde_json::from_value(json!({"query":"Is Studio 54 closed?","budget":1})).unwrap();
    let items = AssembleContextCapability::assemble_context_from_service(&service, request)
        .await
        .unwrap();
    assert!(
        items
            .iter()
            .any(|item| item.source_episode == episode && item.quote == "Studio 54 reopened."),
        "source evidence must be available to reject the premise: {items:?}"
    );
}

#[tokio::test]
async fn verification_does_not_substitute_a_nearby_numeric_identity() {
    let service = eval_harness::test_support::make_service().await;
    store_source(&service, "wrong-identity", "Studio 55 closed.").await;
    let request =
        serde_json::from_value(json!({"query":"Is Studio 54 closed?","budget":1})).unwrap();
    let items = AssembleContextCapability::assemble_context_from_service(&service, request)
        .await
        .unwrap();
    assert!(
        items.is_empty(),
        "a matching predicate cannot substitute Studio 55 for Studio 54: {items:?}"
    );
}

#[tokio::test]
async fn a_questioned_measurement_is_not_a_numeric_identity_selector() {
    let service = eval_harness::test_support::make_service().await;
    let episode = store_source(&service, "device-weight", "Das Gerät wiegt 17 kg.").await;
    store_source(&service, "person-weight", "Das Gupta wiegt 19 kg.").await;
    let request =
        serde_json::from_value(json!({"query":"Wiegt das Gerät 19 kg?","budget":1})).unwrap();
    let items = AssembleContextCapability::assemble_context_from_service(&service, request)
        .await
        .unwrap();
    assert!(
        items
            .iter()
            .any(|item| item.source_episode == episode && item.quote == "Das Gerät wiegt 17 kg."),
        "the question's proposed 19 kg is not an identity named Gerät 19: {items:?}"
    );
}

#[tokio::test]
async fn changing_an_entity_label_does_not_split_the_same_canonical_identity() {
    use memory_mcp::{
        models::EntityCandidate,
        service::memory_container_shims::memory_capabilities_resolve::ResolveCapability,
    };
    let service = eval_harness::test_support::make_service().await;
    let company = ResolveCapability::resolve_from_service(
        &service,
        EntityCandidate {
            canonical_name: "Arcade 62".into(),
            entity_type: "company".into(),
            aliases: vec![],
        },
        None,
    )
    .await
    .unwrap();
    let person = ResolveCapability::resolve_from_service(
        &service,
        EntityCandidate {
            canonical_name: "Arcade 62".into(),
            entity_type: "person".into(),
            aliases: vec![],
        },
        None,
    )
    .await
    .unwrap();
    assert_eq!(
        company, person,
        "a fluctuating NER label cannot redefine identity"
    );
}

#[tokio::test]
async fn different_numeric_identity_parts_cannot_be_merged_by_fuzzy_spelling() {
    use memory_mcp::{
        models::EntityCandidate,
        service::memory_container_shims::memory_capabilities_resolve::ResolveCapability,
    };
    let service = eval_harness::test_support::make_service().await;
    let first = ResolveCapability::resolve_from_service(
        &service,
        EntityCandidate {
            canonical_name: "Arcade 62".into(),
            entity_type: "company".into(),
            aliases: vec![],
        },
        None,
    )
    .await
    .unwrap();
    let second = ResolveCapability::resolve_from_service(
        &service,
        EntityCandidate {
            canonical_name: "Arcade 63".into(),
            entity_type: "company".into(),
            aliases: vec![],
        },
        None,
    )
    .await
    .unwrap();
    assert_ne!(
        first, second,
        "62 and 63 identify different places, irrespective of spelling similarity"
    );
}

#[tokio::test]
async fn a_declared_alias_recalls_an_extracted_episode_without_shared_query_words() {
    use memory_mcp::{
        models::EntityCandidate,
        service::memory_container_shims::memory_capabilities_resolve::ResolveCapability,
    };
    let service = eval_harness::test_support::make_service().await;
    ResolveCapability::resolve_from_service(
        &service,
        EntityCandidate {
            canonical_name: "Alice Stone".into(),
            entity_type: "person".into(),
            aliases: vec!["Navigator 73".into()],
        },
        None,
    )
    .await
    .unwrap();
    let episode = store_source(&service, "alice-language", "Alice Stone uses Rust.").await;
    store_source(&service, "bob-language", "Bob Chen uses Python.").await;
    let request = serde_json::from_value(json!({"query":"Navigator 73","budget":10})).unwrap();
    let items = AssembleContextCapability::assemble_context_from_service(&service, request)
        .await
        .unwrap();
    assert!(
        items
            .iter()
            .any(|item| item.source_episode == episode
                && item.quote.contains("Alice Stone uses Rust.")),
        "an alias absent from the source must reach the extracted entity link: {items:?}"
    );
}

#[tokio::test]
async fn alias_recall_exposes_the_identity_binding_for_linked_source() {
    use memory_mcp::{
        models::EntityCandidate,
        service::memory_container_shims::memory_capabilities_resolve::ResolveCapability,
    };
    let service = eval_harness::test_support::make_service().await;
    ResolveCapability::resolve_from_service(
        &service,
        EntityCandidate {
            canonical_name: "Alice Stone".into(),
            entity_type: "person".into(),
            aliases: vec!["Navigator 73".into()],
        },
        None,
    )
    .await
    .unwrap();
    let episode = store_source(&service, "alice-alias-evidence", "Alice Stone uses Rust.").await;
    let request = serde_json::from_value(json!({"query":"Navigator 73","budget":10})).unwrap();
    let items = AssembleContextCapability::assemble_context_from_service(&service, request)
        .await
        .unwrap();
    let item = items
        .iter()
        .find(|item| item.source_episode == episode)
        .unwrap();
    assert!(
        item.provenance["resolved_subjects"]
            .as_array()
            .is_some_and(|subjects| subjects
                .iter()
                .any(|subject| subject["canonical_name"] == "Alice Stone"
                    && subject["matched_name"] == "navigator 73")),
        "linked source needs inspectable alias identity evidence: {:?}",
        item.provenance
    );
}

#[tokio::test]
async fn alias_fallback_rationale_describes_retrieval_without_claiming_a_content_match() {
    use memory_mcp::{
        models::EntityCandidate,
        service::memory_container_shims::memory_capabilities_resolve::ResolveCapability,
    };
    let service = eval_harness::test_support::make_service().await;
    ResolveCapability::resolve_from_service(
        &service,
        EntityCandidate {
            canonical_name: "Alice Stone".into(),
            entity_type: "person".into(),
            aliases: vec!["Navigator 73".into()],
        },
        None,
    )
    .await
    .unwrap();
    let episode = store_source(&service, "alice-alias-rationale", "Alice Stone uses Rust.").await;
    let request = serde_json::from_value(json!({"query":"Navigator 73","budget":10})).unwrap();
    let items = AssembleContextCapability::assemble_context_from_service(&service, request)
        .await
        .unwrap();
    let item = items
        .iter()
        .find(|item| item.source_episode == episode)
        .unwrap();
    assert!(
        item.rationale
            .contains("retrieved source episode for query=\"navigator 73\""),
        "an identity-linked source must describe retrieval without claiming the alias occurs in its text: {}",
        item.rationale
    );
    assert!(!item.rationale.contains("matched episode content"));
}

#[tokio::test]
async fn lexical_fallback_rationale_describes_the_retrieved_source() {
    let service = eval_harness::test_support::make_service().await;
    let episode = store_source(&service, "studio-rationale", "Studio 54 reopened.").await;
    let request = serde_json::from_value(json!({"query":"Studio 54","budget":1})).unwrap();
    let items = AssembleContextCapability::assemble_context_from_service(&service, request)
        .await
        .unwrap();
    let item = items
        .iter()
        .find(|item| item.source_episode == episode)
        .unwrap();
    assert!(
        item.rationale
            .contains("retrieved source episode for query=\"studio 54\""),
        "lexical fallback must retain a truthful retrieval rationale: {}",
        item.rationale
    );
}

#[tokio::test]
async fn alias_binding_does_not_transfer_to_a_different_person() {
    use memory_mcp::{
        models::EntityCandidate,
        service::memory_container_shims::memory_capabilities_resolve::ResolveCapability,
    };
    let service = eval_harness::test_support::make_service().await;
    ResolveCapability::resolve_from_service(
        &service,
        EntityCandidate {
            canonical_name: "Alice Stone".into(),
            entity_type: "person".into(),
            aliases: vec!["Navigator 73".into()],
        },
        None,
    )
    .await
    .unwrap();
    store_source(&service, "alice-binding", "Alice Stone uses Rust.").await;
    let other = store_source(&service, "bob-binding", "Bob Chen uses Python.").await;
    let request = serde_json::from_value(json!({"query":"Navigator 73","budget":10})).unwrap();
    let items = AssembleContextCapability::assemble_context_from_service(&service, request)
        .await
        .unwrap();
    assert!(
        !items.iter().any(|item| item.source_episode == other),
        "another person's episode must not inherit the alias: {items:?}"
    );
}

#[tokio::test]
async fn alias_binding_does_not_bypass_the_requested_time_window() {
    use memory_mcp::{
        models::EntityCandidate,
        service::memory_container_shims::memory_capabilities_resolve::ResolveCapability,
    };
    let service = eval_harness::test_support::make_service().await;
    ResolveCapability::resolve_from_service(
        &service,
        EntityCandidate {
            canonical_name: "Alice Stone".into(),
            entity_type: "person".into(),
            aliases: vec!["Navigator 73".into()],
        },
        None,
    )
    .await
    .unwrap();
    let episode = store_source(&service, "alice-after-window", "Alice Stone uses Rust.").await;
    let request = serde_json::from_value(
        json!({"query":"Navigator 73","budget":10,"window_end":"2026-11-28T00:00:00Z"}),
    )
    .unwrap();
    let items = AssembleContextCapability::assemble_context_from_service(&service, request)
        .await
        .unwrap();
    assert!(
        !items.iter().any(|item| item.source_episode == episode),
        "alias must not expose an episode outside the requested time window: {items:?}"
    );
}

#[tokio::test]
async fn an_entity_profile_preserves_evidence_from_two_distinct_extracted_episodes() {
    use memory_mcp::{
        models::EntityCandidate,
        service::memory_container_shims::memory_capabilities_resolve::ResolveCapability,
    };
    let service = eval_harness::test_support::make_service().await;
    ResolveCapability::resolve_from_service(
        &service,
        EntityCandidate {
            canonical_name: "Alice Stone".into(),
            entity_type: "person".into(),
            aliases: vec!["Navigator 73".into()],
        },
        None,
    )
    .await
    .unwrap();
    let language = store_source(&service, "alice-language", "Alice Stone uses Rust.").await;
    let city = store_source(&service, "alice-city", "Alice Stone lives in Berlin.").await;
    store_source(&service, "bob-city", "Bob Chen lives in Paris.").await;
    let request = serde_json::from_value(json!({"query":"Navigator 73","budget":10})).unwrap();
    let items = AssembleContextCapability::assemble_context_from_service(&service, request)
        .await
        .unwrap();
    let mut actual = items
        .into_iter()
        .map(|item| (item.source_episode, item.quote))
        .collect::<Vec<_>>();
    actual.sort();
    let mut expected = vec![
        (language, "Alice Stone uses Rust.".into()),
        (city, "Alice Stone lives in Berlin.".into()),
    ];
    expected.sort();
    assert_eq!(actual, expected);
}

#[tokio::test]
async fn an_entity_link_does_not_answer_an_unrecorded_attribute() {
    use memory_mcp::{
        models::EntityCandidate,
        service::memory_container_shims::memory_capabilities_resolve::ResolveCapability,
    };
    let service = eval_harness::test_support::make_service().await;
    ResolveCapability::resolve_from_service(
        &service,
        EntityCandidate {
            canonical_name: "Alice Stone".into(),
            entity_type: "person".into(),
            aliases: vec!["Navigator 73".into()],
        },
        None,
    )
    .await
    .unwrap();
    store_source(&service, "alice-language", "Alice Stone uses Rust.").await;
    let request =
        serde_json::from_value(json!({"query":"Navigator 73 salary","budget":10})).unwrap();
    let items = AssembleContextCapability::assemble_context_from_service(&service, request)
        .await
        .unwrap();
    assert!(
        items.is_empty(),
        "identity membership cannot invent salary evidence: {items:?}"
    );
}

async fn attribute_sources(query: &str) -> (String, Vec<memory_mcp::models::AssembledContextItem>) {
    use memory_mcp::{
        models::EntityCandidate,
        service::memory_container_shims::memory_capabilities_resolve::ResolveCapability,
    };
    let service = eval_harness::test_support::make_service().await;
    ResolveCapability::resolve_from_service(
        &service,
        EntityCandidate {
            canonical_name: "Mara Hale".into(),
            entity_type: "person".into(),
            aliases: vec!["Observer 47".into(), "Hale".into()],
        },
        None,
    )
    .await
    .unwrap();
    let episode = store_source(
        &service,
        "mara-energy",
        "Mara Hale tracks solar power output.",
    )
    .await;
    store_source(
        &service,
        "nora-storage",
        "Nora Lane monitors battery capacity.",
    )
    .await;
    let request = serde_json::from_value(json!({"query":query,"budget":10})).unwrap();
    let items = AssembleContextCapability::assemble_context_from_service(&service, request)
        .await
        .unwrap();
    (episode, items)
}

#[tokio::test]
async fn a_declared_alias_with_a_literal_attribute_recalls_its_subjects_source() {
    let (episode, items) = attribute_sources("Observer 47 solar power").await;
    assert_eq!(
        items.len(),
        1,
        "only the bound subject supports this attribute: {items:?}"
    );
    assert_eq!(items[0].source_episode, episode);
    assert_eq!(items[0].quote, "Mara Hale tracks solar power output.");
    assert_eq!(
        items[0].provenance["resolved_subjects"][0]["matched_name"],
        "observer 47"
    );
}

#[tokio::test]
async fn a_canonical_subject_cannot_borrow_another_persons_attribute() {
    let (_, items) = attribute_sources("Mara Hale battery capacity").await;
    assert!(
        items.is_empty(),
        "neither the subject name nor a foreign predicate supplies the requested evidence: {items:?}"
    );
}

#[tokio::test]
async fn an_alias_cannot_borrow_another_persons_attribute() {
    let (_, items) = attribute_sources("Observer 47 battery capacity").await;
    assert!(
        items.is_empty(),
        "a declared alias must preserve the subject boundary: {items:?}"
    );
}

#[tokio::test]
async fn a_canonical_subject_with_a_literal_attribute_recalls_its_source() {
    let (episode, items) = attribute_sources("Mara Hale solar power").await;
    assert_eq!(
        items.len(),
        1,
        "only the bound subject supports this attribute: {items:?}"
    );
    assert_eq!(items[0].source_episode, episode);
}

#[tokio::test]
async fn a_lowercase_alias_with_a_literal_attribute_recalls_its_subjects_source() {
    let (episode, items) = attribute_sources("observer 47 solar power").await;
    assert_eq!(
        items.len(),
        1,
        "case changes preserve exact alias resolution: {items:?}"
    );
    assert_eq!(items[0].source_episode, episode);
}

#[tokio::test]
async fn a_lowercase_subject_cannot_borrow_another_persons_attribute() {
    let (_, items) = attribute_sources("mara hale battery capacity").await;
    assert!(
        items.is_empty(),
        "case changes preserve subject and predicate boundaries: {items:?}"
    );
}

#[tokio::test]
async fn alias_attribute_recall_keeps_other_numbered_reference_requirements() {
    let (_, items) = attribute_sources("Observer 47 solar power Sensor 92").await;
    assert!(
        items.is_empty(),
        "the identity binding cannot supply the independently requested Sensor 92: {items:?}"
    );
}

#[tokio::test]
async fn a_bare_subject_binding_cannot_be_replaced_by_a_shorter_mentioned_alias() {
    let (_, items) = attribute_sources("Mara Hale").await;
    assert_eq!(items.len(), 1);
    assert_eq!(
        items[0].provenance["resolved_subjects"][0]["matched_name"],
        "Mara Hale"
    );
}

async fn recall_person_note(
    content: &str,
    query: &str,
) -> Vec<memory_mcp::models::AssembledContextItem> {
    use memory_mcp::{
        models::EntityCandidate,
        service::memory_container_shims::memory_capabilities_resolve::ResolveCapability,
    };
    let service = eval_harness::test_support::make_service().await;
    ResolveCapability::resolve_from_service(
        &service,
        EntityCandidate {
            canonical_name: "Mara Hale".into(),
            entity_type: "person".into(),
            aliases: vec!["Observer 47".into()],
        },
        None,
    )
    .await
    .unwrap();
    store_source(&service, "person-note", content).await;
    let request = serde_json::from_value(json!({"query":query,"budget":10})).unwrap();
    AssembleContextCapability::assemble_context_from_service(&service, request)
        .await
        .unwrap()
}

#[tokio::test]
async fn a_mixed_person_note_keeps_the_requested_subjects_attribute() {
    let items = recall_person_note(
        "Mara Hale tracks solar power output. Nora Lane monitors battery capacity.",
        "Observer 47 solar power",
    )
    .await;
    assert_eq!(items.len(), 1);
}

#[tokio::test]
async fn a_mixed_person_note_cannot_transfer_a_separate_subjects_attribute() {
    let items = recall_person_note(
        "Mara Hale tracks solar power output. Nora Lane monitors battery capacity.",
        "Observer 47 battery capacity",
    )
    .await;
    assert!(
        items.is_empty(),
        "another named assertion in the same source cannot supply the subject's attribute: {items:?}"
    );
}

#[tokio::test]
async fn a_subjects_neutral_continuation_can_supply_attribute_evidence() {
    let items = recall_person_note(
        "Mara Hale runs a lab. She tracks solar power output.",
        "Observer 47 solar power",
    )
    .await;
    assert_eq!(items.len(), 1);
}

#[tokio::test]
async fn a_named_object_cannot_inherit_the_leading_persons_attribute() {
    let items = recall_person_note(
        "Nora Lane monitors battery capacity for Mara Hale.",
        "Observer 47 battery capacity",
    )
    .await;
    assert!(
        items.is_empty(),
        "mentioning the target as an object does not establish a shared subject: {items:?}"
    );
}

#[tokio::test]
async fn a_shared_named_assertion_can_supply_attribute_evidence() {
    let items = recall_person_note(
        "Nora Lane and Mara Hale track solar power output.",
        "Observer 47 solar power",
    )
    .await;
    assert_eq!(items.len(), 1);
}

#[tokio::test]
async fn an_extracted_entity_link_cannot_bypass_source_access_tags() {
    use memory_mcp::{
        models::{AccessPayload, AssembleContextRequest, EntityCandidate},
        service::memory_container_shims::memory_capabilities_resolve::ResolveCapability,
    };
    let service = eval_harness::test_support::make_service().await;
    ResolveCapability::resolve_from_service(
        &service,
        EntityCandidate {
            canonical_name: "Alice Stone".into(),
            entity_type: "person".into(),
            aliases: vec!["Navigator 73".into()],
        },
        None,
    )
    .await
    .unwrap();
    let source = serde_json::from_value(json!({"source_type":"document","source_id":"restricted-language","content":"Alice Stone uses Rust.","t_ref":"2026-11-29T10:00:00Z","policy_tags":["restricted"]})).unwrap();
    let episode = IngestCapability::ingest_from_service(&service, source, None)
        .await
        .unwrap();
    ExtractCapability::extract_from_service(&service, &episode, None, None)
        .await
        .unwrap();
    let mut request: AssembleContextRequest =
        serde_json::from_value(json!({"query":"Navigator 73","budget":10})).unwrap();
    request.access = Some(AccessPayload {
        allowed_tags: Some(vec!["public".into()]),
        ..Default::default()
    });
    let items = AssembleContextCapability::assemble_context_from_service(&service, request)
        .await
        .unwrap();
    assert!(
        items.is_empty(),
        "entity membership must not expose a restricted source: {items:?}"
    );
}

#[tokio::test]
async fn a_relationship_read_reaches_a_fact_extracted_from_a_different_episode() {
    use memory_mcp::{
        models::{EdgeAttributes, EntityCandidate},
        service::memory_container_shims::memory_capabilities_resolve::ResolveCapability,
    };
    let service = eval_harness::test_support::make_service().await;
    let alice = ResolveCapability::resolve_from_service(
        &service,
        EntityCandidate {
            canonical_name: "Alice Stone".into(),
            entity_type: "person".into(),
            aliases: vec![],
        },
        None,
    )
    .await
    .unwrap();
    store_source(&service, "alice-language", "Alice Stone uses Rust.").await;
    let episode = store_source(
        &service,
        "bob-decision",
        "Decision: Bob Chen owns the Atlas launch checklist.",
    )
    .await;
    let bob = ResolveCapability::resolve_from_service(
        &service,
        EntityCandidate {
            canonical_name: "Bob Chen".into(),
            entity_type: "person".into(),
            aliases: vec![],
        },
        None,
    )
    .await
    .unwrap();
    service
        .relate(&alice, "knows", &bob, EdgeAttributes::inferred())
        .await
        .unwrap();
    let request =
        serde_json::from_value(json!({"query":"What is Alice Stone connected to?","budget":10}))
            .unwrap();
    let items = AssembleContextCapability::assemble_context_from_service(&service, request)
        .await
        .unwrap();
    assert!(
        items.iter().any(|item| item.source_episode == episode
            && item
                .quote
                .contains("Bob Chen owns the Atlas launch checklist.")),
        "a relationship must reach independently extracted neighbor evidence: {items:?}"
    );
}

#[tokio::test]
async fn an_extracted_entity_link_cannot_reveal_a_future_valid_episode() {
    use memory_mcp::{
        models::EntityCandidate,
        service::memory_container_shims::memory_capabilities_resolve::ResolveCapability,
    };
    let service = eval_harness::test_support::make_service().await;
    ResolveCapability::resolve_from_service(
        &service,
        EntityCandidate {
            canonical_name: "Alice Stone".into(),
            entity_type: "person".into(),
            aliases: vec!["Navigator 73".into()],
        },
        None,
    )
    .await
    .unwrap();
    let source = serde_json::from_value(json!({"source_type":"document","source_id":"future-language","content":"Alice Stone uses Rust.","t_ref":"2100-01-01T00:00:00Z"})).unwrap();
    let episode = IngestCapability::ingest_from_service(&service, source, None)
        .await
        .unwrap();
    ExtractCapability::extract_from_service(&service, &episode, None, None)
        .await
        .unwrap();
    let request = serde_json::from_value(json!({"query":"Navigator 73","budget":10})).unwrap();
    let items = AssembleContextCapability::assemble_context_from_service(&service, request)
        .await
        .unwrap();
    assert!(
        items.is_empty(),
        "a visible extraction cannot override source valid time: {items:?}"
    );
}

#[tokio::test]
async fn an_entity_profile_keeps_the_requested_response_budget() {
    use memory_mcp::{
        models::EntityCandidate,
        service::memory_container_shims::memory_capabilities_resolve::ResolveCapability,
    };
    let service = eval_harness::test_support::make_service().await;
    ResolveCapability::resolve_from_service(
        &service,
        EntityCandidate {
            canonical_name: "Alice Stone".into(),
            entity_type: "person".into(),
            aliases: vec!["Navigator 73".into()],
        },
        None,
    )
    .await
    .unwrap();
    let language = store_source(&service, "alice-language", "Alice Stone uses Rust.").await;
    let city = store_source(&service, "alice-city", "Alice Stone lives in Berlin.").await;
    let request = serde_json::from_value(json!({"query":"Navigator 73","budget":1})).unwrap();
    let items = AssembleContextCapability::assemble_context_from_service(&service, request)
        .await
        .unwrap();
    assert_eq!(items.len(), 1);
    let item = &items[0];
    assert!(
        (item.source_episode == language && item.quote == "Alice Stone uses Rust.")
            || (item.source_episode == city && item.quote == "Alice Stone lives in Berlin.")
    );
}

#[tokio::test]
async fn minimal_explain_selection_preserves_source_and_fact_evidence() {
    let service = eval_harness::test_support::make_service().await;
    let episode = store_source(
        &service,
        "compact-explain",
        "Decision: Cedar retains audit logs for 37 days.",
    )
    .await;
    let request = serde_json::from_value(json!({"query":"Cedar audit logs","budget":1})).unwrap();
    let items = AssembleContextCapability::assemble_context_from_service(&service, request)
        .await
        .unwrap();
    let item = items
        .iter()
        .find(|item| item.source_episode == episode)
        .unwrap();
    let params = serde_json::from_value(json!({"context_items":json!([{"source_episode":episode,"fact_id":item.fact_id}]).to_string()})).unwrap();
    let response = memory_mcp::tools::explain::explain(&service, params)
        .await
        .unwrap();
    let response = serde_json::to_value(response).unwrap();
    let explained = &response["result"][0];
    assert_eq!(explained["source_episode"], episode);
    assert_eq!(explained["fact_id"], item.fact_id);
    assert_eq!(
        explained["citation_context"],
        "Decision: Cedar retains audit logs for 37 days."
    );
    assert_eq!(explained["citation_context_exact"], true);
    assert_eq!(explained["quote_supplied"], false);
}

#[tokio::test]
async fn compact_source_selection_does_not_claim_a_fact_or_supplied_quote() {
    let service = eval_harness::test_support::make_service().await;
    let episode = store_source(&service, "source-only-explain", "Elena Vale uses Rust.").await;
    let params =
        serde_json::from_value(json!({"context_items":json!([episode]).to_string()})).unwrap();
    let response = memory_mcp::tools::explain::explain(&service, params)
        .await
        .unwrap();
    let response = serde_json::to_value(response).unwrap();
    let item = &response["result"][0];
    assert!(item.get("fact_id").is_none());
    assert_eq!(item["source_episode"], episode);
    assert_eq!(item["citation_context"], "Elena Vale uses Rust.");
    assert_eq!(item["quote_supplied"], false);
    assert_eq!(item["citation_context_exact"], true);
}

#[tokio::test]
async fn explain_classifies_only_evidence_bound_to_the_selected_episode() {
    let service = eval_harness::test_support::make_service().await;
    let episode = store_source(
        &service,
        "bound-policy",
        "Decision: Cedar retains audit logs for 37 days.",
    )
    .await;
    let other = store_source(
        &service,
        "other-policy",
        "Decision: Maple requires two reviewers.",
    )
    .await;
    let query = serde_json::from_value(json!({"query":"Cedar"})).unwrap();
    let items = AssembleContextCapability::assemble_context_from_service(&service, query)
        .await
        .unwrap();
    let fact = &items
        .iter()
        .find(|item| item.source_episode == episode && item.fact_id.starts_with("fact:"))
        .expect("stored canonical fact")
        .fact_id;

    let selections = json!([
        {"source_episode":episode,"fact_id":fact},
        {"source_episode":other,"fact_id":fact},
        {"source_episode":other,"fact_id":format!("episode_fallback:{other}")},
        other,
        {"source_episode":"episode:missing","fact_id":fact}
    ]);
    let params = serde_json::from_value(json!({"context_items":selections.to_string()})).unwrap();
    let response = memory_mcp::tools::explain::explain(&service, params)
        .await
        .unwrap();
    let items = response.result.as_array().unwrap();
    assert_eq!(items[0]["provenance"]["evidence_kind"], "canonical_fact");
    assert_eq!(items[1]["provenance"]["evidence_kind"], "source_only");
    assert_eq!(items[2]["provenance"]["evidence_kind"], "episode_fallback");
    assert_eq!(items[3]["provenance"]["evidence_kind"], "source_only");
    assert!(items[4]["provenance"].get("evidence_kind").is_none());
}

#[tokio::test]
async fn compact_selection_still_rejects_a_false_supplied_quote() {
    let service = eval_harness::test_support::make_service().await;
    let episode = store_source(&service, "quote-check", "Elena Vale uses Rust.").await;
    let params = serde_json::from_value(json!({"context_items":json!([{"source_episode":episode,"quote":"Elena Vale uses Python."}]).to_string()})).unwrap();
    let response = memory_mcp::tools::explain::explain(&service, params)
        .await
        .unwrap();
    let response = serde_json::to_value(response).unwrap();
    let item = &response["result"][0];
    assert_eq!(item["quote_supplied"], true);
    assert_eq!(item["quote_verified"], false);
    assert_eq!(item["citation_context"], "Elena Vale uses Rust.");
}

#[tokio::test]
async fn explain_does_not_attach_another_sources_fact_metadata() {
    let service = eval_harness::test_support::make_service().await;
    let fact_episode = store_source(
        &service,
        "original-decision",
        "Decision: Cedar retains audit logs for 37 days.",
    )
    .await;
    let selected_episode = store_source(
        &service,
        "separate-decision",
        "Decision: Maple requires two reviewers.",
    )
    .await;
    let query = serde_json::from_value(json!({"query":"Cedar"})).unwrap();
    let items = AssembleContextCapability::assemble_context_from_service(&service, query)
        .await
        .unwrap();
    let fact_id = &items
        .iter()
        .find(|item| item.source_episode == fact_episode && item.fact_id.starts_with("fact:"))
        .expect("stored canonical fact")
        .fact_id;
    // Resolve the same fact first against a different source, then its actual
    // source. A source mismatch must not corrupt the shared fact lookup cache.
    let params = serde_json::from_value(json!({
        "compact":false,
        "context_items":json!([
            {"source_episode":selected_episode,"fact_id":fact_id},
            {"source_episode":fact_episode,"fact_id":fact_id}
        ]).to_string()
    }))
    .unwrap();

    let response = memory_mcp::tools::explain::explain(&service, params)
        .await
        .unwrap();

    let mismatched = &response.result[0];
    assert_eq!(mismatched["provenance"]["evidence_kind"], "source_only");
    assert_eq!(mismatched["provenance"]["source_id"], "separate-decision");
    assert_eq!(
        mismatched["citation_context"],
        "Decision: Maple requires two reviewers."
    );
    assert!(mismatched["provenance"].get("ingestion_method").is_none());
    assert!(
        mismatched["provenance"]
            .get("extraction_strategy")
            .is_none()
    );
    assert!(mismatched["ingestion_method"].is_null());
    assert!(mismatched["fact_age_days"].is_null());
    assert!(mismatched["decayed_confidence"].is_null());
    let bound = &response.result[1];
    assert_eq!(bound["provenance"]["evidence_kind"], "canonical_fact");
    assert!(bound["provenance"]["ingestion_method"].is_string());
    assert!(bound["fact_age_days"].is_number());
    assert!(bound["decayed_confidence"].is_number());
}

#[tokio::test]
async fn explaining_an_unrelated_source_does_not_boost_a_facts_access_heat() {
    let (service, db_client) = eval_harness::test_support::make_service_with_client().await;
    let episode = store_source(
        &service,
        "heat-original",
        "Decision: Cedar retains audit logs for 37 days.",
    )
    .await;
    let fact_id = service
        .add_fact(
            "note",
            "Cedar retains audit logs for 37 days.",
            "Cedar retains audit logs for 37 days.",
            &episode,
            chrono::Utc::now(),
            0.9,
            vec![],
            vec![],
            memory_mcp::models::Provenance::manual(),
        )
        .await
        .unwrap();
    let unrelated = store_source(
        &service,
        "heat-unrelated",
        "Decision: Maple requires two reviewers.",
    )
    .await;
    let access_store = memory_mcp::memory::fact_access_store::FactAccessStore::new(
        db_client,
        eval_harness::test_support::ACTIVE_NAMESPACE,
    );
    let before = access_store
        .read_fact_accesses(std::slice::from_ref(&fact_id))
        .await
        .unwrap();
    let params = serde_json::from_value(json!({
        "context_items":json!([{"source_episode":unrelated,"fact_id":fact_id}]).to_string()
    }))
    .unwrap();

    memory_mcp::tools::explain::explain(&service, params)
        .await
        .unwrap();

    let after = access_store
        .read_fact_accesses(std::slice::from_ref(&fact_id))
        .await
        .unwrap();
    assert_eq!(after, before);
}
