use std::sync::Arc;

use serde_json::json;

use crate::memory::episode_store::EpisodeStoreClient;
use crate::shared::temporal::normalize_dt;
use crate::storage::{DbClient, SurrealDbClient};

async fn make_db() -> Arc<SurrealDbClient> {
    let db_name = format!(
        "episode_store_test_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let db_client = Arc::new(
        SurrealDbClient::connect_in_memory_with_namespaces(&db_name, &["org".to_string()], "warn")
            .await
            .expect("connect in memory db"),
    );
    db_client
        .apply_migrations("org")
        .await
        .expect("apply migrations");
    #[cfg(feature = "streamable-http")]
    db_client
        .execute_migration_script(
            include_str!("../../../migrations/042_tenant_change_event.surql"),
            "org",
        )
        .await
        .expect("apply HTTP outbox migration");
    db_client
}

async fn seed_fact(db_client: &Arc<SurrealDbClient>, fact_id: &str, invalidated: bool) {
    let now = normalize_dt(chrono::Utc::now());
    let embedding = vec![0.1f64; 1536];
    db_client
        .create(
            fact_id,
            json!({
                "fact_id": fact_id,
                "fact_type": "note",
                "content": format!("content {fact_id}"),
                "quote": format!("content {fact_id}"),
                "source_episode": "episode:seed",
                "t_valid": now,
                "t_ingested": now,
                "confidence": 0.9,
                "index_keys": [],
                "access_count": 0,
                "entity_links": [],
                "scope": "org",
                "policy_tags": [],
                "provenance": {"source_episode": "episode:seed"},
                "embedding": embedding,
                "embedding_provider": "legacy-test",
                "embedding_model": "legacy-model",
                "embedding_dimension": 1536,
                "embedding_signature": Some("embsig:test"),
                "embedding_updated_at": now,
                "t_invalid": if invalidated {
                    Some(now)
                } else {
                    None
                },
            }),
            "org",
            crate::knowledge::queries::FACT_TEMPORAL_FIELDS,
        )
        .await
        .expect("seed fact should succeed");
}

#[cfg(feature = "streamable-http")]
#[tokio::test]
async fn lost_http_acknowledgement_recovers_the_committed_item_receipt() {
    use crate::memory::request_store::RequestStoreClient;
    use crate::platform::fault_injection::{FailOnceAt, FaultPoint};
    use crate::storage::BoundDbClient;

    let db = make_db().await;
    let request = RequestStoreClient::new(db.clone(), "org")
        .reserve_remember("owner", "retry", &json!({"items":[{"content":"original"}]}))
        .await
        .expect("reserve");
    let fault = Arc::new(FailOnceAt::new(FaultPoint::OutboxMutationCommitted));
    let mut bound = BoundDbClient::new(db.clone(), "org");
    bound.set_fault_injector(fault.clone());
    let outcome = EpisodeStoreClient::from_bound(bound)
        .create_agent_observation_with_receipt_and_event(
            &request,
            0,
            "episode:lost",
            "src_lost",
            json!({"episode_id":"episode:lost","source_type":"observation",
                       "source_id":"lost","content":"original","policy_tags":[],
                       "t_ingested":"2026-01-01T00:00:00Z"}),
            "ui://memory/apps/ingestion_review",
        )
        .await
        .expect("recover by request and position after commit");
    assert_eq!(fault.consumed(), 1);
    assert_eq!(outcome, super::AgentItemOutcome::Stored("src_lost".into()));
    let events = db
        .query(
            "SELECT VALUE change_kind FROM tenant_change_event",
            None,
            "org",
        )
        .await
        .expect("outbox");
    assert_eq!(events, json!(["episode_created"]));
}

