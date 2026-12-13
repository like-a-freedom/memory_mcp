use memory_mcp::memory::api::{
    IdentityAssertion, PolicyTagVisibility, RememberAuthority, RememberBatch, RememberItem,
    remember_batch, search_observations,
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
        hits.iter().map(|hit| &hit.source_id).collect::<Vec<_>>(),
        vec![&solar]
    );
    assert_eq!(hits[0].bindings.len(), 1);
    assert_eq!(hits[0].bindings[0].source_id, binding);
    assert_eq!(hits[0].bindings[0].aliases, ["Observer 47"]);
    assert_eq!(
        db.query("SELECT VALUE id FROM fact", None, "tenant")
            .await
            .expect("facts"),
        json!([])
    );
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
    assert!(
        matches!(results.as_slice(), [Rejected(reason),Stored(_)] if reason.field.as_deref() == Some("identity"))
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
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].source_id, solar);
    assert_eq!(hits[0].bindings[0].source_id, binding);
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
    assert!(hits.is_empty(), "{hits:?}");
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
    assert!(hits.is_empty(), "{hits:?}");
}
