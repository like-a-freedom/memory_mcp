#[path = "common/observation.rs"]
mod observation;
use observation::store_observation;
mod common;

use memory_mcp::models::{AssembleContextRequest, TemporalContextQuery};
use memory_mcp::service::memory_container_shims::memory_capabilities_assemble_context::AssembleContextCapability;
use memory_mcp::storage::DbClient;

async fn tied_clock() -> common::TestMemory {
    let memory = common::TestMemory::new(false).await;
    memory
        .db_client
        .query(
            "UPDATE knowledge_revision_clock:active SET last_recorded_at = d'2099-01-01T00:00:00Z'",
            None,
            "org",
        )
        .await
        .expect("advance ledger clock");
    for id in ["alpha", "beta"] {
        common::seed_fact_at(
            &memory.service,
            id,
            &format!("Atlas budget {id}"),
            "2025-02-01T00:00:00Z".parse().expect("start"),
        )
        .await;
    }
    memory
}

async fn read(
    memory: &common::TestMemory,
    valid: Option<&str>,
    known: Option<&str>,
) -> memory_mcp::models::ContextAssemblyResult {
    read_at(
        memory,
        TemporalContextQuery {
            valid_at: valid.map(|s| s.parse().expect("valid time")),
            known_at: known.map(|s| s.parse().expect("knowledge time")),
            known_revision: None,
        },
    )
    .await
}

async fn read_at(
    memory: &common::TestMemory,
    temporal: TemporalContextQuery,
) -> memory_mcp::models::ContextAssemblyResult {
    AssembleContextCapability::assemble_context_temporal_from_service(
        &memory.service,
        AssembleContextRequest {
            query: "Atlas budget".into(),
            as_of: None,
            budget: 8,
            fact_types: vec![],
            view_mode: None,
            window_start: None,
            window_end: None,
            access: None,
            compact: false,
        },
        temporal,
    )
    .await
    .expect("snapshot")
}

#[tokio::test]
async fn valid_at_alone_uses_committed_head_even_when_database_clock_leads() {
    let memory = tied_clock().await;
    let result = read(&memory, Some("2025-02-01T00:00:00Z"), None).await;
    assert_eq!(result.items.len(), 2);
    assert_eq!(
        result.metadata.expect("snapshot").snapshot.known_at,
        "2099-01-01T00:00:00Z"
            .parse::<chrono::DateTime<chrono::Utc>>()
            .expect("commit")
    );
}

#[tokio::test]
async fn known_at_alone_includes_tied_commits_at_equivalent_offset() {
    let memory = tied_clock().await;
    let result = read(&memory, None, Some("2099-01-01T03:00:00+03:00")).await;
    assert_eq!(result.items.len(), 2);
    let snapshot = result.metadata.expect("snapshot").snapshot;
    assert!(snapshot.valid_at < snapshot.known_at);
}

#[tokio::test]
async fn known_at_before_first_commit_returns_empty_snapshot() {
    let memory = tied_clock().await;
    let result = read(&memory, None, Some("2098-12-31T23:59:59Z")).await;
    assert!(result.items.is_empty());
    assert_eq!(
        result.metadata.expect("snapshot").snapshot.known_revision,
        0
    );
}

#[tokio::test]
async fn source_recording_is_the_committed_time_on_both_paths() {
    use memory_mcp::memory::api::{PolicyTagVisibility, recall_observation, search_observations};
    use memory_mcp::storage::EpisodeStoreClient;
    let memory = tied_clock().await;
    let receipt = store_observation(&memory.service, "Cobalt acquisition")
        .await
        .expect("remember");
    let store = EpisodeStoreClient::new(memory.db_client, "org");
    let access = PolicyTagVisibility::new(vec![]);
    let addressed = recall_observation(&store, &access, &receipt.source_id)
        .await
        .expect("addressed")
        .expect("visible");
    let matches = search_observations(&store, &access, "Cobalt", 1)
        .await
        .expect("query");
    let [hit] = matches.items.as_slice() else {
        panic!("expected one source")
    };
    assert_eq!(hit.source_id, addressed.source_id);
    assert_eq!(hit.recorded_at, addressed.recorded_at);
    assert_eq!(
        serde_json::json!(addressed.recorded_at),
        "2099-01-01T00:00:00Z"
    );
    assert_eq!(addressed.observed_at, None);
}