#[cfg(feature = "streamable-http")]
#[tokio::test]
async fn create_with_event_commits_episode_revision_and_event_atomically() {
    let db_client = make_db().await;
    let store = EpisodeStoreClient::new(db_client.clone(), "org");
    let content = json!({
        "episode_id": "episode:outbox_test",
        "source_type": "inline",
        "source_id": "outbox_test",
        "content": "hello",
        "policy_tags": [],
        "t_ref": "2026-11-21T00:00:00Z",
        "t_ingested": "2026-11-21T00:00:00Z",
    });
    store
        .create_with_event(
            "episode:outbox_test",
            content.clone(),
            "ui://memory/apps/ingestion_review",
        )
        .await
        .expect("episode and event commit");
    store
        .create_with_event(
            "episode:outbox_test",
            content,
            "ui://memory/apps/ingestion_review",
        )
        .await
        .expect("repeat of the same episode commit is idempotent");
    let conflicting = store
        .create_with_event(
            "episode:outbox_test",
            json!({
                "episode_id": "episode:outbox_test",
                "source_type": "inline",
                "source_id": "outbox_test",
                "content": "different committed content",
                "policy_tags": [],
                "t_ref": "2026-11-21T00:00:00Z",
                "t_ingested": "2026-11-21T00:00:00Z",
            }),
            "ui://memory/apps/ingestion_review",
        )
        .await;
    assert!(
        conflicting.is_err(),
        "same record id cannot be rewritten as a new create"
    );

    let episode = db_client
        .select_one("episode:outbox_test", "org")
        .await
        .expect("select episode")
        .expect("episode exists");
    assert_eq!(episode["content"], "hello");
    assert_eq!(episode["known_revision"], 1);
    let events = db_client
        .query(
            "SELECT * FROM tenant_change_event WHERE resource_id = $resource",
            Some(json!({"resource": "ui://memory/apps/ingestion_review"})),
            "org",
        )
        .await
        .expect("select event");
    let events: Vec<serde_json::Value> = serde_json::from_value(events).expect("parse events");
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["change_kind"], "episode_created");
    let revisions = db_client
        .query(
            "SELECT revision, affected_record_ids FROM knowledge_revision",
            None,
            "org",
        )
        .await
        .expect("read commit ledger");
    assert_eq!(revisions.as_array().map(Vec::len), Some(1));
    assert_eq!(revisions[0]["revision"], 1);
    assert_eq!(
        revisions[0]["affected_record_ids"],
        json!(["episode:outbox_test"])
    );
    let clock = db_client
        .query(
            "SELECT VALUE latest_revision FROM knowledge_revision_clock:active LIMIT 1",
            None,
            "org",
        )
        .await
        .expect("read revision clock");
    assert_eq!(clock, json!([1]));
}

#[tokio::test]
async fn count_episodes_returns_zero_for_empty_store() {
    let db_client = make_db().await;
    let store = EpisodeStoreClient::new(db_client, "org");

    let count = store.count_episodes().await.expect("count episodes");

    assert_eq!(count, 0);
}

async fn seed_episode(store: &EpisodeStoreClient, record_id: &str, t_ingested: &str) {
    store
        .create(
            record_id,
            json!({
                "episode_id": record_id,
                "source_type": "inline",
                "source_id": record_id,
                "content": format!("content {record_id}"),
                "policy_tags": [],
                "t_ref": "2026-01-01T00:00:00Z",
                "t_ingested": t_ingested,
            }),
        )
        .await
        .expect("seed episode should succeed");
}

async fn mapped_source_fixture(public_id: &str) -> EpisodeStoreClient {
    let store = EpisodeStoreClient::new(make_db().await, "org");
    seed_episode(&store, "episode:old-one", "2026-01-01T00:00:00Z").await;
    store.db.query(
            "CREATE agent_source_identity SET public_id = $public_id, episode_id = 'episode:old-one'",
            Some(json!({"public_id": public_id})),
        ).await.expect("seed mapping");
    store
}

#[tokio::test]
async fn source_integrity_search_preserves_existing_opaque_id() {
    use crate::memory::api::{PolicyTagVisibility, search_observations};
    let store = mapped_source_fixture("src_old").await;
    crate::storage::map_identity_pages(&store.db, false)
        .await
        .unwrap();
    let hits = search_observations(&store, &PolicyTagVisibility::new(vec![]), "content", 1)
        .await
        .unwrap()
        .items;
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].source_id, "src_old");
}

