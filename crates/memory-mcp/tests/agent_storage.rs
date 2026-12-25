#[path = "common/observation.rs"]
mod observation;
use observation::store_observation;
use std::sync::Arc;

use memory_mcp::memory::request_store::RequestStoreClient;
use memory_mcp::storage::{DbClient, EpisodeStoreClient, SurrealDbClient};
use serde_json::json;

async fn database() -> Arc<SurrealDbClient> {
    let db = Arc::new(
        SurrealDbClient::connect_in_memory("agent_storage", "tenant", "warn")
            .await
            .expect("open isolated store"),
    );
    db.apply_migrations("tenant")
        .await
        .expect("apply migrations");
    db
}

#[tokio::test]
async fn source_identity_and_revision_are_committed_with_original_source() {
    let db = database().await;
    let store = EpisodeStoreClient::new(db.clone(), "tenant");
    let original = "  café\n";
    store
        .create_agent_observation(
            "episode:source-one",
            "src_opaque_one",
            json!({
                "episode_id": "episode:source-one",
                "source_type": "observation",
                "source_id": "internal-source-one",
                "content": original,
                "t_ref": "2026-01-01T00:00:00Z",
                "t_ingested": "2026-01-01T00:00:00Z",
                "policy_tags": []
            }),
        )
        .await
        .expect("commit source");
    let episode = db
        .select_one("episode:source-one", "tenant")
        .await
        .expect("query source")
        .expect("source exists");
    let catalog = db
        .query("INFO FOR DB", None, "tenant")
        .await
        .expect("local catalog");
    let tables = catalog[0]["tables"].as_object().expect("table definitions");
    assert!(tables.contains_key("episode"));
    assert!(!tables.contains_key("tenant_change_event"));
    assert_eq!(episode["content"], original);
    assert_eq!(episode["known_revision"], 1);
    let mapping = db
        .query(
            "SELECT public_id, episode_id FROM agent_source_identity WHERE public_id = $public_id",
            Some(json!({"public_id": "src_opaque_one"})),
            "tenant",
        )
        .await
        .expect("query mapping");
    assert_eq!(
        mapping,
        json!([{"public_id":"src_opaque_one", "episode_id":"episode:source-one"}])
    );
}

#[tokio::test]
async fn omitted_observation_time_is_stored_as_unknown() {
    let db = database().await;
    let store = EpisodeStoreClient::new(db.clone(), "tenant");
    store
        .create_agent_observation(
            "episode:unknown-time",
            "src_unknown_time",
            json!({
                "episode_id": "episode:unknown-time",
                "source_type": "observation",
                "source_id": "unknown-time",
                "content": "an observation with no declared time",
                "t_ingested": "2026-01-01T00:00:00Z",
                "policy_tags": []
            }),
        )
        .await
        .expect("store observation without inventing its time");
    let episode = db
        .select_one("episode:unknown-time", "tenant")
        .await
        .expect("query source")
        .expect("source exists");
    assert!(episode.get("t_ref").is_none_or(serde_json::Value::is_null));
    assert_eq!(episode["known_revision"], 1);
}

#[tokio::test]
async fn committed_undated_source_is_addressable_by_public_identity() {
    let db = database().await;
    let writer = EpisodeStoreClient::new(db.clone(), "tenant");
    writer
        .create_agent_observation(
            "episode:addressed",
            "src_addressed",
            json!({
                "episode_id": "episode:addressed", "source_type": "observation",
                "source_id": "addressed", "content": "original undated observation",
                "t_ingested": "2026-01-01T00:00:00Z", "policy_tags": []
            }),
        )
        .await
        .expect("store source");
    let reader = EpisodeStoreClient::new(db, "tenant");
    let source = reader
        .select_agent_observation("src_addressed")
        .await
        .expect("read source")
        .expect("source exists");
    assert_eq!(source["content"], "original undated observation");
    assert!(source.get("t_ref").is_none_or(serde_json::Value::is_null));
}

#[tokio::test]
async fn addressed_domain_read_uses_stored_source_and_trusted_visibility() {
    struct Allow;
    #[async_trait::async_trait]
    impl memory_mcp::memory::api::ObservationVisibility for Allow {
        async fn may_read(
            &self,
            _: &memory_mcp::models::Episode,
        ) -> Result<bool, memory_mcp::MemoryError> {
            Ok(true)
        }
    }
    let db = database().await;
    let writer = EpisodeStoreClient::new(db.clone(), "tenant");
    writer.create_agent_observation("episode:domain", "src_domain", json!({
        "episode_id": "episode:domain", "source_type": "observation", "source_id": "domain",
        "content": "original undated source", "t_ingested": "2026-01-01T00:00:00Z", "policy_tags": []
    })).await.expect("store");
    let reader = EpisodeStoreClient::new(db, "tenant");
    let result = memory_mcp::memory::api::recall_observation(&reader, &Allow, "src_domain")
        .await
        .expect("read")
        .expect("available");
    assert_eq!(result.source_id, "src_domain");
    assert_eq!(result.content, "original undated source");
    assert_eq!(result.observed_at, None);
}

#[tokio::test]
async fn addressed_read_applies_trusted_source_tags_without_disclosing_denied_source() {
    use memory_mcp::memory::api::{PolicyTagVisibility, recall_observation};
    let db = database().await;
    let store = EpisodeStoreClient::new(db, "tenant");
    store.create_agent_observation("episode:secret", "src_secret", json!({
        "episode_id": "episode:secret", "source_type": "observation", "source_id": "secret",
        "content": "sensitive", "t_ingested": "2026-01-01T00:00:00Z", "policy_tags": ["private"]
    })).await.expect("store");
    let allowed = PolicyTagVisibility::new(vec!["private".into()]);
    let denied = PolicyTagVisibility::new(vec!["public".into()]);
    assert_eq!(
        recall_observation(&store, &allowed, "src_secret")
            .await
            .expect("read")
            .expect("allowed")
            .content,
        "sensitive"
    );
    assert_eq!(
        recall_observation(&store, &denied, "src_secret")
            .await
            .expect("denied"),
        recall_observation(&store, &denied, "src_missing")
            .await
            .expect("missing")
    );
}

#[tokio::test]
async fn missing_public_source_identity_is_unavailable() {
    let db = database().await;
    let store = EpisodeStoreClient::new(db, "tenant");
    assert!(
        store
            .select_agent_observation("src_absent")
            .await
            .expect("lookup")
            .is_none()
    );
}

#[tokio::test]
async fn orphaned_public_source_identity_is_reported_as_storage_failure() {
    let db = database().await;
    db.query(
        "CREATE agent_source_identity SET public_id = 'src_orphan', episode_id = 'episode:missing'",
        None,
        "tenant",
    )
    .await
    .expect("create corrupt mapping fixture");
    let store = EpisodeStoreClient::new(db, "tenant");
    assert!(matches!(
        store.select_agent_observation("src_orphan").await,
        Err(memory_mcp::error::MemoryError::Storage(_))
    ));
}

#[tokio::test]
async fn reused_public_identity_rolls_back_second_source_and_revision() {
    let db = database().await;
    let store = EpisodeStoreClient::new(db.clone(), "tenant");
    let episode = |id: &str| {
        json!({
            "episode_id": format!("episode:{id}"),
            "source_type": "observation",
            "source_id": id,
            "content": "original",
            "t_ref": "2026-01-01T00:00:00Z",
            "t_ingested": "2026-01-01T00:00:00Z",
            "policy_tags": []
        })
    };
    store
        .create_agent_observation("episode:first", "src_shared", episode("first"))
        .await
        .expect("first source");
    assert!(
        store
            .create_agent_observation("episode:second", "src_shared", episode("second"))
            .await
            .is_err()
    );
    assert!(
        db.select_one("episode:second", "tenant")
            .await
            .expect("lookup")
            .is_none()
    );
    let revisions = db
        .query(
            "SELECT VALUE revision FROM knowledge_revision ORDER BY revision",
            None,
            "tenant",
        )
        .await
        .expect("read revision ledger");
    assert_eq!(revisions, json!([1]));
}

