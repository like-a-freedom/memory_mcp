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
    std::assert_matches!(hits.subject, SubjectMatch::Unbound);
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
    db.query("LET $episode = (SELECT VALUE episode_id FROM agent_source_identity WHERE public_id=$public)[0];
              CREATE type::record('event_projection_job',$job) SET job_id=$job,episode_id=$episode,processing_version=1,status='pending',origin_kind='unknown',created_at='2026-01-01T00:00:00Z',refuse=true;
              DEFINE FIELD OVERWRITE status ON event_projection_job TYPE string ASSERT $value != 'withdrawn' OR refuse IS NONE",
             Some(json!({"job":format!("remember:v1:{other}"),"public":other})),"tenant").await.expect("inject failure at second job");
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
    std::assert_matches!(
        results.as_slice(),[Rejected(reason)] if reason.field.as_deref()==Some("based_on")
    );
}

mod common;

#[path = "common/budget_claim.rs"]
mod claim_fixture;
use claim_fixture::budget_claim;

struct Connector(&'static str);

#[async_trait::async_trait]
impl RememberAuthority for Connector {
    fn owner(&self) -> &str {
        "connector"
    }
    fn reference_tags(&self) -> Option<&[String]> {
        Some(&[])
    }
    fn correction_lineage(&self) -> Option<&str> {
        Some(self.0)
    }
    async fn authorize(&self) -> Result<(), memory_mcp::MemoryError> {
        Ok(())
    }
}

fn correction(claim: &str) -> RememberItem {
    RememberItem {
        corrects: Some(claim.into()),
        source_ref: Some("fs:budget".into()),
        origin: Some("user_statement".into()),
        .."subject: Atlas; dimension: budget; value: 30".into()
    }
}

#[tokio::test]
async fn targeted_correction_cannot_borrow_authority_from_agent_metadata() {
    use memory_mcp::memory::episode_store::AgentItemOutcome::Rejected;
    let (db, service, claim) = budget_claim().await;
    let results = remember_batch(
        &service,
        &Local,
        &RememberBatch {
            items: vec![correction(&claim), correction("claim_foreign")],
            idempotency_key: None,
        },
    )
    .await
    .expect("batch");
    std::assert_matches!(
        results.as_slice(),[Rejected(a),Rejected(b)] if a==b && a.field.as_deref()==Some("corrects")
    );
    assert_eq!(
        db.query("SELECT VALUE episode_id FROM episode", None, "org")
            .await
            .expect("episodes"),
        json!(["episode:budget"])
    );
}

#[tokio::test]
async fn targeted_correction_rejects_another_lineage() {
    use memory_mcp::memory::episode_store::AgentItemOutcome::Rejected;
    let (db, service, claim) = budget_claim().await;
    let results = remember_batch(
        &service,
        &Connector("fs:other"),
        &RememberBatch {
            items: vec![correction(&claim), correction("claim_foreign")],
            idempotency_key: None,
        },
    )
    .await
    .expect("batch");
    std::assert_matches!(
        results.as_slice(),[Rejected(a),Rejected(b)] if a==b && a.field.as_deref()==Some("corrects")
    );
    assert_eq!(
        db.query("SELECT VALUE episode_id FROM episode", None, "org")
            .await
            .expect("episodes"),
        json!(["episode:budget"])
    );
}

#[tokio::test]
async fn targeted_correction_rejects_wrong_slot_dates_and_ambiguous_values() {
    use memory_mcp::memory::episode_store::AgentItemOutcome::Rejected;
    let (db, service, claim) = budget_claim().await;
    let results = remember_batch(
        &service,
        &Connector("fs:budget"),
        &RememberBatch {
            items: vec![
                RememberItem {
                    content: "subject: Atlas; dimension: location; value: Paris".into(),
                    ..correction(&claim)
                },
                RememberItem {
                    content: "subject: Orion; dimension: budget; value: 40".into(),
                    ..correction(&claim)
                },
                RememberItem {
                    valid_from: Some("2026-03-01T00:00:00Z".into()),
                    ..correction(&claim)
                },
                RememberItem {
                    content: "subject: Atlas; dimension: budget; value: 30; value: 50".into(),
                    ..correction(&claim)
                },
            ],
            idempotency_key: None,
        },
    )
    .await
    .expect("batch");
    std::assert_matches!(
        results.as_slice(),[Rejected(a),Rejected(b),Rejected(c),Rejected(d)] if a==b && b==c && c==d && a.field.as_deref()==Some("corrects")
    );
    assert_eq!(
        db.query("SELECT VALUE episode_id FROM episode", None, "org")
            .await
            .expect("episodes"),
        json!(["episode:budget"])
    );
}

#[tokio::test]
async fn targeted_correction_closes_knowledge_once_without_changing_world_time() {
    let (db, service, claim) = budget_claim().await;
    let command = RememberBatch {
        items: vec![correction(&claim)],
        idempotency_key: Some("fix".into()),
    };
    let results = remember_batch(&service, &Connector("fs:budget"), &command)
        .await
        .expect("batch");
    let [Stored(id)] = results.as_slice() else {
        panic!("expected correction {results:?}")
    };
    let state=db.query("SELECT corrected_by, closed_revision, known_revision, valid_from, valid_to IS NONE AS unbounded, t_invalid_ingested IS NOT NONE AS closed FROM claim",None,"org").await.expect("claim");
    assert_eq!(state[0]["corrected_by"], id.as_str());
    assert_eq!(state[0]["valid_from"], "2026-02-01T00:00:00Z");
    assert_eq!(state[0]["unbounded"], true);
    assert_eq!(state[0]["closed"], true);
    assert!(
        state[0]["closed_revision"].as_i64().unwrap()
            > state[0]["known_revision"].as_i64().unwrap()
    );
    assert_eq!(
        db.query(
            "SELECT VALUE known_revision FROM episode WHERE source_type='observation'",
            None,
            "org"
        )
        .await
        .expect("revision"),
        json!([state[0]["closed_revision"]])
    );
    assert_eq!(
        remember_batch(&service, &Connector("fs:budget"), &command)
            .await
            .expect("replay"),
        results
    );
}

#[tokio::test]
async fn correction_rechecks_fact_policy_after_projection() {
    use memory_mcp::memory::episode_store::AgentItemOutcome::Rejected;
    let (db, service, claim) = budget_claim().await;
    db.query("UPDATE fact SET policy_tags = ['finance']", None, "org")
        .await
        .expect("restrict fact only");
    let results = remember_batch(
        &service,
        &Connector("fs:budget"),
        &RememberBatch {
            items: vec![correction(&claim)],
            idempotency_key: None,
        },
    )
    .await
    .expect("batch");
    std::assert_matches!(results.as_slice(),[Rejected(e)] if e.field.as_deref()==Some("corrects"));
    assert_eq!(
        db.query("SELECT VALUE episode_id FROM episode", None, "org")
            .await
            .expect("episodes"),
        json!(["episode:budget"])
    );
}

#[tokio::test]
async fn correction_rollback_leaves_an_open_claim_and_no_receipt() {
    let (db, service, claim) = budget_claim().await;
    let command = RememberBatch {
        items: vec![correction(&claim)],
        idempotency_key: Some("retry".into()),
    };
    db.query("DEFINE FIELD OVERWRITE source_id ON agent_request_item TYPE option<string> ASSERT $value IS NONE",None,"org").await.expect("inject receipt failure");
    remember_batch(&service, &Connector("fs:budget"), &command)
        .await
        .expect_err("rollback");
    assert_eq!(db.query("SELECT VALUE claim_id FROM claim WHERE closed_revision IS NOT NONE OR corrected_by IS NOT NONE OR t_invalid_ingested IS NOT NONE",None,"org").await.expect("closure"),json!([]));
    assert_eq!(
        db.query("SELECT VALUE episode_id FROM episode", None, "org")
            .await
            .expect("episodes"),
        json!(["episode:budget"])
    );
    assert_eq!(
        db.query("SELECT VALUE id FROM agent_request_item", None, "org")
            .await
            .expect("receipt"),
        json!([])
    );
    db.query(
        "DEFINE FIELD OVERWRITE source_id ON agent_request_item TYPE option<string>",
        None,
        "org",
    )
    .await
    .expect("restore");
    std::assert_matches!(
        remember_batch(&service, &Connector("fs:budget"), &command)
            .await
            .expect("retry")
            .as_slice(),
        [Stored(_)]
    );
}

#[tokio::test]
async fn correction_rejects_multiple_projections_without_choosing_one() {
    use memory_mcp::memory::episode_store::AgentItemOutcome::Rejected;
    let (db, service, claim) = budget_claim().await;
    db.query(
        "CREATE agent_assertion_projection SET public_id = $id, claim_id = 'claim:unresolved'",
        Some(json!({"id":claim})),
        "org",
    )
    .await
    .expect("second mapping");
    let results = remember_batch(
        &service,
        &Connector("fs:budget"),
        &RememberBatch {
            items: vec![correction(&claim)],
            idempotency_key: None,
        },
    )
    .await
    .expect("batch");
    std::assert_matches!(results.as_slice(),[Rejected(e)] if e.field.as_deref()==Some("corrects"));
    assert_eq!(
        db.query("SELECT VALUE episode_id FROM episode", None, "org")
            .await
            .expect("episodes"),
        json!(["episode:budget"])
    );
}

#[tokio::test]
async fn correction_upgrade_preserves_a_projected_claim() {
    let (db, _, _) = budget_claim().await;
    db.query(
        "REMOVE FIELD corrected_by ON claim; DELETE script_migration:⟨072_claim_correction_surql⟩",
        None,
        "org",
    )
    .await
    .expect("prior schema");
    let before = db
        .query("SELECT * FROM claim", None, "org")
        .await
        .expect("old claims");
    db.apply_migrations("org").await.expect("upgrade");
    assert_eq!(
        db.query("SELECT * FROM claim", None, "org")
            .await
            .expect("new claims"),
        before
    );
}

#[tokio::test]
async fn competing_targeted_corrections_commit_one_replacement() {
    use memory_mcp::memory::episode_store::AgentItemOutcome::Rejected;
    let (db, service, claim) = budget_claim().await;
    let first = RememberBatch {
        items: vec![correction(&claim)],
        idempotency_key: Some("first".into()),
    };
    let second = RememberBatch {
        items: vec![RememberItem {
            content: "subject: Atlas; dimension: budget; value: 40".into(),
            ..correction(&claim)
        }],
        idempotency_key: Some("second".into()),
    };
    let authority = Connector("fs:budget");
    let (a, b) = tokio::join!(
        remember_batch(&service, &authority, &first),
        remember_batch(&service, &authority, &second)
    );
    let (a, b) = (a.expect("first"), b.expect("second"));
    std::assert_matches!(
        (a.as_slice(),b.as_slice()),([Stored(_)],[Rejected(e)])|([Rejected(e)],[Stored(_)]) if e.field.as_deref()==Some("corrects")
    );
    assert_eq!(
        db.query(
            "SELECT VALUE source_type FROM episode WHERE source_type='observation'",
            None,
            "org"
        )
        .await
        .expect("sources"),
        json!(["observation"])
    );
    assert_eq!(
        remember_batch(&service, &authority, &first)
            .await
            .expect("retry first"),
        a
    );
    assert_eq!(
        remember_batch(&service, &authority, &second)
            .await
            .expect("retry second"),
        b
    );
}

#[tokio::test]
async fn correction_replay_cannot_disclose_a_restricted_receipt() {
    use memory_mcp::memory::episode_store::AgentItemOutcome::Rejected;
    let (db, service, claim) = budget_claim().await;
    let command = RememberBatch {
        items: vec![correction(&claim)],
        idempotency_key: Some("protected".into()),
    };
    let auth = Connector("fs:budget");
    let stored = remember_batch(&service, &auth, &command)
        .await
        .expect("admit");
    std::assert_matches!(stored.as_slice(), [Stored(_)]);
    db.query("UPDATE fact SET policy_tags = ['finance']", None, "org")
        .await
        .expect("restrict fact");
    let replay = remember_batch(&service, &auth, &command)
        .await
        .expect("replay");
    std::assert_matches!(replay.as_slice(),[Rejected(e)] if e.field.as_deref()==Some("corrects"));
    db.query("UPDATE fact SET policy_tags = []", None, "org")
        .await
        .expect("restore");
    assert_eq!(
        remember_batch(&service, &auth, &command)
            .await
            .expect("restored replay"),
        stored
    );
}

#[tokio::test]
async fn claim_withdrawal_preserves_first_reason_and_blocks_raw_fallback() {
    let (db, service, claim) = budget_claim().await;
    db.query(
        "CREATE agent_source_identity SET public_id='src_budget',episode_id='episode:budget'",
        None,
        "org",
    )
    .await
    .expect("map original");
    let store = EpisodeStoreClient::new(db.clone(), "org");
    let policy = PolicyTagVisibility::new(vec![]);
    assert!(
        recall_observation(&store, &policy, "src_budget")
            .await
            .expect("before")
            .is_some()
    );
    let ids = [claim.clone(), "claim_foreign".into(), claim.clone()];
    assert_eq!(
        retract(&store, &Local, &ids, "first")
            .await
            .expect("withdraw"),
        [Retracted, Unavailable, AlreadyRetracted]
    );
    assert_eq!(
        retract(&store, &Local, &ids[..1], "changed")
            .await
            .expect("replay"),
        [AlreadyRetracted]
    );
    assert_eq!(db.query("SELECT VALUE reason FROM agent_claim_withdrawal WHERE withdrawn_at IS NOT NONE AND revision IS NOT NONE",None,"org").await.expect("audit"),json!(["first"]));
    assert!(
        recall_observation(&store, &policy, "src_budget")
            .await
            .expect("withheld")
            .is_none()
    );
    assert!(
        search_observations(&store, &policy, "budget", 5)
            .await
            .expect("search")
            .items
            .is_empty()
    );
    let results = remember_batch(
        &service,
        &Connector("fs:budget"),
        &RememberBatch {
            items: vec![correction(&claim)],
            idempotency_key: None,
        },
    )
    .await
    .expect("batch");
    std::assert_matches!(
        results.as_slice(),
        [memory_mcp::memory::episode_store::AgentItemOutcome::Rejected(_)]
    );
    assert_eq!(
        retract(&store, &Local, &["src_budget".into()], "whole source")
            .await
            .expect("withdraw source"),
        [Retracted]
    );
}

#[tokio::test]
async fn claim_withdrawal_reauthorizes_before_revealing_a_prior_decision() {
    let (db, _, claim) = budget_claim().await;
    let store = EpisodeStoreClient::new(db.clone(), "org");
    let ids = [claim, "claim_unknown".into()];
    assert_eq!(
        retract(&store, &Local, &ids, "first")
            .await
            .expect("withdraw"),
        [Retracted, Unavailable]
    );
    db.query("UPDATE fact SET policy_tags=['private']", None, "org")
        .await
        .expect("restrict");
    assert_eq!(
        retract(&store, &Local, &ids, "retry")
            .await
            .expect("replay"),
        [Unavailable, Unavailable]
    );
}

#[tokio::test]
async fn claim_withdrawal_fences_a_leased_source_once_under_competing_retries() {
    let (db, _, claim) = budget_claim().await;
    let store = EpisodeStoreClient::new(db.clone(), "org");
    db.query(
        "CREATE event_projection_job:budget SET job_id='remember:v1:src_budget',
              episode_id='episode:budget', processing_version=1, origin_kind='observation',
              created_at=<string>time::now(), status='leased', lease_owner='worker'",
        None,
        "org",
    )
    .await
    .expect("lease");
    let ids = [claim];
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
    assert_eq!(
        db.query(
            "SELECT VALUE reason FROM agent_claim_withdrawal",
            None,
            "org"
        )
        .await
        .expect("audit"),
        json!([reason])
    );
    assert_eq!(
        db.query(
            "SELECT VALUE status FROM event_projection_job:budget WHERE lease_owner IS NONE",
            None,
            "org"
        )
        .await
        .expect("lease revoked"),
        json!(["withdrawn"])
    );
}

async fn derived_source(service: &MemoryService, basis: &str, text: &str) -> String {
    synthesis(service, vec![basis.to_owned()], text).await
}

async fn synthesis(service: &MemoryService, parents: Vec<String>, text: &str) -> String {
    let receipts = remember_batch(
        service,
        &Local,
        &RememberBatch {
            items: vec![RememberItem {
                based_on: Some(parents),
                ..text.into()
            }],
            idempotency_key: None,
        },
    )
    .await
    .expect("derive");
    let [Stored(id)] = receipts.as_slice() else {
        panic!("expected derived source")
    };
    id.clone()
}

#[tokio::test]
async fn pinned_search_finds_direct_evidence_below_newer_summaries() {
    let (db, service) = setup().await;
    let (_, direct) = roster(&service).await;
    derived_source(&service, &direct, "Solar review").await;
    derived_source(&service, &direct, "Solar summary").await;
    let store = EpisodeStoreClient::new(db, "tenant");
    let view = store
        .observation_snapshot(Default::default())
        .await
        .expect("snapshot");

    let found = search_observations(&view, &PolicyTagVisibility::new(vec![]), "solar", 1)
        .await
        .expect("search");

    let [hit] = found.items.as_slice() else {
        panic!("one match expected")
    };
    assert_eq!(hit.source_id, direct);
}

#[tokio::test]
async fn pinned_search_keeps_the_first_hit_when_refilling_a_partly_withdrawn_page() {
    let (db, service) = setup().await;
    let (retired, active) = roster(&service).await;
    let earlier = derived_source(&service, &active, "Heating estimate").await;
    derived_source(&service, &retired, "Heating assessment").await;
    derived_source(&service, &retired, "Heating report").await;
    let latest = derived_source(&service, &active, "Heating review").await;
    derived_source(&service, &retired, "Heating summary").await;
    let store = EpisodeStoreClient::new(db, "tenant");
    retract(&store, &Local, &[retired], "retired")
        .await
        .expect("withdraw");
    let view = store
        .observation_snapshot(Default::default())
        .await
        .expect("snapshot");

    let found = search_observations(&view, &PolicyTagVisibility::new(vec![]), "heating", 2)
        .await
        .expect("search");

    let [first, second] = found.items.as_slice() else {
        panic!("expected exactly two visible matches")
    };
    assert_eq!(first.source_id, latest);
    assert_eq!(second.source_id, earlier);
}

#[tokio::test]
async fn pinned_search_replaces_an_entire_page_with_withdrawn_ancestry() {
    let (db, service) = setup().await;
    let (retired, active) = roster(&service).await;
    let readable = derived_source(&service, &active, "Cooling forecast").await;
    derived_source(&service, &retired, "Cooling estimate").await;
    derived_source(&service, &retired, "Cooling review").await;
    derived_source(&service, &retired, "Cooling assessment").await;
    derived_source(&service, &retired, "Cooling report").await;
    derived_source(&service, &retired, "Cooling summary").await;
    let store = EpisodeStoreClient::new(db, "tenant");
    let view = store
        .observation_snapshot(Default::default())
        .await
        .expect("snapshot");
    retract(&store, &Local, &[retired], "retired")
        .await
        .expect("withdraw");

    let found = search_observations(&view, &PolicyTagVisibility::new(vec![]), "cooling", 1)
        .await
        .expect("search");

    let [hit] = found.items.as_slice() else {
        panic!("one readable match expected")
    };
    assert_eq!(hit.source_id, readable);
    assert_eq!(hit.attribution.based_on, [active]);
}

#[tokio::test]
async fn pinned_search_refills_across_equal_focus_by_revision() {
    let (db, service) = setup().await;
    let (retired, active) = roster(&service).await;
    let visible = derived_source(&service, &active, "Marina access requires a badge.").await;
    derived_source(&service, &retired, "Marina access requires a key.").await;
    derived_source(&service, &retired, "Marina access requires a permit.").await;
    let store = EpisodeStoreClient::new(db, "tenant");
    let view = store
        .observation_snapshot(Default::default())
        .await
        .expect("snapshot");
    retract(&store, &Local, &[retired], "retired")
        .await
        .expect("withdraw");

    let found = search_observations(&view, &PolicyTagVisibility::new(vec![]), "Marina access", 1)
        .await
        .expect("search");

    let [hit] = found.items.as_slice() else {
        panic!("one readable match expected")
    };
    assert_eq!(hit.source_id, visible);
}

#[tokio::test]
async fn partial_search_refills_in_episode_order_when_relevance_and_length_tie() {
    let (db, service) = setup().await;
    let (root, _) = roster(&service).await;
    let north = derived_source(&service, &root, "North inspection").await;
    let south = derived_source(&service, &root, "South inspection").await;
    let west = derived_source(&service, &root, "West inspection").await;
    derived_source(&service, &north, "Pine backup restore north").await;
    derived_source(&service, &south, "Pine backup restore south").await;
    derived_source(&service, &west, "Pine backup restore west").await;
    let store = EpisodeStoreClient::new(db, "tenant");
    let view = store
        .observation_snapshot(Default::default())
        .await
        .expect("snapshot");
    let tags = PolicyTagVisibility::new(vec![]);
    let query = "Pine backup restore instructions";
    let original = search_observations(&view, &tags, query, 3)
        .await
        .expect("read original order");
    let [first, second, last] = original.items.as_slice() else {
        panic!("three equal matches expected")
    };
    let withdrawn = [
        first.attribution.based_on[0].clone(),
        second.attribution.based_on[0].clone(),
    ];
    retract(&store, &Local, &withdrawn, "retired")
        .await
        .expect("withdraw");

    let found = search_observations(&view, &tags, query, 1)
        .await
        .expect("search");

    let [hit] = found.items.as_slice() else {
        panic!("third match must fill the page")
    };
    assert_eq!(hit.source_id, last.source_id);
}

#[tokio::test]
async fn a_visible_lead_survives_a_whole_page_of_withdrawn_stronger_matches() {
    let (db, service) = setup().await;
    let (retired, _) = roster(&service).await;
    let receipts = remember_batch(
        &service,
        &Local,
        &RememberBatch {
            items: vec!["Juniper greenhouse ventilation".into()],
            idempotency_key: None,
        },
    )
    .await
    .expect("remember the lead");
    let [Stored(lead)] = receipts.as_slice() else {
        panic!("expected a direct source")
    };
    derived_source(
        &service,
        &retired,
        "Juniper greenhouse ventilation summer timing in May",
    )
    .await;
    derived_source(
        &service,
        &retired,
        "Juniper greenhouse ventilation summer timing in June",
    )
    .await;
    let store = EpisodeStoreClient::new(db, "tenant");
    let view = store
        .observation_snapshot(Default::default())
        .await
        .expect("snapshot");
    retract(&store, &Local, &[retired], "retired")
        .await
        .expect("withdraw");

    let found = search_observations(
        &view,
        &PolicyTagVisibility::new(vec![]),
        "Juniper greenhouse ventilation summer timing override exceptions weekend",
        1,
    )
    .await
    .expect("search");

    let [hit] = found.items.as_slice() else {
        panic!("one visible lead expected")
    };
    assert_eq!(&hit.source_id, lead);
}

#[tokio::test]
async fn unrelated_dependencies_cannot_exhaust_a_single_hit_replacement() {
    let (db, service) = setup().await;
    let (retired, active) = roster(&service).await;
    let readable = derived_source(&service, &active, "Wind forecast").await;
    derived_source(&service, &retired, "Wind report").await;
    derived_source(&service, &retired, "Wind summary").await;
    // Generate unrelated edges in small batches. One range entry per
    // possible replacement batch would exceed the engine allocation cap.
    db.query(
        "FOR $offset IN 0..96 {
            INSERT INTO agent_source_dependency
                (SELECT VALUE {source_id: 'edge-' + <string>($offset * 512 + $this),
                    target_source_id: 'other'} FROM array::range(0,512)) RETURN NONE;
        }",
        None,
        "tenant",
    )
    .await
    .expect("seed unrelated links");
    let rows = db
        .query(
            "SELECT VALUE count() FROM agent_source_dependency GROUP ALL",
            None,
            "tenant",
        )
        .await
        .expect("count edges");
    assert_eq!(rows, json!([96 * 512 + 3]));
    let store = EpisodeStoreClient::new(db, "tenant");
    retract(&store, &Local, &[retired], "retired")
        .await
        .expect("withdraw");
    let view = store
        .observation_snapshot(Default::default())
        .await
        .expect("snapshot");

    let found = search_observations(&view, &PolicyTagVisibility::new(vec![]), "wind", 1)
        .await
        .expect("search");

    let [hit] = found.items.as_slice() else {
        panic!("one readable match expected")
    };
    assert_eq!(hit.source_id, readable);
}

