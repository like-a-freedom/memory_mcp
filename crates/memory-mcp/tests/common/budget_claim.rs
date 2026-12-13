use super::common;
use memory_mcp::service::MemoryService;
use memory_mcp::storage::{DbClient, SurrealDbClient};
use std::sync::Arc;

pub async fn budget_claim() -> (Arc<SurrealDbClient>, MemoryService, String) {
    let tm = common::TestMemory::new(false).await;
    let service = common::exposing_claims(tm.service).expect("projection");
    let db = tm.db_client;
    common::ingest_lineage_episode(
        &service,
        &db,
        "episode:budget",
        "budget:revision1",
        "fs:budget",
        "subject: Atlas; dimension: budget; value: 20",
        "2026-02-01T00:00:00Z".parse().expect("start"),
    )
    .await;
    let ids = db
        .query(
            "SELECT VALUE public_id FROM agent_assertion_identity",
            None,
            "org",
        )
        .await
        .expect("public claim");
    assert_eq!(ids.as_array().expect("array").len(), 1);
    (db, service, ids[0].as_str().expect("public id").to_owned())
}