#[tokio::test]
async fn source_record_with_mismatched_episode_identity_is_rejected_without_writing() {
    let db = database().await;
    let store = EpisodeStoreClient::new(db.clone(), "tenant");
    let result = store
        .create_agent_observation(
            "episode:first",
            "src_first",
            json!({
                "episode_id": "episode:different",
                "source_type": "observation", "source_id": "first", "content": "original",
                "t_ref": "2026-01-01T00:00:00Z", "t_ingested": "2026-01-01T00:00:00Z",
                "policy_tags": []
            }),
        )
        .await;
    assert!(result.is_err());
    assert!(
        db.select_one("episode:first", "tenant")
            .await
            .expect("lookup")
            .is_none()
    );
}

#[tokio::test]
async fn concurrent_distinct_observations_keep_distinct_identities_and_revisions() {
    let db = database().await;
    let store = EpisodeStoreClient::new(db.clone(), "tenant");
    let episode = |id: &str| {
        json!({
            "episode_id": format!("episode:{id}"), "source_type": "observation",
            "source_id": id, "content": "same text",
            "t_ref": "2026-01-01T00:00:00Z", "t_ingested": "2026-01-01T00:00:00Z",
            "policy_tags": []
        })
    };
    let (a, b) = tokio::join!(
        store.create_agent_observation("episode:a", "src_a", episode("a")),
        store.create_agent_observation("episode:b", "src_b", episode("b")),
    );
    a.expect("first source");
    b.expect("second source");
    let mapping = db
        .query(
            "SELECT public_id, episode_id FROM agent_source_identity ORDER BY public_id",
            None,
            "tenant",
        )
        .await
        .expect("read identities");
    assert_eq!(
        mapping,
        json!([
            {"public_id":"src_a", "episode_id":"episode:a"},
            {"public_id":"src_b", "episode_id":"episode:b"}
        ])
    );
    let revisions = db
        .query(
            "SELECT VALUE revision FROM knowledge_revision ORDER BY revision",
            None,
            "tenant",
        )
        .await
        .expect("read revisions");
    assert_eq!(revisions, json!([1, 2]));
}

#[tokio::test]
async fn schema_readiness_refuses_missing_public_identity_uniqueness_index() {
    let db = database().await;
    db.query(
        "REMOVE INDEX agent_source_public ON agent_source_identity",
        None,
        "tenant",
    )
    .await
    .expect("remove uniqueness index");
    let error = db
        .apply_migrations("tenant")
        .await
        .expect_err("missing index must block readiness");
    assert!(error.to_string().contains("agent_source_public"));
}

#[tokio::test]
async fn schema_readiness_refuses_nonunique_public_identity_index() {
    let db = database().await;
    db.query("REMOVE INDEX agent_source_public ON agent_source_identity; DEFINE INDEX agent_source_public ON agent_source_identity FIELDS public_id", None, "tenant")
        .await.expect("replace unique index");
    let error = db
        .apply_migrations("tenant")
        .await
        .expect_err("nonunique index must block readiness");
    assert!(error.to_string().contains("agent_source_public"));
}

#[tokio::test]
async fn schema_readiness_refuses_required_observation_time() {
    let db = database().await;
    db.query(
        "DEFINE FIELD OVERWRITE t_ref ON TABLE episode TYPE datetime",
        None,
        "tenant",
    )
    .await
    .expect("install incompatible field definition");
    let error = db
        .apply_migrations("tenant")
        .await
        .expect_err("required observation time must block readiness");
    assert!(error.to_string().contains("t_ref"));
}

#[cfg(feature = "streamable-http")]
#[tokio::test]
async fn http_observation_atomically_publishes_one_event_after_source_commit() {
    let db = database().await;
    db.query(
        include_str!("../migrations/042_tenant_change_event.surql"),
        None,
        "tenant",
    )
    .await
    .expect("install outbox schema");
    let store = EpisodeStoreClient::new(db.clone(), "tenant");
    let content = json!({
        "episode_id": "episode:http", "source_type": "observation", "source_id": "http",
        "content": "original", "t_ref": "2026-01-01T00:00:00Z",
        "t_ingested": "2026-01-01T00:00:00Z", "policy_tags": []
    });
    store
        .create_agent_observation_with_event(
            "episode:http",
            "src_http",
            content.clone(),
            "ui://memory/apps/ingestion_review",
        )
        .await
        .expect("commit with event");
    store
        .create_agent_observation_with_event(
            "episode:http",
            "src_http",
            content,
            "ui://memory/apps/ingestion_review",
        )
        .await
        .expect("replay");
    let events = db
        .query(
            "SELECT VALUE change_kind FROM tenant_change_event",
            None,
            "tenant",
        )
        .await
        .expect("query outbox");
    assert_eq!(events, json!(["episode_created"]));
    let source = db
        .select_one("episode:http", "tenant")
        .await
        .expect("read")
        .expect("source");
    assert_eq!(source["known_revision"], 1);
}

#[cfg(feature = "streamable-http")]
#[tokio::test]
async fn http_replay_with_changed_source_content_is_rejected() {
    let db = database().await;
    db.query(
        include_str!("../migrations/042_tenant_change_event.surql"),
        None,
        "tenant",
    )
    .await
    .expect("install outbox schema");
    let store = EpisodeStoreClient::new(db.clone(), "tenant");
    let mut content = json!({
        "episode_id": "episode:replay", "source_type": "observation", "source_id": "replay",
        "content": "original", "t_ref": "2026-01-01T00:00:00Z",
        "t_ingested": "2026-01-01T00:00:00Z", "policy_tags": []
    });
    store
        .create_agent_observation_with_event(
            "episode:replay",
            "src_replay",
            content.clone(),
            "ui://memory/apps/ingestion_review",
        )
        .await
        .expect("commit original");
    content["content"] = json!("changed");
    let result = store
        .create_agent_observation_with_event(
            "episode:replay",
            "src_replay",
            content,
            "ui://memory/apps/ingestion_review",
        )
        .await;
    assert!(
        result.is_err(),
        "changed source must not be acknowledged as a replay"
    );
    let episode = db
        .select_one("episode:replay", "tenant")
        .await
        .expect("read source")
        .expect("source exists");
    assert_eq!(episode["content"], "original");
    let events = db
        .query(
            "SELECT VALUE change_kind FROM tenant_change_event",
            None,
            "tenant",
        )
        .await
        .expect("query outbox");
    assert_eq!(events, json!(["episode_created"]));
}

#[cfg(feature = "streamable-http")]
#[tokio::test]
async fn http_identity_collision_does_not_publish_event_or_second_source() {
    let db = database().await;
    db.query(
        include_str!("../migrations/042_tenant_change_event.surql"),
        None,
        "tenant",
    )
    .await
    .expect("install outbox schema");
    let store = EpisodeStoreClient::new(db.clone(), "tenant");
    let episode = |id: &str| {
        json!({
            "episode_id": format!("episode:{id}"), "source_type": "observation", "source_id": id,
            "content": "original", "t_ref": "2026-01-01T00:00:00Z",
            "t_ingested": "2026-01-01T00:00:00Z", "policy_tags": []
        })
    };
    store
        .create_agent_observation_with_event(
            "episode:first",
            "src_shared",
            episode("first"),
            "ui://memory/apps/ingestion_review",
        )
        .await
        .expect("commit first source");
    assert!(
        store
            .create_agent_observation_with_event(
                "episode:second",
                "src_shared",
                episode("second"),
                "ui://memory/apps/ingestion_review"
            )
            .await
            .is_err()
    );
    assert!(
        db.select_one("episode:second", "tenant")
            .await
            .expect("read")
            .is_none()
    );
    let events = db
        .query(
            "SELECT VALUE change_kind FROM tenant_change_event",
            None,
            "tenant",
        )
        .await
        .expect("query outbox");
    assert_eq!(events, json!(["episode_created"]));
}

