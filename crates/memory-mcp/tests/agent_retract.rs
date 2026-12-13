use memory_mcp::memory::api::{
    IdentityAssertion, PolicyTagVisibility, RememberAuthority, RememberBatch, RememberItem,
    SubjectMatch, remember_batch, search_observations,
};
use memory_mcp::memory::episode_store::AgentItemOutcome::Stored;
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
        SurrealDbClient::connect_in_memory("agent_retract", "tenant", "warn")
            .await
            .expect("open"),
    );
    db.apply_migrations("tenant").await.expect("migrate");
    let service =
        MemoryService::new(db.clone(), "tenant".into(), "warn".into(), 50, 100).expect("service");
    (db, service)
}

use memory_mcp::memory::api::{RetractAuthority, RetractOutcome::*, recall_observation, retract};

#[async_trait::async_trait]
impl RetractAuthority for Local {
    async fn withdrawal_tags(&self) -> Result<Vec<String>, memory_mcp::MemoryError> {
        Ok(vec![])
    }
}

async fn roster(service: &MemoryService) -> (String, String) {
    let receipts = remember_batch(
        service,
        &Local,
        &RememberBatch {
            items: vec![
                RememberItem {
                    identity: Some(IdentityAssertion {
                        name: "Mara Hale".into(),
                        aliases: vec!["Observer 47".into()],
                    }),
                    .."Roster confirmed".into()
                },
                "Mara Hale tracks solar power".into(),
            ],
            idempotency_key: None,
        },
    )
    .await
    .expect("remember");
    let [Stored(binding), Stored(witness)] = receipts.as_slice() else {
        panic!("expected two sources")
    };
    (binding.clone(), witness.clone())
}

#[tokio::test]
async fn withdrawn_binding_no_longer_resolves_but_the_witness_survives() {
    let (db, service) = setup().await;
    let (id, witness) = roster(&service).await;
    let store = EpisodeStoreClient::new(db, "tenant");
    let policy = PolicyTagVisibility::new(vec![]);
    let results = retract(
        &store,
        &Local,
        &[id.clone(), "src_foreign".into(), id.clone()],
        "mistaken identity",
    )
    .await
    .expect("withdraw");
    assert_eq!(results, [Retracted, Unavailable, AlreadyRetracted]);
    assert!(
        recall_observation(&store, &policy, &id)
            .await
            .expect("read")
            .is_none()
    );
    let hits = search_observations(&store, &policy, "Observer 47 solar power", 10)
        .await
        .expect("search");
    assert!(matches!(hits.subject, SubjectMatch::Unbound));
    assert!(hits.items.is_empty());
    assert!(
        recall_observation(&store, &policy, &witness)
            .await
            .expect("independent")
            .is_some()
    );
}

#[tokio::test]
async fn replay_preserves_the_first_reason_and_revision() {
    let (db, service) = setup().await;
    let (id, _) = roster(&service).await;
    let store = EpisodeStoreClient::new(db.clone(), "tenant");
    let ids = [id];
    retract(&store, &Local, &ids, "first")
        .await
        .expect("withdraw");
    assert_eq!(
        retract(&store, &Local, &ids, "replacement")
            .await
            .expect("retry"),
        [AlreadyRetracted]
    );
    assert_eq!(db.query("SELECT VALUE withdrawal_reason FROM agent_source_identity WHERE withdrawal_revision IS NOT NONE AND withdrawn_at IS NOT NONE",None,"tenant").await.expect("reason"),json!(["first"]));
    assert_eq!(db.query("SELECT VALUE revision FROM knowledge_revision WHERE operation_kind = 'source_withdrawn'",None,"tenant").await.expect("revision"),json!([3]));
}