#[tokio::test]
async fn source_integrity_search_refuses_record_keys_in_public_ids() {
    use crate::memory::api::{PolicyTagVisibility, search_observations};
    let store = mapped_source_fixture("src_episode:old-one").await;
    let result = search_observations(&store, &PolicyTagVisibility::new(vec![]), "content", 1).await;
    std::assert_matches!(result, Err(crate::MemoryError::Storage(_)));
}

#[tokio::test]
async fn source_integrity_rejects_mismatched_addressed_episode() {
    let store = mapped_source_fixture("src_old").await;
    store
        .db
        .query(
            "UPDATE episode:⟨old-one⟩ SET episode_id = 'episode:other'",
            None,
        )
        .await
        .unwrap();
    let result = store.select_agent_observation("src_old").await;
    std::assert_matches!(result, Err(crate::MemoryError::Storage(_)));
}

#[tokio::test]
async fn source_integrity_conversion_refuses_embedded_record_key() {
    let store = mapped_source_fixture("src_episode:old-one").await;
    assert!(
        crate::storage::map_identity_pages(&store.db, false)
            .await
            .is_err()
    );
}

/// An empty store has never learned anything, which reads as absent.
#[tokio::test]
async fn newest_t_ingested_returns_none_for_empty_store() {
    let db_client = make_db().await;
    let store = EpisodeStoreClient::new(db_client, "org");

    let newest = store.newest_t_ingested().await.expect("newest t_ingested");

    assert_eq!(newest, None);
}

/// The newest ingest time across episodes, not an arbitrary row.
#[tokio::test]
async fn newest_t_ingested_returns_max_t_ingested() {
    let db_client = make_db().await;
    let store = EpisodeStoreClient::new(db_client.clone(), "org");
    seed_episode(&store, "episode:old", "2026-01-10T10:00:00Z").await;
    seed_episode(&store, "episode:new", "2026-03-10T10:00:00Z").await;
    seed_episode(&store, "episode:middle", "2026-02-10T10:00:00Z").await;

    let newest = store
        .newest_t_ingested()
        .await
        .expect("newest t_ingested")
        .expect("episodes were seeded");

    assert_eq!(
        newest,
        chrono::DateTime::parse_from_rfc3339("2026-03-10T10:00:00Z")
            .expect("literal is RFC 3339")
            .with_timezone(&chrono::Utc)
    );
}

#[tokio::test]
async fn active_facts_by_episode_returns_empty_when_fact_table_missing() {
    let db_name = format!(
        "episode_store_unmigrated_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let db_client = Arc::new(
        SurrealDbClient::connect_in_memory_with_namespaces(&db_name, &["org".to_string()], "warn")
            .await
            .expect("connect in memory db"),
    );
    let store = crate::knowledge::graph_store::KnowledgeGraphStore::new(db_client.clone(), "org");
    let cutoff = normalize_dt(chrono::Utc::now());

    let facts = store
        .select_active_facts_by_episode("episode:seed", &cutoff, 10)
        .await
        .expect("must not error on missing table");
    assert!(facts.is_empty());
}

#[tokio::test]
async fn active_facts_by_episode_filters_invalidated_and_limits() {
    let db_client = make_db().await;
    seed_fact(&db_client, "fact:1", false).await;
    seed_fact(&db_client, "fact:2", true).await;
    seed_fact(&db_client, "fact:3", false).await;
    let store = crate::knowledge::graph_store::KnowledgeGraphStore::new(db_client.clone(), "org");
    let cutoff = normalize_dt(chrono::Utc::now() + chrono::Duration::seconds(1));

    let facts = store
        .select_active_facts_by_episode("episode:seed", &cutoff, 2)
        .await
        .expect("select active facts");
    let ids: Vec<&str> = facts
        .iter()
        .filter_map(|record| record.get("fact_id").and_then(|v| v.as_str()))
        .collect();
    // Invalidated fact:2 excluded; limit 2 caps the page.
    assert_eq!(ids, vec!["fact:1", "fact:3"]);
}