#[tokio::test]
async fn source_identity_lookup_uses_unique_index() {
    let db = database().await;
    let plan = db.query(
        "SELECT public_id, episode_id FROM agent_source_identity WHERE public_id = $public_id AND episode_id = $episode_id LIMIT 1 EXPLAIN",
        Some(json!({"public_id": "src_example", "episode_id": "episode:example"})), "tenant"
    ).await.expect("explain indexed lookup");
    assert!(
        plan.to_string().contains("agent_source_public")
            || plan.to_string().contains("agent_source_episode"),
        "unexpected query plan: {plan}"
    );
}

#[tokio::test]
async fn upgrading_existing_store_preserves_legacy_source_and_revision() {
    let db = database().await;
    db.query(
        "REMOVE TABLE agent_source_identity; DELETE script_migration:⟨071_source_withdrawal_surql⟩; REMOVE TABLE agent_request; REMOVE TABLE agent_request_item; REMOVE INDEX episode_content_search ON TABLE episode; DELETE script_migration:⟨058_agent_source_identity_surql⟩; DELETE script_migration:⟨059_optional_observation_time_surql⟩; DELETE script_migration:⟨060_agent_observation_search_surql⟩; DELETE script_migration:⟨061_agent_request_reservation_surql⟩; DELETE script_migration:⟨062_agent_request_item_surql⟩; DELETE script_migration:⟨063_agent_request_outcomes_surql⟩; DEFINE FIELD OVERWRITE t_ref ON TABLE episode TYPE datetime",
        None, "tenant",
    ).await.expect("construct pre-upgrade schema fixture");
    db.query(
        include_str!("fixtures/pre_observation_annotations.surql"),
        None,
        "tenant",
    )
    .await
    .expect("rewind annotation schema");
    let store = EpisodeStoreClient::new(db.clone(), "tenant");
    let original = json!({
        "episode_id": "episode:preupgrade", "source_type": "document", "source_id": "old",
        "content": "original legacy source", "t_ref": "2026-01-01T00:00:00Z",
        "t_ingested": "2026-01-01T00:00:00Z", "policy_tags": []
    });
    store
        .create("episode:preupgrade", original)
        .await
        .expect("write old format");
    let before = db
        .select_one("episode:preupgrade", "tenant")
        .await
        .expect("legacy read")
        .expect("legacy record");
    db.apply_migrations("tenant")
        .await
        .expect("upgrade old store");
    db.apply_migrations("tenant")
        .await
        .expect("repeat upgrade safely");
    let source = db
        .select_one("episode:preupgrade", "tenant")
        .await
        .expect("read")
        .expect("preserved source");
    assert_eq!(source, before);
    assert_eq!(source["content"], "original legacy source");
    assert_eq!(source["t_ref"], "2026-01-01T00:00:00Z");
    assert_eq!(source["known_revision"], 1);
    let indexed = db
        .query(
            "SELECT VALUE episode_id FROM episode WHERE content @@ 'legacy'",
            None,
            "tenant",
        )
        .await
        .expect("search pre-upgrade content after index creation");
    assert_eq!(indexed, json!(["episode:preupgrade"]));
    let mappings = db
        .query("SELECT * FROM agent_source_identity", None, "tenant")
        .await
        .expect("read mapping");
    assert_eq!(mappings, json!([]));
}

#[tokio::test]
async fn source_payload_rejects_untrusted_sql_field_names_before_write() {
    let db = database().await;
    let store = EpisodeStoreClient::new(db.clone(), "tenant");
    let result = store.create_agent_observation("episode:bad-field", "src_bad_field", json!({
        "episode_id": "episode:bad-field", "source_type": "observation", "source_id": "x",
        "content": "original", "t_ref": "2026-01-01T00:00:00Z", "t_ingested": "2026-01-01T00:00:00Z",
        "policy_tags": [], "invalid-field": "not an identifier"
    })).await;
    assert!(matches!(
        result,
        Err(memory_mcp::error::MemoryError::Validation(_))
    ));
    assert!(
        db.select_one("episode:bad-field", "tenant")
            .await
            .expect("read")
            .is_none()
    );
}

#[tokio::test]
async fn equal_public_ids_are_isolated_by_surreal_namespaces() {
    use surrealdb::engine::local::Mem;
    let root = surrealdb::Surreal::new::<Mem>(())
        .await
        .expect("open shared database engine");
    let a = root.clone();
    a.use_ns("tenant_a").use_db("memory").await.expect("bind a");
    let b = root.clone();
    b.use_ns("tenant_b").use_db("memory").await.expect("bind b");
    let a = Arc::new(SurrealDbClient::from_prebound_mem(a, "tenant_a", "warn"));
    let b = Arc::new(SurrealDbClient::from_prebound_mem(b, "tenant_b", "warn"));
    a.apply_migrations("tenant_a").await.expect("migrate a");
    b.apply_migrations("tenant_b").await.expect("migrate b");
    let episode = |content: &str| {
        json!({
            "episode_id": "episode:same", "source_type": "observation", "source_id": "same",
            "content": content, "t_ref": "2026-01-01T00:00:00Z",
            "t_ingested": "2026-01-01T00:00:00Z", "policy_tags": []
        })
    };
    let store_a = EpisodeStoreClient::new(a.clone(), "tenant_a");
    let store_b = EpisodeStoreClient::new(b.clone(), "tenant_b");
    store_a
        .create_agent_observation("episode:same", "src_same", episode("tenant A"))
        .await
        .expect("write a");
    store_b
        .create_agent_observation("episode:same", "src_same", episode("tenant B"))
        .await
        .expect("write b");
    let row_a = a
        .select_one("episode:same", "tenant_a")
        .await
        .expect("read a")
        .expect("source a");
    let row_b = b
        .select_one("episode:same", "tenant_b")
        .await
        .expect("read b")
        .expect("source b");
    assert_eq!(row_a["content"], "tenant A");
    assert_eq!(row_b["content"], "tenant B");
    assert_eq!(
        store_a
            .select_agent_observation("src_same")
            .await
            .expect("public read a")
            .expect("source a")["content"],
        "tenant A"
    );
    assert_eq!(
        store_b
            .select_agent_observation("src_same")
            .await
            .expect("public read b")
            .expect("source b")["content"],
        "tenant B"
    );
    assert!(a.select_one("episode:same", "tenant_b").await.is_err());
}

#[tokio::test]
async fn upgrading_unknown_legacy_revision_does_not_invent_history() {
    let db = database().await;
    db.query("REMOVE TABLE agent_source_identity; DELETE script_migration:⟨071_source_withdrawal_surql⟩; DELETE script_migration:⟨058_agent_source_identity_surql⟩", None, "tenant")
        .await.expect("construct pre-upgrade schema fixture");
    db.query("CREATE episode:legacy_unknown SET episode_id = 'episode:legacy_unknown', source_type = 'document', source_id = 'legacy', content = 'unknown history', t_ref = type::datetime('2026-01-01T00:00:00Z'), t_ingested = type::datetime('2026-01-01T00:00:00Z'), policy_tags = []", None, "tenant")
        .await.expect("create legacy fixture");
    db.apply_migrations("tenant").await.expect("upgrade");
    let source = db
        .select_one("episode:legacy_unknown", "tenant")
        .await
        .expect("read")
        .expect("source");
    assert!(
        source
            .get("known_revision")
            .is_none_or(serde_json::Value::is_null)
    );
    assert_eq!(source["content"], "unknown history");
}