#[tokio::test]
async fn concurrent_withdrawals_have_one_winner() {
    let (db, service) = setup().await;
    let (id, _) = roster(&service).await;
    let store = EpisodeStoreClient::new(db.clone(), "tenant");
    let ids = [id];
    let (left, right) = tokio::join!(
        retract(&store, &Local, &ids, "left"),
        retract(&store, &Local, &ids, "right")
    );
    let reason = match (
        left.expect("left").as_slice(),
        right.expect("right").as_slice(),
    ) {
        ([Retracted], [AlreadyRetracted]) => "left",
        ([AlreadyRetracted], [Retracted]) => "right",
        other => panic!("expected one winner {other:?}"),
    };
    assert_eq!(db.query("SELECT VALUE withdrawal_reason FROM agent_source_identity WHERE withdrawal_revision IS NOT NONE",None,"tenant").await.expect("audit"),json!([reason]));
}

#[tokio::test]
async fn restricted_withdrawal_is_indistinguishable_from_missing() {
    let (db, service) = setup().await;
    let (id, _) = roster(&service).await;
    db.query(
        "UPDATE episode SET policy_tags = ['private']",
        None,
        "tenant",
    )
    .await
    .expect("restrict");
    let store = EpisodeStoreClient::new(db.clone(), "tenant");
    assert_eq!(
        retract(&store, &Local, &[id, "src_missing".into()], "test")
            .await
            .expect("hidden"),
        [Unavailable, Unavailable]
    );
    assert_eq!(db.query("SELECT VALUE revision FROM knowledge_revision WHERE operation_kind = 'source_withdrawn'",None,"tenant").await.expect("audit"),json!([]));
}

#[tokio::test]
async fn interrupted_withdrawal_rolls_back_only_the_failed_target() {
    let (db, service) = setup().await;
    let (id, other) = roster(&service).await;
    let store = EpisodeStoreClient::new(db.clone(), "tenant");
    db.query("UPDATE type::record('event_projection_job',$job) SET refuse = true;
              DEFINE FIELD OVERWRITE status ON event_projection_job TYPE string ASSERT $value != 'withdrawn' OR refuse IS NONE",
             Some(json!({"job":format!("remember:v1:{other}")})),"tenant").await.expect("inject failure at second job");
    let ids = [id, other];
    retract(&store, &Local, &ids, "first")
        .await
        .expect_err("second publication fence must fail");
    assert_eq!(db.query("SELECT VALUE revision FROM knowledge_revision WHERE operation_kind = 'source_withdrawn'",None,"tenant").await.expect("committed prefix"),json!([3]));
    db.query(
        "DEFINE FIELD OVERWRITE status ON event_projection_job TYPE string",
        None,
        "tenant",
    )
    .await
    .expect("restore");
    assert_eq!(
        retract(&store, &Local, &ids, "retry")
            .await
            .expect("resume"),
        [AlreadyRetracted, Retracted]
    );
    assert_eq!(db.query("SELECT VALUE withdrawal_reason FROM agent_source_identity ORDER BY withdrawal_revision",None,"tenant").await.expect("reasons"),json!(["first","retry"]));
}

#[tokio::test]
async fn withdrawn_source_is_absent_from_literal_search() {
    let (db, service) = setup().await;
    let (_, id) = roster(&service).await;
    let store = EpisodeStoreClient::new(db, "tenant");
    retract(&store, &Local, &[id], "error")
        .await
        .expect("withdraw");
    let hits = search_observations(&store, &PolicyTagVisibility::new(vec![]), "solar power", 1)
        .await
        .expect("search");
    assert!(hits.items.is_empty());
}

#[tokio::test]
async fn withdrawn_source_cannot_be_a_new_basis() {
    use memory_mcp::memory::episode_store::AgentItemOutcome::Rejected;
    let (db, service) = setup().await;
    let (_, id) = roster(&service).await;
    let store = EpisodeStoreClient::new(db, "tenant");
    retract(&store, &Local, std::slice::from_ref(&id), "error")
        .await
        .expect("withdraw");
    let results = remember_batch(
        &service,
        &Local,
        &RememberBatch {
            items: vec![RememberItem {
                based_on: Some(vec![id]),
                .."derived".into()
            }],
            idempotency_key: None,
        },
    )
    .await
    .expect("batch");
    assert!(
        matches!(results.as_slice(),[Rejected(reason)] if reason.field.as_deref()==Some("based_on"))
    );
}
