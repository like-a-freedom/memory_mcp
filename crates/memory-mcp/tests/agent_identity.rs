use memory_mcp::memory::api::{
    IdentityAssertion, PolicyTagVisibility, RememberAuthority, RememberBatch, RememberItem,
    SubjectMatch, remember_batch, search_observations,
};
use memory_mcp::memory::episode_store::AgentItemOutcome::{Rejected, Stored};
use memory_mcp::service::MemoryService;
use memory_mcp::storage::{DbClient, EpisodeStoreClient, SurrealDbClient};
use serde_json::json;
use std::sync::Arc;

struct Local;

#[async_trait::async_trait]
impl RememberAuthority for Local {
    fn owner(&self) -> &str {
        "local"
    }
    fn reference_tags(&self) -> Option<&[String]> {
        Some(&[])
    }
    async fn authorize(&self) -> Result<(), memory_mcp::MemoryError> {
        Ok(())
    }
}

async fn setup() -> (Arc<SurrealDbClient>, MemoryService) {
    let db = Arc::new(
        SurrealDbClient::connect_in_memory("agent_identity", "tenant", "warn")
            .await
            .expect("open"),
    );
    db.apply_migrations("tenant").await.expect("migrate");
    let service =
        MemoryService::new(db.clone(), "tenant".into(), "warn".into(), 50, 100).expect("service");
    (db, service)
}

fn assertion(name: &str, aliases: &[&str]) -> RememberItem {
    RememberItem {
        identity: Some(IdentityAssertion {
            name: name.into(),
            aliases: aliases.iter().map(|s| s.to_string()).collect(),
        }),
        .."The observer roster was confirmed.".into()
    }
}

#[tokio::test]
async fn alias_finds_the_named_subject_without_extracted_facts() {
    let (db, binding, solar) = roster().await;
    let hits = search_observations(
        &EpisodeStoreClient::new(db.clone(), "tenant"),
        &PolicyTagVisibility::new(vec![]),
        "Observer 47 solar power",
        10,
    )
    .await
    .expect("search");
    assert_eq!(
        hits.items
            .iter()
            .map(|hit| &hit.source_id)
            .collect::<Vec<_>>(),
        vec![&solar]
    );
    let SubjectMatch::Resolved { bindings, .. } = hits.subject else {
        panic!("missing binding")
    };
    assert_eq!(bindings.len(), 1);
    assert_eq!(bindings[0].source_id, binding);
    assert_eq!(bindings[0].aliases, ["Observer 47"]);
    assert_eq!(
        db.query("SELECT VALUE id FROM fact", None, "tenant")
            .await
            .expect("facts"),
        json!([])
    );
}

#[tokio::test]
async fn question_resolves_a_numeric_alias_before_matching_observations() {
    let (db, _, solar) = roster().await;
    let hits = search_observations(
        &EpisodeStoreClient::new(db, "tenant"),
        &PolicyTagVisibility::new(vec![]),
        "What did Observer 47 track?",
        10,
    )
    .await
    .expect("search");
    std::assert_matches!(hits.subject, SubjectMatch::Resolved { .. });
    assert_eq!(hits.items.len(), 1);
    assert_eq!(hits.items[0].source_id, solar);
}

#[tokio::test]
async fn declared_name_takes_precedence_over_a_question_frame() {
    check_literal_question_name(
        "Who Knows",
        "Knows",
        "Who Knows opened a gallery.",
        "Knows opened a workshop.",
        "Who Knows opened?",
    )
    .await;
}

#[tokio::test]
async fn russian_case_question_keeps_a_declared_name_starting_with_a_pronoun() {
    check_literal_question_name(
        "Кому помочь",
        "Помочь",
        "Кому помочь переехали на Лесную.",
        "Помочь переехали на Полевую.",
        "Кому помочь переехали?",
    )
    .await;
}

async fn check_literal_question_name(
    name: &str,
    shorter: &str,
    answer: &str,
    other: &str,
    query: &str,
) {
    let (db, service) = setup().await;
    let receipts = remember_batch(
        &service,
        &Local,
        &RememberBatch {
            items: vec![
                assertion(name, &["The Gallery"]),
                assertion(shorter, &["The Workshop"]),
                answer.into(),
                other.into(),
            ],
            idempotency_key: None,
        },
    )
    .await
    .expect("remember");
    std::assert_matches!(
        receipts.as_slice(),
        [Stored(_), Stored(_), Stored(_), Stored(_)]
    );
    let result = search_observations(
        &EpisodeStoreClient::new(db, "tenant"),
        &PolicyTagVisibility::new(vec![]),
        query,
        10,
    )
    .await
    .expect("search");
    assert_eq!(result.items.len(), 1);
    assert_eq!(result.items[0].content, answer);
}