#[cfg(feature = "streamable-http")]
#[tokio::test]
async fn rejected_outbox_event_rolls_back_observation_identity_and_revision() {
    let db = database().await;
    db.query(
        include_str!("../migrations/042_tenant_change_event.surql"),
        None,
        "tenant",
    )
    .await
    .expect("install outbox");
    db.query("DEFINE FIELD OVERWRITE change_kind ON tenant_change_event TYPE string ASSERT $value != 'episode_created'", None, "tenant")
        .await.expect("inject event rejection");
    let store = EpisodeStoreClient::new(db.clone(), "tenant");
    let result = store.create_agent_observation_with_event(
        "episode:rejected", "src_rejected",
        json!({"episode_id":"episode:rejected", "source_type":"observation", "source_id":"rejected", "content":"original", "t_ingested":"2026-01-01T00:00:00Z", "policy_tags":[]}),
        "ui://memory/apps/ingestion_review"
    ).await;
    assert!(
        result.is_err(),
        "event failure must not acknowledge the observation"
    );
    assert!(
        db.select_one("episode:rejected", "tenant")
            .await
            .expect("read episode")
            .is_none()
    );
    let mappings = db
        .query(
            "SELECT * FROM agent_source_identity WHERE public_id = 'src_rejected'",
            None,
            "tenant",
        )
        .await
        .expect("read identities");
    assert_eq!(mappings, json!([]));
    let revisions = db
        .query(
            "SELECT VALUE revision FROM knowledge_revision",
            None,
            "tenant",
        )
        .await
        .expect("read revisions");
    assert_eq!(revisions, json!([]));
    let events = db
        .query("SELECT * FROM tenant_change_event", None, "tenant")
        .await
        .expect("read events");
    assert_eq!(events, json!([]));
    let clock = db
        .query(
            "SELECT VALUE latest_revision FROM knowledge_revision_clock:active",
            None,
            "tenant",
        )
        .await
        .expect("read revision clock");
    assert_eq!(clock, json!([0]));
}

#[cfg(feature = "streamable-http")]
#[tokio::test]
async fn http_observation_and_its_identity_survive_surreal_kv_restart_and_replay() {
    use memory_mcp::memory::api::{PolicyTagVisibility, search_observations};
    async fn open(path: &std::path::Path) -> Arc<SurrealDbClient> {
        let raw = surrealdb::Surreal::new::<surrealdb::engine::local::SurrealKv>(
            path.to_string_lossy().to_string(),
        )
        .await
        .expect("open isolated SurrealKV");
        raw.use_ns("tenant")
            .use_db("tenant")
            .await
            .expect("bind database");
        let db = Arc::new(SurrealDbClient::from_prebound(raw, "tenant", "warn"));
        db.apply_migrations("tenant").await.expect("migrate tenant");
        db
    }

    let directory = tempfile::tempdir().expect("temporary database");
    let content = json!({
        "episode_id": "episode:restart", "source_type": "observation", "source_id": "restart",
        "content": "persisted original", "t_ingested": "2026-01-01T00:00:00Z", "policy_tags": []
    });
    let first = open(directory.path()).await;
    first
        .query(
            include_str!("../migrations/042_tenant_change_event.surql"),
            None,
            "tenant",
        )
        .await
        .expect("install outbox");
    let store = EpisodeStoreClient::new(first.clone(), "tenant");
    store
        .create_agent_observation_with_event(
            "episode:restart",
            "src_restart",
            content.clone(),
            "ui://memory/apps/ingestion_review",
        )
        .await
        .expect("commit observation");
    drop(store);
    first.shutdown().await.expect("close first database");
    drop(first);

    let reopened = open(directory.path()).await;
    let store = EpisodeStoreClient::new(reopened.clone(), "tenant");
    let source = store
        .select_agent_observation("src_restart")
        .await
        .expect("resolve public identity")
        .expect("source survives restart");
    assert_eq!(source["content"], "persisted original");
    assert_eq!(source["known_revision"], 1);
    assert!(source.get("t_ref").is_none_or(serde_json::Value::is_null));
    let matches = search_observations(&store, &PolicyTagVisibility::new(vec![]), "persisted", 10)
        .await
        .expect("search after restart")
        .items;
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].source_id, "src_restart");
    assert_eq!(matches[0].content, "persisted original");
    store
        .create_agent_observation_with_event(
            "episode:restart",
            "src_restart",
            content,
            "ui://memory/apps/ingestion_review",
        )
        .await
        .expect("replay committed observation");
    let events = reopened
        .query(
            "SELECT VALUE change_kind FROM tenant_change_event",
            None,
            "tenant",
        )
        .await
        .expect("read events");
    assert_eq!(events, json!(["episode_created"]));
    let revisions = reopened
        .query(
            "SELECT VALUE revision FROM knowledge_revision",
            None,
            "tenant",
        )
        .await
        .expect("read revisions");
    assert_eq!(revisions, json!([1]));
    drop(store);
    reopened.shutdown().await.expect("close reopened database");
}

#[tokio::test]
async fn admission_returns_an_addressable_durable_source() {
    use memory_mcp::memory::api::{PolicyTagVisibility, recall_observation};
    use memory_mcp::service::MemoryService;

    let db = database().await;
    let service = MemoryService::new(db.clone(), "tenant".into(), "warn".into(), 50, 100)
        .expect("memory service");
    let receipt = store_observation(&service, "  preserved café\n")
        .await
        .expect("admit observation");
    let reader = EpisodeStoreClient::new(db, "tenant");
    let source = recall_observation(
        &reader,
        &PolicyTagVisibility::new(vec![]),
        &receipt.source_id,
    )
    .await
    .expect("read observation")
    .expect("source is addressable");
    assert_eq!(source.content, "  preserved café\n");
    assert_eq!(source.source_id, receipt.source_id);
    assert_eq!(source.observed_at, None);
}

#[tokio::test]
async fn undated_observation_is_searchable_without_extraction() {
    use memory_mcp::memory::api::{PolicyTagVisibility, search_observations};
    use memory_mcp::service::MemoryService;

    let db = database().await;
    let writer = MemoryService::new(db.clone(), "tenant".into(), "warn".into(), 50, 100)
        .expect("memory service");
    let receipt = store_observation(&writer, "Солнечная батарея запланирована")
        .await
        .expect("admit observation");
    let reader = EpisodeStoreClient::new(db, "tenant");
    let found = search_observations(&reader, &PolicyTagVisibility::new(vec![]), "батарея", 10)
        .await
        .expect("search sources")
        .items;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].source_id, receipt.source_id);
    assert_eq!(found[0].content, "Солнечная батарея запланирована");
    assert_eq!(found[0].observed_at, None);
}