#[tokio::test]
async fn search_keeps_both_citations_when_their_paths_share_a_root() {
    let (db, service) = setup().await;
    let (_, root) = roster(&service).await;
    let a = derived_source(&service, &root, "Notes on current").await;
    let b = derived_source(&service, &root, "Notes on voltage").await;
    let mut parents = vec![a, b];
    parents.sort();
    let summary = synthesis(
        &service,
        parents.iter().rev().cloned().collect(),
        "Inverter inspection",
    )
    .await;
    let store = EpisodeStoreClient::new(db, "tenant");

    let result = search_observations(
        &store,
        &PolicyTagVisibility::new(vec![]),
        "Inverter inspection",
        1,
    )
    .await
    .expect("search");

    let [only] = result.items.as_slice() else {
        panic!("one readable source expected")
    };
    assert_eq!(only.source_id, summary);
    assert_eq!(only.attribution.based_on, parents);
}

#[tokio::test]
async fn pinned_search_hides_a_synthesis_when_just_one_branch_loses_its_root() {
    let (db, service) = setup().await;
    let (first, second) = roster(&service).await;
    let a = derived_source(&service, &first, "Initial estimate").await;
    let b = derived_source(&service, &second, "Revised estimate").await;
    // Keep the first branch in source ID order readable.
    let withdrawn = if a < b { second } else { first };
    synthesis(&service, vec![a, b], "Inverter inspection").await;
    let store = EpisodeStoreClient::new(db, "tenant");
    let view = store
        .observation_snapshot(Default::default())
        .await
        .expect("snapshot before withdrawal");
    retract(&store, &Local, &[withdrawn], "retired")
        .await
        .expect("withdraw");

    let result = view
        .search_sources(&PolicyTagVisibility::new(vec![]), "Inverter inspection", 1)
        .await
        .expect("search");

    assert!(result.selection.items.is_empty());
}