#[tokio::test]
async fn normalized_duplicate_alias_rejects_only_its_position() {
    let (db, service) = setup().await;
    let results = remember_batch(
        &service,
        &Local,
        &RememberBatch {
            items: vec![
                assertion("Mara Hale", &["Observer 47", " observer   47 "]),
                "independent".into(),
            ],
            idempotency_key: None,
        },
    )
    .await
    .expect("remember");
    std::assert_matches!(
        results.as_slice(), [Rejected(reason),Stored(_)] if reason.field.as_deref() == Some("identity")
    );
    assert_eq!(
        db.query("SELECT VALUE content FROM episode", None, "tenant")
            .await
            .expect("sources"),
        json!(["independent"])
    );
}

#[tokio::test]
async fn identity_lookup_uses_the_array_element_index_and_preserves_spelling() {
    let (db, service) = setup().await;
    remember_batch(
        &service,
        &Local,
        &RememberBatch {
            items: vec![assertion("Mara Hale", &["Observer  47"])],
            idempotency_key: None,
        },
    )
    .await
    .expect("admit");
    let sql =
        "SELECT identity_name, identity_aliases FROM episode WHERE identity_keys CONTAINSANY $keys";
    let args = Some(json!({"keys":["observer 47", "other"]}));
    let plan = db
        .query(&format!("{sql} EXPLAIN"), args.clone(), "tenant")
        .await
        .expect("explain");
    assert!(
        plan.to_string().contains("episode_identity_lookup"),
        "{plan}"
    );
    assert_eq!(
        db.query(sql, args, "tenant").await.expect("lookup"),
        json!([{"identity_name":"Mara Hale","identity_aliases":["Observer  47"]}])
    );
}

async fn roster() -> (Arc<SurrealDbClient>, String, String) {
    let (db, service) = setup().await;
    let results = remember_batch(
        &service,
        &Local,
        &RememberBatch {
            items: vec![
                assertion("Mara Hale", &["Observer 47"]),
                "Mara Hale tracked solar power output.".into(),
                "Nora Lane monitored battery capacity.".into(),
            ],
            idempotency_key: None,
        },
    )
    .await
    .expect("admit");
    let [Stored(binding), Stored(solar), Stored(_)] = results.as_slice() else {
        panic!("all stored")
    };
    (db, binding.clone(), solar.clone())
}

#[tokio::test]
async fn identity_lowercase_keeps_alias_support() {
    let (db, binding, solar) = roster().await;
    let hits = search_observations(
        &EpisodeStoreClient::new(db, "tenant"),
        &PolicyTagVisibility::new(vec![]),
        "observer 47 solar power",
        10,
    )
    .await
    .expect("recall");
    assert_eq!(hits.items.len(), 1);
    assert_eq!(hits.items[0].source_id, solar);
    let SubjectMatch::Resolved { bindings, .. } = hits.subject else {
        panic!("missing binding")
    };
    assert_eq!(bindings[0].source_id, binding);
}

#[tokio::test]
async fn identity_lowercase_never_transfers_noras_attribute() {
    let (db, _, _) = roster().await;
    let hits = search_observations(
        &EpisodeStoreClient::new(db, "tenant"),
        &PolicyTagVisibility::new(vec![]),
        "mara hale battery capacity",
        10,
    )
    .await
    .expect("recall");
    assert!(hits.items.is_empty(), "{hits:?}");
}

#[tokio::test]
async fn identity_restricted_binding_cannot_unlock_a_public_attribute() {
    let (db, _, _) = roster().await;
    db.query(
        "UPDATE episode SET policy_tags = ['private'] WHERE identity_name IS NOT NONE",
        None,
        "tenant",
    )
    .await
    .expect("restrict");
    let hits = search_observations(
        &EpisodeStoreClient::new(db, "tenant"),
        &PolicyTagVisibility::new(vec![]),
        "Observer 47 solar power",
        10,
    )
    .await
    .expect("recall");
    assert_eq!(hits.subject, SubjectMatch::Unbound);
    assert!(hits.items.is_empty(), "{hits:?}");
}