#[tokio::test]
async fn source_search_filters_restricted_and_unmapped_rows_before_limit() {
    use memory_mcp::memory::api::{PolicyTagVisibility, search_observations};
    let db = database().await;
    let store = EpisodeStoreClient::new(db, "tenant");
    for (episode_id, public_id, tags) in [
        ("episode:private", "src_private", json!(["private"])),
        ("episode:visible", "src_visible", json!([])),
    ] {
        store.create_agent_observation(episode_id, public_id, json!({
            "episode_id": episode_id, "source_type": "observation", "source_id": episode_id,
            "content": "uniquequery", "t_ingested": "2026-01-01T00:00:00Z", "policy_tags": tags
        })).await.expect("store observation");
    }
    store
        .create(
            "episode:unmapped",
            json!({
                "episode_id": "episode:unmapped", "source_type": "legacy", "source_id": "unmapped",
                "content": "uniquequery", "t_ingested": "2026-01-01T00:00:00Z", "policy_tags": []
            }),
        )
        .await
        .expect("store unmapped legacy source");
    let found = search_observations(&store, &PolicyTagVisibility::new(vec![]), "uniquequery", 1)
        .await
        .expect("search")
        .items;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].source_id, "src_visible");
}

#[tokio::test]
async fn source_search_includes_a_source_with_an_allowed_tag() {
    use memory_mcp::memory::api::{PolicyTagVisibility, search_observations};
    let db = database().await;
    let store = EpisodeStoreClient::new(db, "tenant");
    store.create_agent_observation("episode:tagged", "src_tagged", json!({
        "episode_id": "episode:tagged", "source_type": "observation", "source_id": "tagged",
        "content": "protectedquery", "t_ingested": "2026-01-01T00:00:00Z", "policy_tags": ["team:blue"]
    })).await.expect("store observation");
    let found = search_observations(
        &store,
        &PolicyTagVisibility::new(vec!["team:blue".into()]),
        "protectedquery",
        1,
    )
    .await
    .expect("search")
    .items;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].source_id, "src_tagged");
}

#[tokio::test]
async fn equal_observations_without_a_retry_key_remain_distinct() {
    use memory_mcp::service::MemoryService;

    let db = database().await;
    let service = MemoryService::new(db.clone(), "tenant".into(), "warn".into(), 50, 100)
        .expect("memory service");
    let first = store_observation(&service, "the same observation")
        .await
        .expect("first");
    let second = store_observation(&service, "the same observation")
        .await
        .expect("second");
    assert_ne!(first.source_id, second.source_id);
    let mappings = db
        .query(
            "SELECT VALUE public_id FROM agent_source_identity ORDER BY public_id",
            None,
            "tenant",
        )
        .await
        .expect("read identities");
    assert_eq!(mappings.as_array().expect("identities").len(), 2);
}

#[tokio::test]
async fn admission_refuses_credential_material_before_persisting() {
    use memory_mcp::service::MemoryService;

    let db = database().await;
    let service = MemoryService::new(db.clone(), "tenant".into(), "warn".into(), 50, 100)
        .expect("memory service");
    let result = store_observation(&service, "source.API_KEY=sensitive-lineage-canary").await;
    assert!(matches!(
        result,
        Err(memory_mcp::MemoryError::Validation(_))
    ));
    let records = db
        .query(
            "SELECT VALUE public_id FROM agent_source_identity",
            None,
            "tenant",
        )
        .await
        .expect("read identities");
    assert_eq!(records, json!([]));
}

#[cfg(feature = "streamable-http")]
#[tokio::test]
async fn http_runtime_admission_commits_source_and_change_event_together() {
    use memory_mcp::http::registry::models::{NamespaceBinding, Tenant, TenantStatus};
    use memory_mcp::http::runtime::storage::TenantRuntime;

    let db = database().await;
    db.query(
        include_str!("../migrations/042_tenant_change_event.surql"),
        None,
        "tenant",
    )
    .await
    .expect("install outbox");
    let tenant = Tenant {
        id: "tenant-id".into(),
        status: TenantStatus::Ready,
        namespace_binding: NamespaceBinding {
            namespace: "tenant".into(),
            database: "tenant".into(),
        },
        plan_version: 1,
        schema_version: 0,
        retry_stage: None,
        provisioning_lease: None,
        created_at: chrono::Utc::now(),
        version: 0,
    };
    let runtime = TenantRuntime::from_bound_client(&tenant, db.clone())
        .await
        .expect("HTTP tenant runtime");
    let service = runtime.mcp_service.service();
    let receipt = store_observation(service.as_ref(), "http original")
        .await
        .expect("admit observation");
    let source = EpisodeStoreClient::new(db.clone(), "tenant")
        .select_agent_observation(&receipt.source_id)
        .await
        .expect("resolve identity")
        .expect("source exists");
    assert_eq!(source["content"], "http original");
    let events = db
        .query(
            "SELECT VALUE change_kind FROM tenant_change_event",
            None,
            "tenant",
        )
        .await
        .expect("read events");
    assert_eq!(events, json!(["episode_created"]));
}

#[tokio::test]
async fn same_key_with_changed_payload_is_rejected() {
    let store = RequestStoreClient::new(database().await, "tenant");
    store
        .reserve_remember("owner", "retry", &json!({"items":[{"content":"one"}]}))
        .await
        .expect("first reservation");
    let result = store
        .reserve_remember("owner", "retry", &json!({"items":[{"content":"two"}]}))
        .await;
    assert!(matches!(result, Err(memory_mcp::MemoryError::Conflict(_))));
}

#[tokio::test]
async fn embedded_assertion_catalog_drift_blocks_admission() {
    let db = database().await;
    let namespace = "tenant";
    let changed = db.query(
        "UPDATE script_migration:⟨067_agent_assertion_identity_surql⟩ SET checksum = 'foreign' RETURN VALUE checksum",
        None, namespace,
    ).await.expect("alter registered assertion migration");
    assert_eq!(changed, serde_json::json!(["foreign"]));

    let error = db
        .apply_migrations(namespace)
        .await
        .expect_err("drift must block admission");
    assert!(
        error
            .to_string()
            .contains("067_agent_assertion_identity.surql")
            && error.to_string().contains("modified"),
        "{error}"
    );
}

#[tokio::test]
async fn source_search_matches_hyphenated_words_against_separate_terms() {
    use memory_mcp::memory::api::{PolicyTagVisibility, search_observations};
    use memory_mcp::service::MemoryService;
    let db = database().await;
    let writer = MemoryService::new(db.clone(), "tenant".into(), "warn".into(), 50, 100)
        .expect("memory service");
    let receipt = store_observation(&writer, "Summer walking instructions for hot days")
        .await
        .expect("admit observation");
    let reader = EpisodeStoreClient::new(db, "tenant");
    let found = search_observations(
        &reader,
        &PolicyTagVisibility::new(vec![]),
        "Summer hot-day walking instructions",
        10,
    )
    .await
    .expect("search sources")
    .items;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].source_id, receipt.source_id);
}

async fn search_notes(notes: &[&str], query: &str, limit: usize) -> Vec<String> {
    use memory_mcp::memory::api::{PolicyTagVisibility, search_observations};
    use memory_mcp::models::TemporalContextQuery;
    let store = EpisodeStoreClient::new(database().await, "tenant");
    for (index, content) in notes.iter().enumerate() {
        let id = format!("episode:note{index}");
        store
            .create_agent_observation(
                &id,
                &format!("src_note{index}"),
                json!({
                    "episode_id": id, "source_type":"observation","source_id":id,
                    "content":content,"t_ingested":"2026-01-01T00:00:00Z","policy_tags":[]
                }),
            )
            .await
            .expect("store source");
    }
    let snapshot = store
        .observation_snapshot(TemporalContextQuery::default())
        .await
        .expect("snapshot");
    search_observations(&snapshot, &PolicyTagVisibility::new(vec![]), query, limit)
        .await
        .expect("search")
        .items
        .into_iter()
        .map(|item| item.content)
        .collect()
}

