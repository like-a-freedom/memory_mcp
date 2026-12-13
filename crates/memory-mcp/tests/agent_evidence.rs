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

#[tokio::test]
async fn hidden_candidates_are_indistinguishable_from_absence_at_scan_limit() {
    let memory = common::TestMemory::new(false).await;
    common::seed_fact_at(
        &memory.service,
        "base",
        "Atlas budget 30",
        "2026-03-01T00:00:00Z".parse().expect("start"),
    )
    .await;
    let absent = audit(&memory, Some(vec![])).await;
    assert_eq!(absent.items.len(), 1);
    // Keep the head and all public evidence identical in the two fixtures.
    let revision = absent
        .metadata
        .as_ref()
        .expect("snapshot")
        .snapshot
        .known_revision;
    memory
        .db_client
        .query(
            "FOR $i IN 0..251 {
            CREATE type::record('fact', $i) CONTENT {
                fact_id: 'fact:' + <string>$i, fact_type: 'note', content: 'Atlas budget 55',
                quote: 'Atlas budget 55', source_episode: 'episode:restricted',
                t_valid: d'2026-04-01T00:00:00Z', t_ingested: d'2026-04-01T00:00:00Z',
                confidence: 0.9, entity_links: [], policy_tags: ['private'],
                provenance: { ingestion_method: 'manual' }, known_revision: $revision
            };
        };",
            Some(serde_json::json!({"revision":revision})),
            "org",
        )
        .await
        .expect("seed hidden facts");
    let hidden = audit(&memory, Some(vec![])).await;
    assert_eq!(hidden, absent);
}

#[tokio::test]
async fn hidden_episodes_do_not_displace_raw_evidence_or_signal_truncation() {
    let memory = common::TestMemory::new(false).await;
    memory_mcp::memory::api::remember_observation(&memory.service, "Atlas budget 30", None)
        .await
        .expect("remember");
    let absent = audit(&memory, Some(vec![])).await;
    assert_eq!(absent.items.len(), 1);
    let revision = absent
        .metadata
        .as_ref()
        .expect("snapshot")
        .snapshot
        .known_revision;
    memory.db_client.query(
        "FOR $i IN 0..251 {
            CREATE type::record('episode', $i) CONTENT {
                episode_id: 'episode:' + <string>$i, source_type: 'observation', source_id: <string>$i,
                content: 'Atlas budget 55', t_ref: d'2026-04-01T00:00:00Z',
                t_ingested: d'2026-04-01T00:00:00Z', policy_tags: ['private'], known_revision: $revision
            };
        };",Some(serde_json::json!({"revision":revision})),"org").await.expect("seed hidden episodes");
    let hidden = audit(&memory, Some(vec![])).await;
    assert_eq!(hidden, absent);
}