#[tokio::test]
async fn a_batch_cannot_borrow_the_recording_time_of_another_episode() {
    use memory_mcp::memory::api::PolicyTagVisibility;
    use memory_mcp::storage::EpisodeStoreClient;
    let memory = tied_clock().await;
    let first = store_observation(&memory.service, "Packing list")
        .await
        .expect("first");
    let second = store_observation(&memory.service, "Delivery slip")
        .await
        .expect("second");
    memory
        .db_client
        .query(
            "UPDATE episode SET known_revision = (SELECT VALUE known_revision FROM episode
                WHERE content = 'Packing list')[0] WHERE content = 'Delivery slip'",
            None,
            "org",
        )
        .await
        .expect("simulate mismatched ledger entry");
    let store = EpisodeStoreClient::new(memory.db_client, "org");
    let view = store
        .observation_snapshot(Default::default())
        .await
        .expect("pin");

    let read = view
        .read_sources(
            &PolicyTagVisibility::new(vec![]),
            &[second.source_id, first.source_id],
        )
        .await
        .expect("addressed read");

    let [Some(mismatch), Some(original)] = read.selection.as_slice() else {
        panic!("expected both observations")
    };
    assert_eq!(mismatch.recorded_at, None);
    assert_eq!(
        serde_json::json!(original.recorded_at),
        "2099-01-01T00:00:00Z"
    );
}

#[tokio::test]
async fn missing_creation_revision_does_not_invent_a_recording_time() {
    use memory_mcp::memory::api::{PolicyTagVisibility, recall_observation};
    use memory_mcp::storage::EpisodeStoreClient;
    let memory = common::TestMemory::new(false).await;
    let receipt = store_observation(&memory.service, "Legacy inventory")
        .await
        .expect("remember");
    memory
        .db_client
        .query(
            "UPDATE episode SET known_revision = NONE WHERE content = 'Legacy inventory'",
            None,
            "org",
        )
        .await
        .expect("simulate unversioned record");
    let store = EpisodeStoreClient::new(memory.db_client, "org");
    let observation = recall_observation(
        &store,
        &PolicyTagVisibility::new(vec![]),
        &receipt.source_id,
    )
    .await
    .expect("read")
    .expect("visible");
    assert_eq!(observation.recorded_at, None);
    let pinned = store
        .observation_snapshot(TemporalContextQuery::default())
        .await
        .expect("snapshot");
    assert!(
        recall_observation(
            &pinned,
            &PolicyTagVisibility::new(vec![]),
            &receipt.source_id
        )
        .await
        .expect("historical")
        .is_none()
    );
}

#[tokio::test]
async fn pinned_sources_ignore_future_alias_and_distractors_on_both_paths() {
    use memory_mcp::memory::api::{
        PolicyTagVisibility, SubjectMatch, recall_observation, search_observations,
    };
    use memory_mcp::storage::EpisodeStoreClient;
    let memory = common::TestMemory::new(false).await;
    let first = store_observation(&memory.service, "Cobalt acquisition")
        .await
        .expect("remember");
    let store = EpisodeStoreClient::new(memory.db_client.clone(), "org");
    let access = PolicyTagVisibility::new(vec![]);
    let pinned = store
        .observation_snapshot(TemporalContextQuery::default())
        .await
        .expect("pin");
    let before = search_observations(&pinned, &access, "Cobalt", 1)
        .await
        .expect("search");
    assert_eq!(before.items[0].source_id, first.source_id);
    store.create_agent_observation("episode:later","src_later",serde_json::json!({
        "episode_id":"episode:later","source_type":"observation","source_id":"later","content":"Cobalt Cobalt Cobalt",
        "identity_name":"Chromium","identity_aliases":["Cobalt"],"identity_keys":["cobalt","chromium"],
        "t_ingested":"2020-01-01T00:00:00Z","policy_tags":[]
    })).await.expect("late alias");
    let current = search_observations(&store, &access, "Cobalt", 1)
        .await
        .expect("current");
    std::assert_matches!(current.subject, SubjectMatch::Resolved { .. });
    assert_eq!(
        search_observations(&pinned, &access, "Cobalt", 1)
            .await
            .expect("replay"),
        before
    );
    assert!(
        recall_observation(&pinned, &access, "src_later")
            .await
            .expect("addressed")
            .is_none()
    );
    assert_eq!(
        recall_observation(&pinned, &access, &first.source_id)
            .await
            .expect("addressed")
            .as_ref(),
        before.items.first()
    );
}