const WALK_RULE: &str = "Hazel should walk on hot days before sunrise";
const WALK_QUERY: &str = "Hazel current hot-day walking instructions tomorrow";

#[tokio::test]
async fn question_search_matches_the_answer_instead_of_requiring_the_question_word() {
    let answer = "Aster opens at noon.";
    let hits = search_notes(
        &[answer, "When does Juniper open?"],
        "When does Aster open?",
        1,
    )
    .await;
    assert_eq!(hits, [answer]);
}

#[tokio::test]
async fn quantity_question_finds_a_statement_without_its_auxiliary() {
    let note = "Birch packed four crates.";
    let hits = search_notes(
        &[note, "Birch unpacked crates.", "Aster packed four crates."],
        "How many crates did Birch pack?",
        10,
    )
    .await;
    assert_eq!(hits, [note]);
}

#[tokio::test]
async fn russian_quantity_question_preserves_the_named_code() {
    let note = "Проект К-3 получил пять заявок.";
    let hits = search_notes(
        &[note, "Проект К-30 получил шесть заявок."],
        "Сколько заявок получил проект К-3?",
        10,
    )
    .await;
    assert_eq!(hits, [note]);
}

#[tokio::test]
async fn russian_case_question_keeps_the_transfer_code() {
    let answer = "К-8 передали механикам.";
    let hits = search_notes(
        &[answer, "К-80 передали диспетчеру."],
        "Кому передали К-8?",
        1,
    )
    .await;
    assert_eq!(hits, [answer]);
}

#[tokio::test]
async fn russian_case_question_recognizes_the_accusative() {
    let answer = "Назначили вечернюю смену.";
    let hits = search_notes(&[answer, "Отменили смену."], "Какую смену назначили?", 1).await;
    assert_eq!(hits, [answer]);
}

#[tokio::test]
async fn russian_case_question_recognizes_a_location_frame() {
    let answer = "Р-3 проверяют в северном цехе.";
    let hits = search_notes(
        &[answer, "В цехе проверяют Р-30.", "Р-3 проверяют в порту."],
        "В каком цехе проверяют Р-3?",
        1,
    )
    .await;
    assert_eq!(hits, [answer]);
}

#[tokio::test]
async fn russian_case_question_keeps_negation() {
    let answer = "Документы не передали инженеру.";
    let hits = search_notes(
        &[answer, "Документы передали диспетчеру."],
        "Кому не передали документы?",
        1,
    )
    .await;
    assert_eq!(hits, [answer]);
}

#[tokio::test]
async fn russian_case_question_cannot_drop_an_exclusion() {
    let hits = search_notes(
        &["Шлюз открыли после получения допуска."],
        "Без какого допуска открыли шлюз?",
        1,
    )
    .await;
    assert!(hits.is_empty());
}

#[tokio::test]
async fn russian_case_question_requires_a_question_mark() {
    let hits = search_notes(&["Назначили вечернюю смену."], "какую смену назначили", 1).await;
    assert!(hits.is_empty());
}

#[tokio::test]
async fn query_keywords_are_not_rewritten_as_question_grammar() {
    let hits = search_notes(&["Aster crossed the lake"], "lake did Aster cross", 10).await;
    assert!(hits.is_empty());
}

#[tokio::test]
async fn question_search_keeps_the_auxiliary_inside_a_quote() {
    let hits = search_notes(
        &["Aster crossed the lake."],
        "Which \"lake did Aster cross\"?",
        10,
    )
    .await;
    assert!(hits.is_empty());
}

#[tokio::test]
async fn question_search_does_not_remove_a_second_auxiliary() {
    let hits = search_notes(
        &["Aster swam yesterday."],
        "What did Aster do yesterday?",
        10,
    )
    .await;
    assert!(hits.is_empty());
}

#[tokio::test]
async fn repeating_one_word_is_insufficient_for_a_grammar_retry() {
    let hits = search_notes(&["Quartz"], "Which quartz is quartz?", 10).await;
    assert!(hits.is_empty());
}

#[tokio::test]
async fn question_search_cannot_discard_a_negative_condition_on_retry() {
    let hits = search_notes(
        &["Aster crossed the lake."],
        "Which lake did Aster not cross?",
        10,
    )
    .await;
    assert!(hits.is_empty());
}

#[tokio::test]
async fn an_existing_literal_question_match_keeps_priority() {
    let literal = "Which lake did Aster cross?";
    let hits = search_notes(&[literal, "Aster crossed the lake."], literal, 10).await;
    assert_eq!(hits, [literal]);
}

#[tokio::test]
async fn question_search_recovers_an_unbound_profile_without_the_request_preamble() {
    let answer = "Saffron moved to the third floor.";
    let hits = search_notes(&[answer], "What do you know about Saffron?", 1).await;
    assert_eq!(hits, [answer]);
}

#[tokio::test]
async fn question_without_a_topic_does_not_turn_into_a_stopword_search() {
    let hits = search_notes(&["It arrived on Friday."], "What is it?", 1).await;
    assert!(hits.is_empty());
}

#[tokio::test]
async fn question_search_preserves_negation_on_a_long_description() {
    let hits = search_notes(
        &["Saffron supports offline archive export."],
        "What does Saffron not support for offline archive export?",
        1,
    )
    .await;
    assert!(hits.is_empty());
}

#[tokio::test]
async fn question_search_finds_a_note_that_omits_the_article() {
    let answer = "Cedar cabin keys hang in reception.";
    let hits = search_notes(&[answer], "Where are the Cedar cabin keys?", 1).await;
    assert_eq!(hits, [answer]);
}

#[tokio::test]
async fn russian_question_search_keeps_the_literal_identifier() {
    let answer = "Склад В-17 находится в порту.";
    let hits = search_notes(
        &[answer, "Склад В-170 находится на станции."],
        "Где находится склад В-17?",
        1,
    )
    .await;
    assert_eq!(hits, [answer]);
}

#[tokio::test]
async fn descriptive_search_recovers_a_rule_without_query_boilerplate() {
    let hits = search_notes(
        &[
            WALK_RULE,
            "Hazel current walking schedule",
            "Oscar current hot day walking instructions tomorrow",
        ],
        WALK_QUERY,
        10,
    )
    .await;
    assert_eq!(hits, [WALK_RULE]);
}

#[tokio::test]
async fn broad_description_preserves_an_ordinary_match_over_a_weaker_lead() {
    let ordinary = "Juniper greenhouse ventilation summer timing changes in May.";
    let hits = search_notes(
        &["Juniper greenhouse ventilation", ordinary],
        "Juniper greenhouse ventilation summer timing override exceptions weekend",
        10,
    )
    .await;
    assert_eq!(hits, [ordinary]);
}

#[tokio::test]
async fn a_passing_reference_cannot_justify_a_weak_lead() {
    let hits = search_notes(
        &["We checked the greenhouse ventilation before the team meeting and reviewed the minutes of the previous meeting with Juniper."],
        "Juniper greenhouse ventilation summer timing override exceptions weekend",
        10,
    ).await;
    assert!(hits.is_empty());
}

#[tokio::test]
async fn broad_description_rejects_a_lead_with_less_than_a_quarter_of_the_descriptors() {
    let hits = search_notes(
        &["Juniper greenhouse ventilation"],
        "Juniper greenhouse ventilation summer timing override exceptions weekend schedule policy",
        10,
    )
    .await;
    assert!(hits.is_empty());
}

#[tokio::test]
async fn broad_description_does_not_relax_negation_on_an_empty_search() {
    let hits = search_notes(
        &["Juniper greenhouse ventilation"],
        "Juniper greenhouse ventilation summer timing without override exceptions weekend",
        10,
    )
    .await;
    assert!(hits.is_empty());
}