#[tokio::test]
async fn pinned_search_fills_the_limit_after_rechecking_ancestry() {
    let (db, service) = setup().await;
    let (independent, obsolete) = roster(&service).await;
    let expected = derived_source(&service, &independent, "Kiln inspection from register").await;
    let intermediate = derived_source(&service, &obsolete, "Revised schedule").await;
    // Both the requested slot and the extra continuation probe must be
    // available to readable sources.
    derived_source(&service, &intermediate, "Kiln inspection today").await;
    derived_source(&service, &intermediate, "Kiln inspection").await;
    let store = EpisodeStoreClient::new(db, "tenant");
    let view = store
        .observation_snapshot(Default::default())
        .await
        .expect("snapshot before withdrawal");
    retract(&store, &Local, &[obsolete], "retired")
        .await
        .expect("withdraw");

    let result = view
        .search_sources(&PolicyTagVisibility::new(vec![]), "Kiln inspection", 1)
        .await
        .expect("search");

    let [only] = result.selection.items.as_slice() else {
        panic!("one readable source expected")
    };
    assert_eq!(only.source_id, expected);
    assert_eq!(only.attribution.based_on, [independent]);
}

#[tokio::test]
async fn withdrawn_ancestor_hides_a_summary_of_a_copy_and_blocks_reuse() {
    let (db, service) = setup().await;
    let (_, basis) = roster(&service).await;
    let copy = derived_source(&service, &basis, "Copy of the probe").await;
    let summary = derived_source(&service, &copy, "Synthesis from probe").await;
    let store = EpisodeStoreClient::new(db, "tenant");
    let policy = PolicyTagVisibility::new(vec![]);
    assert!(
        recall_observation(&store, &policy, &summary)
            .await
            .expect("visible")
            .is_some()
    );
    retract(&store, &Local, &[basis], "retired")
        .await
        .expect("withdraw");
    assert!(
        recall_observation(&store, &policy, &summary)
            .await
            .expect("hidden")
            .is_none()
    );
    assert!(
        search_observations(&store, &policy, "Synthesis", 1)
            .await
            .expect("search")
            .items
            .is_empty()
    );
    let receipts = remember_batch(
        &service,
        &Local,
        &RememberBatch {
            items: vec![RememberItem {
                based_on: Some(vec![summary]),
                .."Reuse".into()
            }],
            idempotency_key: None,
        },
    )
    .await
    .expect("batch");
    std::assert_matches!(
        receipts.as_slice(),
        [memory_mcp::memory::episode_store::AgentItemOutcome::Rejected(_)]
    );
}