#[tokio::test]
async fn pinned_sources_apply_current_withdrawal_on_both_paths() {
    use memory_mcp::memory::api::{
        PolicyTagVisibility, RetractOutcome, WithdrawalStore, recall_observation,
        search_observations,
    };
    use memory_mcp::storage::EpisodeStoreClient;
    let memory = common::TestMemory::new(false).await;
    let receipt = store_observation(&memory.service, "Cobalt acquisition")
        .await
        .expect("remember");
    let store = EpisodeStoreClient::new(memory.db_client, "org");
    let access = PolicyTagVisibility::new(vec![]);
    let pinned = store
        .observation_snapshot(TemporalContextQuery::default())
        .await
        .expect("pin");
    let lookup = || recall_observation(&pinned, &access, &receipt.source_id);
    assert!(lookup().await.expect("before").is_some());
    assert_eq!(
        store
            .withdraw(&receipt.source_id, "withdraw", &[])
            .await
            .expect("withdraw"),
        RetractOutcome::Retracted
    );
    assert!(lookup().await.expect("replay").is_none());
    assert!(
        search_observations(&pinned, &access, "Cobalt", 1)
            .await
            .expect("replay")
            .items
            .is_empty()
    );
}

#[tokio::test]
async fn observation_window_excludes_exact_end_before_search_limit_and_id_lookup() {
    use memory_mcp::memory::api::{
        PolicyTagVisibility, WindowAxis, recall_observation, search_observations,
    };
    use memory_mcp::storage::EpisodeStoreClient;
    let memory = common::TestMemory::new(false).await;
    let store = EpisodeStoreClient::new(memory.db_client, "org");
    for (id, observed) in [
        ("start", "2025-11-30T21:00:00Z"),
        ("end", "2025-12-31T21:00:00Z"),
    ] {
        let record = format!("episode:{id}");
        store.create_agent_observation(&record,&format!("src_{id}"),serde_json::json!({
            "episode_id":record,"source_type":"observation","source_id":id,"content":"Cobalt budget",
            "t_ref":observed,"t_ingested":"2026-01-01T00:00:00Z","policy_tags":[]
        })).await.expect("seed");
    }
    let access = PolicyTagVisibility::new(vec![]);
    let pinned = store
        .observation_snapshot(TemporalContextQuery::default())
        .await
        .expect("pin")
        .with_window(
            Some(WindowAxis::Observation),
            Some("2025-12-01T00:00:00+03:00"),
            Some("2026-01-01T00:00:00+03:00"),
            "recorded",
        )
        .expect("window");
    let hits = search_observations(&pinned, &access, "Cobalt", 1)
        .await
        .expect("search");
    assert_eq!(hits.items[0].source_id, "src_start");
    assert!(
        recall_observation(&pinned, &access, "src_end")
            .await
            .expect("end")
            .is_none()
    );
    assert_eq!(
        recall_observation(&pinned, &access, "src_start")
            .await
            .expect("start")
            .as_ref(),
        hits.items.first()
    );
}

