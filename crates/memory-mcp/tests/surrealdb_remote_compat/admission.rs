//! Exercise admission through independent connections to the same tenant namespace.
use super::isolated_remote_config;
use memory_mcp::MemoryError;
use memory_mcp::http::app_sessions::store::AppSessionStore;
use memory_mcp::http::config::DEFAULT_TASK_QUEUE_CAPACITY;
use memory_mcp::storage::{BoundDbClient, DbClient, SurrealDbClient};
use serde_json::json;
use std::sync::Arc;

async fn independent_writers(schema: &[&str]) -> [Arc<BoundDbClient>; 2] {
    let (config, _) = isolated_remote_config();
    let namespace = config.namespace.as_str();
    let first = SurrealDbClient::connect(&config)
        .await
        .expect("first connection");
    for ddl in schema {
        first
            .query(ddl, None, namespace)
            .await
            .expect("tenant schema");
    }
    let second = SurrealDbClient::connect(&config)
        .await
        .expect("second connection");
    [first, second].map(|db| Arc::new(BoundDbClient::new(Arc::new(db), namespace.to_owned())))
}

async fn race_for_slot<T: std::fmt::Debug>(
    left: impl Future<Output = Result<T, MemoryError>>,
    right: impl Future<Output = Result<T, MemoryError>>,
    expected: &str,
) -> T {
    use MemoryError::Conflict;
    let results = tokio::time::timeout(std::time::Duration::from_secs(20), async {
        tokio::join!(left, right)
    })
    .await
    .expect("both writers completed");
    match results {
        (Ok(winner), Err(Conflict(reason))) | (Err(Conflict(reason)), Ok(winner))
            if reason == expected =>
        {
            winner
        }
        other => panic!("expected one admission and one {expected} refusal, got {other:?}"),
    }
}

#[tokio::test]
#[ignore = "requires an isolated loopback SurrealDB 4 server"]
async fn independent_task_writers_share_the_last_queue_slot() {
    use memory_mcp::http::tasks::{DurableTaskTestDriver, state::TASK_KIND_REMEMBER};

    let [first, second] = independent_writers(&[
        include_str!("../../migrations/041_tenant_tasks.surql"),
        include_str!("../../migrations/042_tenant_change_event.surql"),
        include_str!("../../migrations/043_tenant_task_unique_fingerprint.surql"),
        include_str!("../../migrations/045_tenant_task_kind.surql"),
    ])
    .await
    .map(|db| DurableTaskTestDriver::new(db, "tenant".into()));
    for slot in 1..DEFAULT_TASK_QUEUE_CAPACITY {
        first
            .enqueue(TASK_KIND_REMEMBER, &format!("existing-{slot}"), json!({}))
            .await
            .expect("queue has space");
    }

    let winner = race_for_slot(
        first.enqueue(TASK_KIND_REMEMBER, "left", json!({})),
        second.enqueue(TASK_KIND_REMEMBER, "right", json!({})),
        "task queue capacity reached",
    )
    .await;
    assert!(second.load(&winner).await.expect("read winner").is_some());

    let task = first
        .claim_next_due("worker")
        .await
        .expect("claim")
        .expect("task");
    first
        .complete_fenced(&task, json!({}), false)
        .await
        .expect("complete");
    second
        .enqueue(TASK_KIND_REMEMBER, "replacement", json!({}))
        .await
        .expect("freed slot");
}

#[tokio::test]
#[ignore = "requires an isolated loopback SurrealDB 4 server"]
async fn independent_session_writers_share_the_last_open_slot() {
    race_session_writers(AppSessionStore::with_outbox).await;
}

#[tokio::test]
#[ignore = "requires an isolated loopback SurrealDB 4 server"]
async fn independent_session_writers_share_capacity_without_subscriptions() {
    race_session_writers(std::convert::identity).await;
}

async fn race_session_writers(configure: impl Fn(AppSessionStore) -> AppSessionStore) {
    let [first, second] = independent_writers(&[
        include_str!("../../migrations/040_app_sessions.surql"),
        include_str!("../../migrations/042_tenant_change_event.surql"),
    ])
    .await
    .map(|db| configure(AppSessionStore::new(db)));
    first
        .open_with_limit("tenant", "lifecycle", json!({}), 2)
        .await
        .expect("first slot");

    let (winner, _) = race_for_slot(
        first.open_with_limit("tenant", "lifecycle", json!({}), 2),
        second.open_with_limit("tenant", "lifecycle", json!({}), 2),
        "app_session_cap_reached",
    )
    .await;
    assert!(
        second
            .load("tenant", &winner)
            .await
            .expect("read winner")
            .is_some()
    );
    first.close("tenant", &winner).await.expect("close");
    second
        .open_with_limit("tenant", "lifecycle", json!({}), 2)
        .await
        .expect("freed slot");
}