#[tokio::test]
async fn withdrawn_ancestor_masks_keyed_replay_without_replacing_the_receipt() {
    let (db, service) = setup().await;
    let (_, basis) = roster(&service).await;
    let batch = RememberBatch {
        items: vec![RememberItem {
            based_on: Some(vec![basis.clone()]),
            .."Reuse".into()
        }],
        idempotency_key: Some("copy".into()),
    };
    let original = remember_batch(&service, &Local, &batch)
        .await
        .expect("admit");
    let [Stored(id)] = original.as_slice() else {
        panic!("receipt")
    };
    let store = EpisodeStoreClient::new(db.clone(), "tenant");
    retract(&store, &Local, &[basis], "retired")
        .await
        .expect("withdraw");
    let replay = remember_batch(&service, &Local, &batch)
        .await
        .expect("replay");
    std::assert_matches!(
        replay.as_slice(), [memory_mcp::memory::episode_store::AgentItemOutcome::Rejected(reason)] if reason.code=="reference_unavailable"
    );
    assert_eq!(
        db.query(
            "SELECT VALUE source_id FROM agent_request_item WHERE source_id=$id",
            Some(json!({"id":id})),
            "tenant"
        )
        .await
        .expect("audit"),
        json!([id])
    );
}

#[tokio::test]
async fn restricted_ancestor_masks_a_copy_only_for_readers_outside_its_policy() {
    let (db, service) = setup().await;
    let (_, basis) = roster(&service).await;
    let copy = derived_source(&service, &basis, "Synthesis").await;
    let store = EpisodeStoreClient::new(db.clone(), "tenant");
    db.query("UPDATE episode SET policy_tags=['team'] WHERE episode_id IN (SELECT VALUE episode_id FROM agent_source_identity WHERE public_id=$id)",Some(json!({"id":basis})),"tenant").await.expect("restrict");
    let denied = PolicyTagVisibility::new(vec![]);
    let allowed = PolicyTagVisibility::new(vec!["team".into()]);
    assert!(
        recall_observation(&store, &denied, &copy)
            .await
            .expect("hidden")
            .is_none()
    );
    assert!(
        search_observations(&store, &denied, "Synthesis", 1)
            .await
            .expect("search")
            .items
            .is_empty()
    );
    assert!(
        recall_observation(&store, &allowed, &copy)
            .await
            .expect("visible")
            .is_some()
    );
}