#[tokio::test]
async fn recording_window_uses_ledger_even_for_undated_observations() {
    use memory_mcp::memory::api::{
        PolicyTagVisibility, WindowAxis, recall_observation, search_observations,
    };
    use memory_mcp::storage::EpisodeStoreClient;
    let memory = tied_clock().await;
    let receipt = store_observation(&memory.service, "Cobalt acquisition")
        .await
        .expect("remember");
    let store = EpisodeStoreClient::new(memory.db_client, "org");
    let access = PolicyTagVisibility::new(vec![]);
    let pinned = store
        .observation_snapshot(TemporalContextQuery::default())
        .await
        .expect("pin")
        .with_window(
            None,
            Some("2099-01-01"),
            Some("2099-01-02"),
            "recorded Cobalt",
        )
        .expect("window");
    let window = pinned.window().expect("effective window");
    assert!(window.inferred);
    assert_eq!(window.axis, Some(WindowAxis::Recording));
    assert_eq!(window.from, Some(pinned.boundary().known_at));
    assert!(
        recall_observation(&pinned, &access, &receipt.source_id)
            .await
            .expect("read")
            .is_some()
    );
    assert_eq!(
        search_observations(&pinned, &access, "Cobalt", 1)
            .await
            .expect("search")
            .items
            .len(),
        1
    );
    let observations = pinned
        .with_window(
            Some(WindowAxis::Observation),
            None,
            Some("2099-01-02"),
            "recorded Cobalt",
        )
        .expect("window");
    assert!(
        recall_observation(&observations, &access, &receipt.source_id)
            .await
            .expect("undated")
            .is_none()
    );
}

#[test]
fn ambiguous_window_does_not_claim_a_match() {
    use memory_mcp::memory::api::EvidenceWindow;
    let window = EvidenceWindow::resolve(None, Some("2026-03-01"), None, "observed and recorded")
        .expect("range");
    assert_eq!(window.axis, None);
    assert!(!window.inferred);
}

#[test]
fn reject_partial_window_date() {
    assert!(
        memory_mcp::memory::api::EvidenceWindow::resolve(None, Some("2026-03"), None, "").is_err()
    );
}

#[test]
fn reject_empty_window_after_offset_conversion() {
    assert!(
        memory_mcp::memory::api::EvidenceWindow::resolve(
            None,
            Some("2026-03-01"),
            Some("2026-03-01T03:00:00+03:00"),
            ""
        )
        .is_err()
    );
}

#[tokio::test]
async fn november_event_is_distinct_from_observation_recording_and_effect() {
    use memory_mcp::memory::api::{
        PolicyTagVisibility, WindowAxis, recall_observation, search_observations,
    };
    use memory_mcp::storage::EpisodeStoreClient;
    let memory = tied_clock().await;
    let store = EpisodeStoreClient::new(memory.db_client, "org");
    for (id, content) in [
        ("decision", "Atlas decision occurred on 2098-11-15."),
        ("undated", "Atlas decision takes effect in February."),
        ("invalid", "Atlas decision occurred on 2098-11-31."),
        ("negative", "No Atlas decision occurred on 2098-11-15."),
        ("partial", "Atlas decision occurred on 2098-11."),
        (
            "multiple",
            "Atlas vote occurred on 2098-11-15. Atlas decision occurred on 2098-12-01.",
        ),
    ] {
        let record = format!("episode:{id}");
        store.create_agent_observation(&record,&format!("src_{id}"),serde_json::json!({
            "episode_id":record,"source_type":"observation","source_id":id,"content":content,
            "t_ref":"2098-12-01T00:00:00Z","t_ingested":"2099-01-01T00:00:00Z",
            "valid_from_hint":"2099-02-01T00:00:00Z","policy_tags":[]
        })).await.expect("seed");
    }
    let access = PolicyTagVisibility::new(vec![]);
    let pinned = store
        .observation_snapshot(TemporalContextQuery {
            valid_at: Some("2099-03-01T00:00:00Z".parse().expect("as of")),
            ..Default::default()
        })
        .await
        .expect("pin")
        .with_window(
            Some(WindowAxis::Event),
            Some("2098-11-01"),
            Some("2098-12-01"),
            "Atlas decision",
        )
        .expect("event");
    let hits = search_observations(&pinned, &access, "Atlas decision", 6)
        .await
        .expect("search");
    let [hit] = hits.items.as_slice() else {
        panic!("missing November decision")
    };
    assert_eq!(hit.source_id, "src_decision");
    assert_eq!(
        hit.observed_at,
        Some("2098-12-01T00:00:00Z".parse().expect("observed"))
    );
    assert_eq!(hit.recorded_at, Some(pinned.boundary().known_at));
    let february = pinned
        .with_window(
            Some(WindowAxis::Event),
            Some("2099-02-01"),
            Some("2099-03-01"),
            "",
        )
        .expect("event");
    assert!(
        recall_observation(&february, &access, "src_undated")
            .await
            .expect("read")
            .is_none()
    );
}

