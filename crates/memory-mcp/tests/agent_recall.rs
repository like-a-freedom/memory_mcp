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
        TemporalContextQuery {
            valid_at: valid.map(|s| s.parse().expect("valid time")),
            known_at: known.map(|s| s.parse().expect("knowledge time")),
            known_revision: None,
        },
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
    use memory_mcp::memory::api::{
        PolicyTagVisibility, recall_observation, remember_observation, search_observations,
    };
    use memory_mcp::storage::EpisodeStoreClient;
    let memory = tied_clock().await;
    let receipt = remember_observation(&memory.service, "Cobalt acquisition", None)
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
async fn missing_creation_revision_does_not_invent_a_recording_time() {
    use memory_mcp::memory::api::{PolicyTagVisibility, recall_observation, remember_observation};
    use memory_mcp::storage::EpisodeStoreClient;
    let memory = common::TestMemory::new(false).await;
    let receipt = remember_observation(&memory.service, "Legacy inventory", None)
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
}

#[tokio::test]
async fn pinned_sources_ignore_future_alias_and_distractors_on_both_paths() {
    use memory_mcp::memory::api::{
        PolicyTagVisibility, SubjectMatch, recall_observation, remember_observation,
        search_observations,
    };
    use memory_mcp::storage::EpisodeStoreClient;
    let memory = common::TestMemory::new(false).await;
    let first = remember_observation(&memory.service, "Cobalt acquisition", None)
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
    assert!(matches!(current.subject, SubjectMatch::Resolved { .. }));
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
        remember_observation, search_observations,
    };
    use memory_mcp::storage::EpisodeStoreClient;
    let memory = common::TestMemory::new(false).await;
    let receipt = remember_observation(&memory.service, "Cobalt acquisition", None)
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
        PolicyTagVisibility, WindowAxis, recall_observation, remember_observation,
        search_observations,
    };
    use memory_mcp::storage::EpisodeStoreClient;
    let memory = tied_clock().await;
    let receipt = remember_observation(&memory.service, "Cobalt acquisition", None)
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