#[tokio::test]
async fn excessive_ancestry_is_rejected_before_storing_an_unreadable_summary() {
    let (db, service) = setup().await;
    let (_, mut basis) = roster(&service).await;
    for _ in 0..7 {
        basis = derived_source(&service, &basis, "Copy").await;
    }
    let store = EpisodeStoreClient::new(db.clone(), "tenant");
    assert!(
        recall_observation(&store, &PolicyTagVisibility::new(vec![]), &basis)
            .await
            .expect("at limit")
            .is_some()
    );
    let batch = RememberBatch {
        items: vec![RememberItem {
            based_on: Some(vec![basis]),
            .."Too deep".into()
        }],
        idempotency_key: None,
    };
    let receipts = remember_batch(&service, &Local, &batch)
        .await
        .expect("batch");
    std::assert_matches!(
        receipts.as_slice(),
        [memory_mcp::memory::episode_store::AgentItemOutcome::Rejected(_)]
    );
    assert_eq!(
        db.query(
            "SELECT VALUE episode_id FROM episode WHERE content='Too deep'",
            None,
            "tenant"
        )
        .await
        .expect("audit"),
        json!([])
    );
}

fn budget_request() -> memory_mcp::models::AssembleContextRequest {
    memory_mcp::models::AssembleContextRequest {
        query: "Atlas budget".into(),
        as_of: None,
        budget: 8,
        fact_types: vec![],
        view_mode: None,
        window_start: None,
        window_end: None,
        access: None,
        compact: false,
    }
}