struct Local;
#[async_trait::async_trait]
impl memory_mcp::memory::api::RememberAuthority for Local {
    fn owner(&self) -> &str {
        "local"
    }
    async fn authorize(&self) -> Result<(), memory_mcp::MemoryError> {
        Ok(())
    }
}

async fn project_source(
    contents: &[&str],
    hint: &str,
) -> (
    memory_mcp::memory::episode_store::AgentItemOutcome,
    serde_json::Value,
    common::TestMemory,
) {
    use memory_mcp::memory::api::{RememberBatch, RememberItem, remember_batch};
    let memory = common::TestMemory::new(false).await;
    let service = common::exposing_claims(memory.service).expect("enable claims");
    let batch = RememberBatch {
        items: vec![RememberItem {
            observed_at: Some("2026-01-01T00:00:00Z".into()),
            valid_from: Some(hint.into()),
            ..contents.join("\n").as_str().into()
        }],
        idempotency_key: Some("dates".into()),
    };
    let result = remember_batch(&service, &Local, &batch)
        .await
        .expect("admit");
    let replay = remember_batch(&service, &Local, &batch)
        .await
        .expect("replay");
    assert_eq!(result, replay);
    let sources = memory
        .db_client
        .query("SELECT VALUE episode_id FROM episode", None, "org")
        .await
        .expect("sources");
    let source = sources[0].as_str().expect("source");
    let atlas = common::resolve_entity(&service, "project", "Atlas")
        .await
        .expect("entity");
    for content in contents {
        service
            .add_fact(
                "attribute",
                content,
                content,
                source,
                "2026-01-01T00:00:00Z".parse().expect("observed"),
                1.0,
                vec![atlas.clone()],
                vec![],
                memory_mcp::models::Provenance::agent_observation(source),
            )
            .await
            .expect("project");
    }
    let claims=memory.db_client.query("SELECT comparison_key.components.dimension AS dimension, valid_from, observed_at FROM claim ORDER BY dimension",None,"org").await.expect("claims");
    (
        result.into_iter().next().expect("receipt"),
        claims,
        common::TestMemory {
            service,
            db_client: memory.db_client,
        },
    )
}

#[tokio::test]
async fn separate_effective_dates_preserve_an_unrelated_july_claim() {
    let (_, claims, _) = project_source(
        &[
            "subject: Atlas; dimension: budget; value: 30; valid_from: 2026-03-01",
            "subject: Atlas; dimension: location; value: Paris; valid_from: 2026-07-01",
        ],
        "2026-03-01T00:00:00Z",
    )
    .await;
    assert_eq!(
        claims,
        serde_json::json!([
           {"dimension":"budget","valid_from":"2026-03-01T00:00:00Z","observed_at":"2026-01-01T00:00:00Z"},
           {"dimension":"location","valid_from":"2026-07-01T00:00:00Z","observed_at":"2026-01-01T00:00:00Z"}
        ])
    );
}