#[tokio::test]
async fn strict_search_keeps_a_focused_record_ahead_of_newer_incidental_mentions() {
    let rule = "Marina access requires a badge.";
    let aside = "We discussed Marina during the planning meeting and agreed that this week the team should also review access to the parking lot.";
    let hits = search_notes(&[rule, aside], "Marina access", 1).await;
    assert_eq!(hits, [rule]);
}

#[tokio::test]
async fn numeric_near_match_in_an_opening_does_not_promote_a_late_mention() {
    let rule = "Orchid humidity is 45%.";
    let aside = "Orchid humidity sensor 45 is scheduled for replacement along with other equipment listed in the maintenance log. The current reading is 45%.";
    let hits = search_notes(&[rule, aside], "Orchid humidity 45%", 1).await;
    assert_eq!(hits, [rule]);
}

#[tokio::test]
async fn strict_search_keeps_the_latest_update_for_equally_focused_sources() {
    let update = "The new rule for Marina access requires a photo ID.";
    let hits = search_notes(
        &["Marina access requires a badge.", update],
        "Marina access",
        1,
    )
    .await;
    assert_eq!(hits, [update]);
}

#[tokio::test]
async fn single_word_search_keeps_the_latest_mention() {
    let latest = "We recorded a final correction after the safety team returned from the docks and shared its recommendation for Marina.";
    let hits = search_notes(&["Marina is open.", latest], "Marina", 1).await;
    assert_eq!(hits, [latest]);
}

#[tokio::test]
async fn strict_source_hits_exclude_partial_hits() {
    let hits = search_notes(
        &[
            "Atlas deployment checklist guidance",
            "Atlas deployment checklist",
        ],
        "Atlas deployment checklist guidance",
        10,
    )
    .await;
    assert_eq!(hits, ["Atlas deployment checklist guidance"]);
}

#[tokio::test]
async fn partial_search_orders_by_term_coverage_before_limiting() {
    let hits = search_notes(
        &[
            "Atlas deployment checklist rollback recovery",
            "Atlas deployment checklist rollback",
        ],
        "Atlas deployment checklist rollback recovery notes",
        1,
    )
    .await;
    assert_eq!(hits, ["Atlas deployment checklist rollback recovery"]);
}

#[tokio::test]
async fn every_pair_of_four_descriptors_can_recover_an_observation() {
    let pairs = [
        "Aster birch cedar",
        "Aster birch pine",
        "Aster birch willow",
        "Aster cedar pine",
        "Aster cedar willow",
        "Aster pine willow",
    ];
    let mut notes = pairs.to_vec();
    notes.extend(["Aster birch birch", "Maple cedar pine willow"]);
    let mut hits = search_notes(&notes, "Aster birch cedar pine willow", 10).await;
    hits.sort();
    assert_eq!(hits, pairs);
}

#[tokio::test]
async fn unindexed_description_finds_a_partial_match_without_losing_the_code() {
    let note =
        "Linden C-71 inspection station pump relay valve pressure filter outlet circuit wiring.";
    let hits = search_notes(
        &[note, "Linden C-72 inspection station pump relay valve pressure filter outlet circuit wiring."],
        "Linden C-71 inspection station pump relay valve pressure filter outlet circuit wiring \
         panel engine storage cooling drain gasket service",
        1,
    )
    .await;

    assert_eq!(hits, [note]);
}

#[tokio::test]
async fn long_descriptions_keep_a_terminal_pair_of_inflected_words_and_the_code() {
    let note = "Lotus inspected batteries K-6.";
    let hits = search_notes(
        &[
            note,
            "Lotus inspected batteries K-60.",
            "Lotus batteries K-6.",
        ],
        "Lotus record report tools route inspect battery K-6",
        10,
    )
    .await;
    assert_eq!(hits, [note]);
}

#[tokio::test]
async fn russian_descriptions_match_inflections_without_relaxing_the_code() {
    let note = "Лотос проверка датчиков K-6.";
    let hits = search_notes(
        &[note, "Лотос проверка датчиков K-60.", "Лотос датчики K-6."],
        "Лотос журнал проект запас маршрут проверки датчик K-6",
        10,
    )
    .await;
    assert_eq!(hits, [note]);
}

#[tokio::test]
async fn russian_noun_root_keeps_its_soft_sign_and_all_other_constraints() {
    let note = "Заметки об альбоме отмечены R-8";
    let hits = search_notes(
        &[
            note,
            "Заметки об альбоме отмечены R-80",
            "Запись об альбоме R-8",
        ],
        "заметка альбом R-8",
        10,
    )
    .await;
    assert_eq!(hits, [note]);
}

#[tokio::test]
async fn russian_oblique_form_finds_the_whole_noun_without_losing_a_code() {
    let note = "Заметка «Альбом» R-8.";
    let hits = search_notes(
        &[
            note,
            "Заметка «Альбом» R-80.",
            "Заметка Альба R-8.",
            "Заметка Альба фотоальбом R-8.",
        ],
        "заметка альбоме R-8",
        1,
    )
    .await;
    assert_eq!(hits, [note]);
}

#[tokio::test]
async fn russian_adjective_cannot_win_by_stemming_a_noun_twice() {
    let hits = search_notes(&["Широкий стол", "Столовый сервиз"], "стол", 10).await;
    assert_eq!(hits, ["Широкий стол"]);
}

#[tokio::test]
async fn partial_search_preserves_explicit_numbers() {
    let hits = search_notes(
        &["Atlas deployment checklist for 2024"],
        "Atlas deployment checklist for 2025",
        10,
    )
    .await;
    assert!(hits.is_empty());
}

#[tokio::test]
async fn strict_search_matches_whole_numbers_before_applying_the_limit() {
    let matching = "Kiln batch 7, fired.";
    let hits = search_notes(
        &[
            matching,
            "Kiln batch -7 fired",
            "Kiln batch 7.1 fired",
            "Kiln batch 7-9 fired",
            "Kiln batch A7 fired",
            "Kiln batch 7% fired",
        ],
        "Kiln batch 7",
        1,
    )
    .await;
    assert_eq!(hits, [matching]);
}

#[tokio::test]
async fn strict_search_keeps_a_sign_with_its_number() {
    let matching = "Freezer temperature (-7).";
    let hits = search_notes(
        &[
            matching,
            "Freezer temperature 7-9",
            "Freezer temperature -7.5",
        ],
        "Freezer temperature -7",
        10,
    )
    .await;
    assert_eq!(hits, [matching]);
}

#[tokio::test]
async fn strict_search_keeps_letters_with_their_number() {
    let matching = "Inspect chamber A7.";
    let hits = search_notes(
        &[
            matching,
            "Inspect a chamber in bay 7",
            "Inspect chamber A-7",
        ],
        "chamber a7",
        10,
    )
    .await;
    assert_eq!(hits, [matching]);
}

#[tokio::test]
async fn strict_search_recognizes_standalone_values_in_quoted_prose() {
    let matching = "Guide uses `section 24 of volume 2050`.";
    let hits = search_notes(
        &[matching, "Guide uses section 24b of volume 2050"],
        "section 24 volume 2050",
        10,
    )
    .await;
    assert_eq!(hits, [matching]);
}

#[tokio::test]
async fn descriptive_search_keeps_signed_decimals_and_hyphenated_codes() {
    let source = "Chamber AB-17 pressure -2.5 stable";
    let hits = search_notes(
        &[
            source,
            "Chamber AB-17 pressure 2.5 stable",
            "Chamber AB-17 pressure -2.55 stable",
            "Chamber XY-17 pressure -2.5 stable",
            "Chamber AB-17 -2.5 pressure",
        ],
        "Chamber AB-17 pressure -2.5 stable yesterday",
        10,
    )
    .await;
    assert_eq!(hits, [source]);
}