async fn corrected_budget(observed_at: Option<&str>) -> (MemoryService, i64) {
    let (db, service, claim) = budget_claim().await;
    let results = remember_batch(
        &service,
        &Connector("fs:budget"),
        &RememberBatch {
            items: vec![RememberItem {
                observed_at: observed_at.map(str::to_owned),
                ..correction(&claim)
            }],
            idempotency_key: Some("fix".into()),
        },
    )
    .await
    .expect("batch");
    std::assert_matches!(results.as_slice(), [Stored(_)]);
    let state = db
        .query(
            "SELECT VALUE closed_revision FROM claim WHERE corrected_by IS NOT NONE",
            None,
            "org",
        )
        .await
        .expect("closure");
    (service, state[0].as_i64().expect("revision"))
}

#[tokio::test]
async fn correction_boundary_current_recall_uses_replacement() {
    use memory_mcp::service::memory_container_shims::memory_capabilities_assemble_context::AssembleContextCapability;
    let (service, _) = corrected_budget(None).await;
    let items =
        AssembleContextCapability::assemble_context_from_service(&service, budget_request())
            .await
            .expect("current");
    let values = items
        .iter()
        .map(|item| item.content.as_str())
        .collect::<Vec<_>>();
    assert!(
        !values.iter().any(|v| v.contains("value: 20")),
        "{values:?}"
    );
    assert!(values.iter().any(|v| v.contains("value: 30")), "{values:?}");
}