#[tokio::test]
async fn ambiguous_hint_preserves_unknown_starts() {
    let (result, claims, _) = project_source(
        &[
            "subject: Atlas; dimension: budget; value: 30",
            "subject: Atlas; dimension: location; value: Paris",
        ],
        "2026-03-01T00:00:00Z",
    )
    .await;
    std::assert_matches!(
        result,
        memory_mcp::memory::episode_store::AgentItemOutcome::StoredWithWarning {
            warning: "ambiguous_valid_from",
            ..
        }
    );
    assert_eq!(claims.as_array().expect("claims").len(), 2);
    assert!(
        claims[0]["valid_from"].is_null() && claims[1]["valid_from"].is_null(),
        "{claims}"
    );
}

#[tokio::test]
async fn sole_assertion_receives_its_validity_hint() {
    let (_, claims, _) = project_source(
        &["subject: Atlas; dimension: budget; value: 30"],
        "2026-03-01T00:00:00Z",
    )
    .await;
    assert_eq!(claims[0]["valid_from"], "2026-03-01T00:00:00Z");
}

#[tokio::test]
async fn future_claim_is_not_current_before_the_effective_boundary() {
    let (_, _, memory) = project_source(
        &["subject: Atlas; dimension: budget; value: 30"],
        "2026-03-01T00:00:00Z",
    )
    .await;
    let before = read(&memory, Some("2026-02-28T23:59:59Z"), None).await;
    let at = read(&memory, Some("2026-03-01T00:00:00Z"), None).await;
    use memory_mcp::models::SnapshotEvidenceStatus::Current;
    assert!(at.items.iter().any(|i| i.evidence_status == Some(Current)));
    assert!(
        !before
            .items
            .iter()
            .any(|i| i.evidence_status == Some(Current))
    );
}

#[tokio::test]
async fn unknown_start_is_not_an_unbounded_interval() {
    let (_, _, memory) = project_source(
        &[
            "subject: Atlas; dimension: budget; value: 30",
            "subject: Atlas; dimension: location; value: Paris",
        ],
        "2026-03-01T00:00:00Z",
    )
    .await;
    let result = read(&memory, Some("2026-04-01T00:00:00Z"), None).await;
    let item = result
        .items
        .iter()
        .find(|i| i.content.contains("budget"))
        .expect("raw evidence");
    assert_eq!(
        item.evidence_status,
        Some(memory_mcp::models::SnapshotEvidenceStatus::Unknown)
    );
}

#[tokio::test]
async fn unresolved_starts_do_not_establish_a_contradiction() {
    let (_, _, memory) = project_source(
        &[
            "subject: Atlas; dimension: budget; value: 30",
            "subject: Atlas; dimension: budget; value: 40",
        ],
        "2026-03-01T00:00:00Z",
    )
    .await;
    let relations = memory
        .db_client
        .query("SELECT VALUE outcome FROM claim_relation", None, "org")
        .await
        .expect("relations");
    assert_eq!(relations, serde_json::json!([]));
}