#[tokio::test]
async fn competing_bindings_require_disambiguation_even_when_one_attribute_matches() {
    let (db, service) = setup().await;
    let results = remember_batch(
        &service,
        &Local,
        &RememberBatch {
            items: vec![
                assertion("Mara Hale", &["Observer 47"]),
                assertion("Nora Lane", &["Observer 47"]),
                "Observer 47 reported battery capacity.".into(),
            ],
            idempotency_key: None,
        },
    )
    .await
    .expect("admit competing reports");
    let [Stored(mara), Stored(nora), Stored(_)] = results.as_slice() else {
        panic!("expected competing evidence")
    };
    let response = search_observations(
        &EpisodeStoreClient::new(db, "tenant"),
        &PolicyTagVisibility::new(vec![]),
        "Observer 47 battery capacity",
        1,
    )
    .await
    .expect("recall");
    let SubjectMatch::Ambiguous(bindings) = response.subject else {
        panic!("expected ambiguity")
    };
    let ids = bindings
        .iter()
        .map(|b| &b.source_id)
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(ids, [mara, nora].into());
    assert!(
        response.items.is_empty(),
        "an ambiguous identity must not select attributes"
    );
}

struct Project(&'static str);

#[async_trait::async_trait]
impl RememberAuthority for Project {
    fn owner(&self) -> &str {
        "local"
    }
    fn project_context(&self) -> Option<&str> {
        Some(self.0)
    }
    async fn authorize(&self) -> Result<(), memory_mcp::MemoryError> {
        Ok(())
    }
}

async fn project_write(service: &MemoryService, project: &'static str, items: Vec<RememberItem>) {
    let outcomes = remember_batch(
        service,
        &Project(project),
        &RememberBatch {
            items,
            idempotency_key: None,
        },
    )
    .await
    .expect("admit project sources");
    assert!(outcomes.iter().all(|result| matches!(result, Stored(_))));
}

#[tokio::test]
async fn project_alias_does_not_transfer_another_projects_attribute() {
    let (db, service) = setup().await;
    project_write(
        &service,
        "north",
        vec![
            assertion("Mara Hale", &["Observer 47"]),
            "Mara Hale tracked solar power.".into(),
        ],
    )
    .await;
    project_write(
        &service,
        "south",
        vec!["Mara Hale tracked battery capacity.".into()],
    )
    .await;
    let store = EpisodeStoreClient::new(db, "tenant");
    let visibility = PolicyTagVisibility::new(vec![]);
    let recall = async |query: &str| {
        search_observations(&store, &visibility, query, 1)
            .await
            .expect("search")
            .items
    };
    assert_eq!(recall("Observer 47 solar power").await.len(), 1);
    assert_eq!(recall("battery capacity").await.len(), 1);
    assert!(recall("Observer 47 battery capacity").await.is_empty());
}

#[tokio::test]
async fn project_alias_with_identical_spellings_has_two_possible_referents() {
    let (db, service) = setup().await;
    project_write(
        &service,
        "north",
        vec![
            assertion("Mara Hale", &["Observer 47"]),
            "Mara Hale tracked solar power.".into(),
        ],
    )
    .await;
    project_write(
        &service,
        "south",
        vec![assertion("Mara Hale", &["Observer 47"])],
    )
    .await;
    let response = search_observations(
        &EpisodeStoreClient::new(db, "tenant"),
        &PolicyTagVisibility::new(vec![]),
        "Observer 47 solar power",
        1,
    )
    .await
    .expect("recall");
    std::assert_matches!(
        response.subject,SubjectMatch::Ambiguous(ref bindings) if bindings.len()==2
    );
    assert!(response.items.is_empty());
}

#[tokio::test]
async fn project_retry_cannot_rebind_an_interrupted_envelope() {
    let (_, service) = setup().await;
    let batch = RememberBatch {
        items: vec![assertion("Mara Hale", &["Observer 47"])],
        idempotency_key: Some("same".into()),
    };
    let first = remember_batch(&service, &Project("north"), &batch)
        .await
        .expect("admit");
    assert_eq!(
        remember_batch(&service, &Project("north"), &batch)
            .await
            .expect("replay"),
        first
    );
    std::assert_matches!(
        remember_batch(&service, &Project("south"), &batch).await,
        Err(memory_mcp::MemoryError::Conflict(_))
    );
}

#[tokio::test]
async fn alias_commit_failure_leaves_no_searchable_binding_or_receipt() {
    let (db, service) = setup().await;
    db.query("DEFINE FIELD OVERWRITE source_id ON agent_request_item TYPE option<string> ASSERT $value IS NONE",None,"tenant").await.expect("fail receipt creation");
    let batch = RememberBatch {
        items: vec![assertion("Mara Hale", &["Observer 47"])],
        idempotency_key: Some("abort".into()),
    };
    assert!(remember_batch(&service, &Local, &batch).await.is_err());
    let state=db.query("RETURN [(SELECT VALUE id FROM episode), (SELECT VALUE id FROM agent_source_identity), (SELECT VALUE id FROM knowledge_revision), (SELECT VALUE id FROM agent_request_item), (SELECT VALUE id FROM event_projection_job)]",None,"tenant").await.expect("inspect rollback");
    assert_eq!(state, json!([[], [], [], [], []]));
    db.query(
        "DEFINE FIELD OVERWRITE source_id ON agent_request_item TYPE option<string>",
        None,
        "tenant",
    )
    .await
    .expect("restore receipt field");
    let retried = remember_batch(&service, &Local, &batch)
        .await
        .expect("resume");
    std::assert_matches!(retried.as_slice(), [Stored(_)]);
}

#[tokio::test]
async fn equivalent_alias_reads_cite_the_same_two_zero_fact_sources() {
    let (db, service) = setup().await;
    let results = remember_batch(
        &service,
        &Local,
        &RememberBatch {
            items: vec![
                assertion("Elena Vale", &["Transit 82", "Scout 73"]),
                "Elena Vale uses Rust.".into(),
                "Elena Vale lives in Oslo.".into(),
                "Nora Lane lives in London.".into(),
            ],
            idempotency_key: None,
        },
    )
    .await
    .expect("admit");
    let [Stored(binding), Stored(rust), Stored(oslo), Stored(_)] = results.as_slice() else {
        panic!("all admitted")
    };
    let store = EpisodeStoreClient::new(db.clone(), "tenant");
    let policy = PolicyTagVisibility::new(vec![]);
    let read = async |query: &str| {
        let response = search_observations(&store, &policy, query, 10)
            .await
            .expect("search");
        let SubjectMatch::Resolved {
            bindings: links, ..
        } = response.subject
        else {
            panic!("missing binding")
        };
        assert_eq!(links.len(), 1);
        assert_eq!(&links[0].source_id, binding);
        response
            .items
            .into_iter()
            .map(|row| row.source_id)
            .collect::<std::collections::BTreeSet<_>>()
    };
    let expected = [rust.clone(), oslo.clone()].into();
    assert_eq!(read("Transit 82").await, expected);
    assert_eq!(read("scout 73").await, expected);
    assert_eq!(read("Elena Vale").await, expected);
    assert_eq!(
        db.query("SELECT VALUE id FROM fact", None, "tenant")
            .await
            .expect("facts"),
        json!([])
    );
}

#[tokio::test]
async fn embedded_identity_origin_drift_blocks_admission() {
    let (db, _) = setup().await;
    db.query(
        "UPDATE script_migration:⟨070_observation_name_origin_surql⟩ SET checksum = 'foreign'",
        None,
        "tenant",
    )
    .await
    .expect("damage checksum");
    let err = db
        .apply_migrations("tenant")
        .await
        .expect_err("reject drift")
        .to_string();
    assert!(
        err.contains("070_observation_name_origin.surql") && err.contains("modified"),
        "{err}"
    );
}

#[tokio::test]
async fn alias_citation_cannot_expose_an_internal_record_id() {
    let (db, binding, _) = roster().await;
    db.query("UPDATE agent_source_identity SET public_id = 'src_episode:private' WHERE public_id = $binding",Some(json!({"binding":binding})),"tenant").await.expect("corrupt mapping");
    let result = search_observations(
        &EpisodeStoreClient::new(db, "tenant"),
        &PolicyTagVisibility::new(vec![]),
        "Observer 47 solar power",
        10,
    )
    .await;
    std::assert_matches!(result, Err(memory_mcp::MemoryError::Storage(_)));
}

#[tokio::test]
async fn alias_expansion_keeps_literal_sources_and_deduplicates_shared_matches() {
    let (db, service) = setup().await;
    let results = remember_batch(
        &service,
        &Local,
        &RememberBatch {
            items: vec![
                assertion("Mara Hale", &["Observer 47"]),
                "Observer 47 tracks solar output.".into(),
                "Mara Hale tracks solar output.".into(),
                "Mara Hale (Observer 47) confirmed solar output.".into(),
            ],
            idempotency_key: None,
        },
    )
    .await
    .expect("admit");
    let [Stored(_), Stored(literal), Stored(named), Stored(shared)] = results.as_slice() else {
        panic!("all admitted")
    };
    let store = EpisodeStoreClient::new(db, "tenant");
    let selection = search_observations(
        &store,
        &PolicyTagVisibility::new(vec![]),
        "Observer 47 solar output",
        10,
    )
    .await
    .expect("search");
    let ids = selection
        .items
        .iter()
        .map(|item| &item.source_id)
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(ids, [literal, named, shared].into());
    assert_eq!(selection.items.len(), 3);
}

#[tokio::test]
async fn descriptive_search_keeps_the_bound_subject_for_a_multiword_alias() {
    let (db, _, solar) = roster().await;
    let hits = search_observations(
        &EpisodeStoreClient::new(db, "tenant"),
        &PolicyTagVisibility::new(vec![]),
        "Observer 47 solar power guidelines",
        10,
    )
    .await
    .expect("search");
    assert_eq!(hits.items.len(), 1);
    assert_eq!(hits.items[0].source_id, solar);
}

#[tokio::test]
async fn inflected_alias_cannot_supply_a_missing_descriptor() {
    let (db, service) = setup().await;
    let results = remember_batch(
        &service,
        &Local,
        &RememberBatch {
            items: vec![
                assertion("Iris Club", &["Sailing Group"]),
                "Sailing Group course".into(),
                "Iris Club course fees".into(),
            ],
            idempotency_key: None,
        },
    )
    .await
    .expect("admit");
    let [Stored(_), Stored(_), Stored(canonical)] = results.as_slice() else {
        panic!("all admitted")
    };
    let hits = search_observations(
        &EpisodeStoreClient::new(db, "tenant"),
        &PolicyTagVisibility::new(vec![]),
        "Sailing Group sail course fees schedule",
        10,
    )
    .await
    .expect("search");
    assert_eq!(hits.items.len(), 1);
    assert_eq!(&hits.items[0].source_id, canonical);
}

#[tokio::test]
async fn numeric_alias_near_miss_cannot_displace_the_canonical_name() {
    let (db, service) = setup().await;
    let results = remember_batch(
        &service,
        &Local,
        &RememberBatch {
            items: vec![
                assertion("Mara Hale", &["Observer 47"]),
                "Mara Hale confirmed solar output.".into(),
                "Observer A47 confirmed solar output.".into(),
            ],
            idempotency_key: None,
        },
    )
    .await
    .expect("admit");
    let [Stored(_), Stored(canonical), Stored(_)] = results.as_slice() else {
        panic!("all admitted")
    };
    let store = EpisodeStoreClient::new(db, "tenant");
    let snapshot = store
        .observation_snapshot(Default::default())
        .await
        .expect("snapshot");
    let hits = search_observations(
        &snapshot,
        &PolicyTagVisibility::new(vec![]),
        "Observer 47 solar output",
        1,
    )
    .await
    .expect("search");
    assert_eq!(hits.items.len(), 1);
    assert_eq!(&hits.items[0].source_id, canonical);
}

#[tokio::test]
async fn alias_search_preserves_a_trailing_numeric_unit() {
    let (db, service) = setup().await;
    let results = remember_batch(
        &service,
        &Local,
        &RememberBatch {
            items: vec![
                assertion("Mara Hale", &["Orchid"]),
                "Mara Hale reported humidity 45% today.".into(),
                "Orchid reported humidity 45.".into(),
            ],
            idempotency_key: None,
        },
    )
    .await
    .expect("admit");
    let [Stored(_), Stored(percent), Stored(_)] = results.as_slice() else {
        panic!("all admitted")
    };
    let hits = search_observations(
        &EpisodeStoreClient::new(db, "tenant"),
        &PolicyTagVisibility::new(vec![]),
        "Orchid humidity 45%",
        10,
    )
    .await
    .expect("search");
    assert_eq!(hits.items.len(), 1);
    assert_eq!(&hits.items[0].source_id, percent);
}

#[tokio::test]
async fn decorated_alias_keeps_the_same_resolved_subject() {
    let (db, _, solar) = roster().await;
    let hits = search_observations(
        &EpisodeStoreClient::new(db, "tenant"),
        &PolicyTagVisibility::new(vec![]),
        "@Observer 47 solar power",
        10,
    )
    .await
    .expect("search");
    std::assert_matches!(hits.subject, SubjectMatch::Resolved { .. });
    assert_eq!(hits.items[0].source_id, solar);
}