#[tokio::test]
async fn correction_boundary_preserves_only_prior_knowledge_before_closure() {
    use memory_mcp::service::memory_container_shims::memory_capabilities_assemble_context::AssembleContextCapability;
    let (service, revision) = corrected_budget(None).await;
    let read = |known_revision| {
        AssembleContextCapability::assemble_context_temporal_from_service(
            &service,
            budget_request(),
            memory_mcp::models::TemporalContextQuery {
                valid_at: Some("2026-03-01T00:00:00Z".parse().expect("fixed valid time")),
                known_at: None,
                known_revision: Some(known_revision),
            },
        )
    };
    let before = read(revision - 1).await.expect("prior");
    assert!(before.items.iter().any(|v| v.content.contains("value: 20")));
    assert!(!before.items.iter().any(|v| v.content.contains("value: 30")));
    let after = read(revision).await.expect("at closure");
    let values = after
        .items
        .iter()
        .map(|item| item.content.as_str())
        .collect::<Vec<_>>();
    assert!(
        !values.iter().any(|v| v.contains("value: 20")),
        "{values:?}"
    );
    assert!(values.iter().any(|v| v.contains("value: 30")), "{values:?}");
}

async fn correction_at_start(observed_at: Option<&str>, valid_at: &str) -> Vec<String> {
    use memory_mcp::service::memory_container_shims::memory_capabilities_assemble_context::AssembleContextCapability;
    let (service, revision) = corrected_budget(observed_at).await;
    AssembleContextCapability::assemble_context_temporal_from_service(
        &service,
        budget_request(),
        memory_mcp::models::TemporalContextQuery {
            valid_at: Some(valid_at.parse().expect("instant")),
            known_at: None,
            known_revision: Some(revision),
        },
    )
    .await
    .expect("snapshot")
    .items
    .into_iter()
    .map(|item| item.content)
    .collect()
}

#[tokio::test]
async fn correction_boundary_before_valid_start_has_no_answer() {
    let items = correction_at_start(None, "2026-01-31T23:59:59Z").await;
    assert!(items.is_empty(), "{items:?}");
}

#[tokio::test]
async fn correction_boundary_later_observation_still_applies_at_start() {
    let items = correction_at_start(Some("2026-06-01T00:00:00Z"), "2026-02-01T00:00:00Z").await;
    assert!(items.iter().any(|v| v.contains("value: 30")), "{items:?}");
}