#[tokio::test]
async fn historical_audit_replays_identical_evidence_after_later_conflict_and_distractors() {
    use memory_mcp::models::SnapshotEvidenceStatus::{Conflicting, Current};
    let (_, _, memory) = project_source(
        &[
            "subject: Atlas; dimension: budget; value: 30; valid_from: 2026-03-01",
            "subject: Atlas; dimension: budget_limit; value: 100; valid_from: 2026-07-01",
        ],
        "2026-03-01T00:00:00Z",
    )
    .await;
    let valid = "2026-09-01T00:00:00Z";
    let before = read(&memory, Some(valid), None).await;
    let snapshot = &before.metadata.as_ref().expect("metadata").snapshot;
    assert_eq!(before.items.len(), 2);
    assert!(
        before
            .items
            .iter()
            .all(|i| i.evidence_status == Some(Current))
    );
    let store = memory_mcp::storage::EpisodeStoreClient::new(memory.db_client.clone(), "org");
    store.create_agent_observation("episode:alias","src_alias",serde_json::json!({
        "episode_id":"episode:alias","source_type":"observation","source_id":"alias","content":"Atlas alias",
        "identity_name":"Alternative","identity_aliases":["Atlas"],"identity_keys":["atlas","alternative"],
        "t_ingested":"2026-01-01T00:00:00Z","policy_tags":[]
    })).await.expect("later binding");
    common::ingest_lineage_episode(
        &memory.service,
        &memory.db_client,
        "episode:challenge",
        "other",
        "independent",
        "subject: Atlas; dimension: budget; value: 55",
        "2026-04-01T00:00:00Z".parse().expect("observed"),
    )
    .await;
    for id in ["first", "second"] {
        common::seed_fact_at(
            &memory.service,
            id,
            &"Atlas budget ".repeat(50),
            "2026-03-01T00:00:00Z".parse().expect("observed"),
        )
        .await;
    }
    let now = read(&memory, Some(valid), None).await;
    assert!(
        now.items
            .iter()
            .any(|i| i.evidence_status == Some(Conflicting)),
        "{:?}",
        now.items
            .iter()
            .map(|i| i.evidence_status)
            .collect::<Vec<_>>()
    );
    let replay = read_at(
        &memory,
        TemporalContextQuery {
            known_revision: Some(snapshot.known_revision),
            known_at: None,
            valid_at: Some(snapshot.valid_at),
        },
    )
    .await;
    assert_eq!(replay, before);
}

#[tokio::test]
async fn ambiguous_range_preserves_candidates_and_discloses_partial_coverage() {
    use memory_mcp::memory::api::{PolicyTagVisibility, SourceLimitation};
    use memory_mcp::storage::EpisodeStoreClient;
    let memory = common::TestMemory::new(false).await;
    let receipt = store_observation(&memory.service, "Cobalt acquisition")
        .await
        .expect("remember");
    let store = EpisodeStoreClient::new(memory.db_client, "org");
    let pinned = store
        .observation_snapshot(TemporalContextQuery::default())
        .await
        .expect("snapshot")
        .with_window(None, Some("2099-01-01"), None, "Cobalt")
        .expect("range");
    let result = pinned
        .search_sources(&PolicyTagVisibility::new(vec![]), "Cobalt", 1)
        .await
        .expect("read");
    assert_eq!(result.selection.items[0].source_id, receipt.source_id);
    assert_eq!(&result.snapshot, pinned.boundary());
    assert_eq!(result.effective_window, None);
    assert!(
        result
            .limitations
            .contains(&SourceLimitation::AmbiguousAxis)
    );
}

#[tokio::test]
async fn addressed_sources_report_effective_window_and_unavailable_positions() {
    use memory_mcp::memory::api::{PolicyTagVisibility, SourceLimitation, WindowAxis};
    use memory_mcp::storage::EpisodeStoreClient;
    let memory = tied_clock().await;
    let receipt = store_observation(&memory.service, "Cobalt acquisition")
        .await
        .expect("remember");
    let store = EpisodeStoreClient::new(memory.db_client, "org");
    let pinned = store
        .observation_snapshot(TemporalContextQuery::default())
        .await
        .expect("snapshot")
        .with_window(None, Some("2099-01-01"), None, "recorded Cobalt")
        .expect("range");
    let result = pinned
        .read_sources(
            &PolicyTagVisibility::new(vec![]),
            &["src_missing".into(), receipt.source_id.clone()],
        )
        .await
        .expect("read");
    let window = result.effective_window.expect("applied");
    assert_eq!(window.axis, Some(WindowAxis::Recording));
    assert!(window.inferred);
    assert_eq!(result.selection[0], None);
    assert_eq!(
        result.selection[1].as_ref().expect("visible").source_id,
        receipt.source_id
    );
    assert!(
        result
            .limitations
            .contains(&SourceLimitation::UnversionedSources)
    );
}
