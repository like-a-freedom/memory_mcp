mod common;

use memory_mcp::models::{
    AccessPayload, AssembleContextRequest, ContextAssemblyResult, SnapshotEvidenceStatus,
    TemporalContextQuery,
};
use memory_mcp::service::memory_container_shims::memory_capabilities_assemble_context::AssembleContextCapability;
use memory_mcp::storage::DbClient;

async fn audit(memory: &common::TestMemory, tags: Option<Vec<String>>) -> ContextAssemblyResult {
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
            access: Some(AccessPayload {
                allowed_tags: tags,
                ..Default::default()
            }),
            compact: false,
        },
        TemporalContextQuery {
            valid_at: Some("2026-09-01T00:00:00Z".parse().expect("as of")),
            ..Default::default()
        },
    )
    .await
    .expect("snapshot")
}

#[tokio::test]
async fn explicit_empty_grants_exclude_private_counterevidence() {
    let mut memory = common::TestMemory::new(false).await;
    memory.service = common::exposing_claims(memory.service).expect("evidence");
    for (id, value) in [("base", 30), ("challenge", 55)] {
        common::ingest_lineage_episode(
            &memory.service,
            &memory.db_client,
            &format!("episode:{id}"),
            id,
            id,
            &format!("subject: Atlas; dimension: budget; value: {value}"),
            "2026-04-01T00:00:00Z".parse().expect("observed"),
        )
        .await;
    }
    memory
        .db_client
        .query(
            "UPDATE fact SET policy_tags = ['private'] WHERE source_episode = 'episode:challenge'",
            None,
            "org",
        )
        .await
        .expect("restrict");
    let unrestricted = audit(&memory, None).await;
    assert!(
        unrestricted
            .items
            .iter()
            .any(|i| i.evidence_status == Some(SnapshotEvidenceStatus::Conflicting))
    );
    let granted = audit(&memory, Some(vec!["private".into()])).await;
    assert_eq!(granted, unrestricted);
    let public = audit(&memory, Some(vec!["public".into()])).await;
    assert_eq!(public.items.len(), 1);
    assert_eq!(
        public.items[0].evidence_status,
        Some(SnapshotEvidenceStatus::Current)
    );
    let untagged = audit(&memory, Some(vec![])).await;
    assert_eq!(untagged, public);
}
