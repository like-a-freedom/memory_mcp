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