#[tokio::test]
async fn targeted_correction_rejects_withdrawn_basis() {
    use memory_mcp::memory::api::{RetractOutcome, WithdrawalStore};
    use memory_mcp::memory::episode_store::AgentItemOutcome::Rejected;
    let (db, service, claim) = budget_claim().await;
    db.query("CREATE episode:origin SET episode_id='episode:origin', source_type='document', source_id='origin', content='source', t_ingested=time::now(), policy_tags=[];
        CREATE agent_source_identity SET public_id='src_origin', episode_id='episode:origin';
        CREATE agent_source_identity SET public_id='src_budget', episode_id='episode:budget';
        CREATE agent_source_dependency SET source_id='src_budget',target_source_id='src_origin'",None,"org").await.expect("basis");
    let store = EpisodeStoreClient::new(db.clone(), "org");
    assert_eq!(
        store
            .withdraw("src_origin", "unreliable", &[])
            .await
            .expect("withdraw"),
        RetractOutcome::Retracted
    );
    let results = remember_batch(
        &service,
        &Connector("fs:budget"),
        &RememberBatch {
            items: vec![correction(&claim)],
            idempotency_key: None,
        },
    )
    .await
    .expect("batch");
    std::assert_matches!(
        results.as_slice(),[Rejected(reason)] if reason.field.as_deref()==Some("corrects"),
        "{results:?}"
    );
    assert_eq!(
        db.query(
            "SELECT VALUE claim_id FROM claim WHERE corrected_by IS NOT NONE",
            None,
            "org"
        )
        .await
        .expect("claims"),
        json!([])
    );
}

#[async_trait::async_trait]
impl RetractAuthority for Connector {
    async fn withdrawal_tags(&self) -> Result<Vec<String>, memory_mcp::MemoryError> {
        Err(memory_mcp::MemoryError::Auth(
            "withdrawal grant required".into(),
        ))
    }
}

#[tokio::test]
async fn successful_correction_does_not_confer_withdrawal_authority() {
    let (db, service, claim) = budget_claim().await;
    let actor = Connector("fs:budget");
    let results = remember_batch(
        &service,
        &actor,
        &RememberBatch {
            items: vec![correction(&claim)],
            idempotency_key: None,
        },
    )
    .await
    .expect("correct");
    let [Stored(replacement)] = results.as_slice() else {
        panic!("expected correction")
    };
    let store = EpisodeStoreClient::new(db.clone(), "org");
    let denied = retract(
        &store,
        &actor,
        std::slice::from_ref(replacement),
        "not allowed",
    )
    .await;
    std::assert_matches!(denied, Err(memory_mcp::MemoryError::Auth(_)));
    assert_eq!(db.query("SELECT VALUE public_id FROM agent_source_identity WHERE withdrawal_revision IS NOT NONE",None,"org").await.expect("withdrawals"),json!([]));
}

#[tokio::test]
async fn withdrawn_edge_cannot_drive_map_or_stored_community()
-> Result<(), Box<dyn std::error::Error>> {
    use memory_mcp::models::{EdgeAttributes, Provenance};
    use memory_mcp::service::memory_container_shims::memory_capabilities_assemble_context::AssembleContextCapability;
    let (db, service, claim) = budget_claim().await;
    let a = common::resolve_entity(&service, "person", "Project lead").await?;
    let b = common::resolve_entity(&service, "person", "Budget owner").await?;
    let c = common::resolve_entity(&service, "person", "Independent").await?;
    service
        .relate(
            &a,
            "knows",
            &b,
            EdgeAttributes {
                provenance: Provenance::extraction(
                    "episode:budget",
                    "document",
                    "budget",
                    "manual",
                ),
                ..EdgeAttributes::inferred()
            },
        )
        .await?;
    service
        .relate(&b, "knows", &c, EdgeAttributes::inferred())
        .await?;
    common::seed_community(
        &db,
        "org",
        "community:team",
        &[a.clone(), b.clone()],
        "Budget team",
        chrono::Utc::now(),
    )
    .await;
    let map = || {
        AssembleContextCapability::assemble_context_from_service(
            &service,
            memory_mcp::models::AssembleContextRequest {
                query: String::new(),
                view_mode: Some("map".into()),
                ..budget_request()
            },
        )
    };
    let graph = memory_mcp::knowledge::KnowledgeGraphStore::new(db.clone(), "org");
    let cutoff = chrono::Utc::now().to_rfc3339();
    let neighbors =
        || graph.select_edge_neighbors(&a, &cutoff, memory_mcp::storage::GraphDirection::Outgoing);
    let rebuild = || graph.select_edges_filtered_page(&cutoff, 0, 10);
    assert_eq!(neighbors().await?.len(), 1);
    let from_budget =
        |edge: &serde_json::Value| edge["provenance"]["source_episode_id"] == "episode:budget";
    assert!(rebuild().await?.iter().any(from_budget));
    let before = map().await?;
    assert!(before.iter().any(|i| i.source_episode == a));
    assert!(before.iter().any(|i| i.content == "Budget team"));
    retract(
        &EpisodeStoreClient::new(db, "org"),
        &Local,
        &[claim],
        "withdraw",
    )
    .await?;
    let after = map().await?;
    assert!(!after.iter().any(|i| i.source_episode == a));
    assert!(!after.iter().any(|i| i.content == "Budget team"));
    assert!(
        after
            .iter()
            .any(|i| i.source_episode == b && i.provenance["degree"] == 1)
    );
    assert!(neighbors().await?.is_empty());
    let eligible = rebuild().await?;
    assert!(!eligible.iter().any(from_budget));
    assert!(eligible.iter().any(|edge| edge["relation"] == "knows"));
    Ok(())
}

// Exercise typed callers that do not pass through MCP argument decoding.
mod admission {
    use super::*;
    use memory_mcp::MemoryError;
    use memory_mcp::memory::api::{
        BatchPosition, BatchWriter, RetractOutcome, SubmittedBatch, WithdrawalStore,
    };
    use memory_mcp::memory::episode_store::AgentItemOutcome;

    struct NoWrites;

    #[async_trait::async_trait]
    impl BatchWriter for NoWrites {
        async fn write_batch<T: BatchPosition>(
            &self,
            _: &dyn RememberAuthority,
            _: &SubmittedBatch<T>,
        ) -> Result<Vec<AgentItemOutcome>, MemoryError> {
            panic!("invalid batch reached the writer")
        }
    }

    #[async_trait::async_trait]
    impl WithdrawalStore for NoWrites {
        async fn withdraw(
            &self,
            _: &str,
            _: &str,
            _: &[String],
        ) -> Result<RetractOutcome, MemoryError> {
            panic!("invalid reason reached withdrawal")
        }
    }

    async fn refused(items: Vec<RememberItem>, idempotency_key: Option<String>) {
        let response = remember_batch(
            &NoWrites,
            &Local,
            &RememberBatch {
                items,
                idempotency_key,
            },
        )
        .await;
        std::assert_matches!(response, Err(MemoryError::Validation(_)));
    }

    #[tokio::test]
    async fn admission_rejects_more_than_64_receipts() {
        refused((0..65).map(|_| "Atlas".into()).collect(), None).await;
    }

    #[tokio::test]
    async fn admission_rejects_oversized_final_source_before_first_write() {
        let content = format!("{}x", "я".repeat(128 * 1024));
        refused(vec!["Atlas".into(), content.as_str().into()], None).await;
    }

    #[tokio::test]
    async fn admission_rejects_oversized_retry_key_before_reservation() {
        refused(vec!["Atlas".into()], Some(format!("{}x", "я".repeat(256)))).await;
    }

    #[tokio::test]
    async fn admission_rejects_oversized_reason_before_withdrawal() {
        let response = retract(
            &NoWrites,
            &Local,
            &["src_target".into()],
            &format!("{}x", "я".repeat(2048)),
        )
        .await;
        std::assert_matches!(response, Err(MemoryError::Validation(_)));
    }
}