#[tokio::test]
async fn descriptive_search_keeps_all_numbers_while_recovering_missing_words() {
    let matching = "Kiln 7 batch 12 firing cycle";
    let hits = search_notes(
        &[
            matching,
            "Kiln 8 batch 12 firing cycle",
            "Kiln 7 batch 13 firing cycle",
            "Kiln 17 batch 12 firing cycle",
            "Kiln 7 batch -12 firing cycle",
            "Kiln 7 batch 12.5 firing cycle",
            "Kiln 7 batch A12 firing cycle",
            "Kiln 7 batch firing cycle",
            "Oven 7 batch 12 firing cycle notes",
        ],
        "Kiln 7 batch 12 firing cycle notes",
        10,
    )
    .await;
    assert_eq!(hits, [matching]);
}

#[tokio::test]
async fn numbers_do_not_count_towards_descriptor_coverage() {
    let hits = search_notes(
        &["Kiln 7 batch 12"],
        "Kiln 7 batch 12 firing cycle notes",
        10,
    )
    .await;
    assert!(hits.is_empty());
}

#[tokio::test]
async fn a_numeric_reference_is_not_a_relaxable_descriptor() {
    let hits = search_notes(
        &[
            "Kiln A13 batch firing cycle",
            "Kiln A 12 batch firing cycle",
        ],
        "Kiln A12 batch firing cycle notes",
        10,
    )
    .await;
    assert!(hits.is_empty());
}

#[tokio::test]
async fn descriptive_search_requires_the_exact_mixed_identifier() {
    let matching = "Kiln A12 batch firing cycle";
    let hits = search_notes(
        &[
            matching,
            "Kiln A12B batch firing cycle",
            "Kiln A 12 batch firing cycle",
        ],
        "Kiln A12 batch firing cycle notes",
        10,
    )
    .await;
    assert_eq!(hits, [matching]);
}

#[tokio::test]
async fn partial_search_never_relaxes_negation() {
    let hits = search_notes(
        &["Atlas deployment allowed today"],
        "Atlas deployment not allowed today",
        10,
    )
    .await;
    assert!(hits.is_empty());
}

#[tokio::test]
async fn descriptive_search_does_not_count_the_topic_twice() {
    let hits = search_notes(&["Atlas deployment"], "Atlas Atlas deployment missing", 10).await;
    assert!(hits.is_empty());
}

#[tokio::test]
async fn descriptive_search_does_not_count_an_inflection_of_the_topic_as_a_descriptor() {
    let hits = search_notes(
        &["Sailing course", "Sailing course fees"],
        "Sailing sail course fees schedule",
        10,
    )
    .await;
    assert_eq!(hits, ["Sailing course fees"]);
}

#[tokio::test]
async fn descriptive_search_filters_restricted_matches_before_ranking() {
    use memory_mcp::memory::api::{PolicyTagVisibility, search_observations};
    let store = EpisodeStoreClient::new(database().await, "tenant");
    for (name, content, tags) in [
        (
            "hidden",
            "Atlas deployment checklist rollback recovery",
            json!(["private"]),
        ),
        ("visible", "Atlas deployment checklist rollback", json!([])),
    ] {
        let id = format!("episode:{name}");
        store
            .create_agent_observation(
                &id,
                &format!("src_{name}"),
                json!({
                    "episode_id":id,"source_id":id,"source_type":"observation","content":content,
                    "t_ingested":"2026-01-01T00:00:00Z","policy_tags":tags
                }),
            )
            .await
            .expect("store source");
    }
    let hits = search_observations(
        &store,
        &PolicyTagVisibility::new(vec![]),
        "Atlas deployment checklist rollback recovery notes",
        1,
    )
    .await
    .expect("search");
    assert_eq!(hits.items.len(), 1);
    assert_eq!(hits.items[0].source_id, "src_visible");
}

#[tokio::test]
async fn partial_search_counts_distinct_stems_even_when_only_late_terms_match() {
    let hits = search_notes(
        &["Atlas walk", "Atlas backup restore"],
        "Atlas walk walking backup restore",
        10,
    )
    .await;
    assert_eq!(hits, ["Atlas backup restore"]);
}

#[tokio::test]
async fn repeated_inflections_cannot_supply_a_second_descriptor() {
    let hits = search_notes(
        &["Beacon run running runs run running"],
        "Beacon running permit schedule",
        10,
    )
    .await;
    assert!(hits.is_empty());
}

#[tokio::test]
async fn partial_search_prefers_focused_notes_at_equal_coverage_before_limit() {
    let hits = search_notes(
        &[
            "Atlas unrelated meeting notes including backup and restore plus hiring updates",
            "Atlas backup restore",
        ],
        "Atlas backup restore instructions",
        1,
    )
    .await;
    assert_eq!(hits, ["Atlas backup restore"]);
}

#[tokio::test]
async fn partial_search_prefers_an_early_topic_over_a_shorter_aside() {
    let focused = "Atlas backup restore policy for the operations team during the upcoming regional outage and the next maintenance window";
    let hits = search_notes(
        &["One two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen Atlas backup restore", focused],
        "Atlas backup restore instructions",
        1,
    ).await;
    assert_eq!(hits, [focused]);
}

#[tokio::test]
async fn partial_search_keeps_late_terms_beyond_the_index_expansion_bound() {
    let hits = search_notes(
        &["Atlas release rollback upgrade outage recovery"],
        "Atlas deployment checklist notes planning release rollback upgrade outage recovery",
        1,
    )
    .await;
    assert_eq!(hits, ["Atlas release rollback upgrade outage recovery"]);
}

#[tokio::test]
async fn question_punctuation_does_not_turn_a_number_into_a_different_search() {
    let source = "Latitude station 7";
    let hits = search_notes(
        &[source, "Latitude station 17?", "Latitude station 7.5?"],
        "Latitude station 7?",
        10,
    )
    .await;
    assert_eq!(hits, [source]);
}

#[tokio::test]
async fn sentence_endings_after_units_do_not_hide_the_exact_value() {
    let source = "Latitude humidity 45%.";
    let hits = search_notes(
        &[source, "Latitude humidity 45.", "Latitude humidity 45.5%"],
        "Latitude humidity 45%",
        10,
    )
    .await;
    assert_eq!(hits, [source]);
}

#[tokio::test]
async fn nonbreaking_hyphens_separate_words_but_stay_literal_inside_codes() {
    let source = "Alpine high voltage check HX-17";
    let hits = search_notes(
        &[
            source,
            "Alpine high voltage check HX‑17",
            "Alpine high voltage check HX 17",
        ],
        "Alpine high‑voltage check HX-17",
        10,
    )
    .await;
    assert_eq!(hits, [source]);
}

#[tokio::test]
async fn nonbreaking_hyphens_do_not_disable_descriptive_search() {
    let source = "Alpine high voltage check";
    let hits = search_notes(&[source], "Alpine high‑voltage check instructions", 10).await;
    assert_eq!(hits, [source]);
}

#[tokio::test]
async fn quoted_numeric_tokens_cannot_enable_descriptive_relaxation() {
    let hits = search_notes(
        &["Workshop bay 17 light circuit"],
        r#"Workshop bay "17" light circuit outage"#,
        10,
    )
    .await;
    assert!(hits.is_empty());
}

#[tokio::test]
async fn punctuation_alone_does_not_open_an_unfiltered_search() {
    let hits = search_notes(&["Workshop bay 17 light circuit"], "?!", 10).await;
    assert!(hits.is_empty());
}
