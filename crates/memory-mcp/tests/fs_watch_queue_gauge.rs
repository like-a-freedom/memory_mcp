#![cfg(all(feature = "fs-watch", feature = "prometheus"))]

use chrono::Utc;
use memory_mcp::config::fs_watch::FsWatchConfig;
use memory_mcp::service::MemoryService;
use memory_mcp::storage::inbox_revision_store::new_revision_record;
use memory_mcp::storage::{DbClient, InboxRevisionStoreClient, SurrealDbClient};
use std::sync::Arc;

#[tokio::test]
async fn queue_gauge_tracks_runtime_backlog_after_processing() {
    let metrics = metrics_exporter_prometheus::PrometheusBuilder::new()
        .install_recorder()
        .expect("recorder");
    let db = Arc::new(
        SurrealDbClient::connect_in_memory("queue_gauge", "org", "warn")
            .await
            .expect("connect"),
    );
    db.apply_migrations("org").await.expect("migrations");
    let store = InboxRevisionStoreClient::new(db.clone(), "org".into());
    for (name, hash) in [("a", "aaa"), ("b", "bbb")] {
        let t_ref = Utc::now();
        let lineage = format!("fs:{name}.md");
        let episode = memory_mcp::service::deterministic_episode_id_v2(
            "document",
            &format!("{lineage}:{hash}"),
            t_ref,
        );
        let record = new_revision_record(
            lineage,
            format!("{name}.md"),
            hash.into(),
            "document".into(),
            t_ref,
            format!("content {name}"),
            episode,
            t_ref,
        );
        store.discover_prepared(&record).await.expect("discover");
    }
    let inbox = tempfile::tempdir().expect("inbox");
    let service =
        MemoryService::new(db.clone(), "org".into(), "warn".into(), 50, 100).expect("service");
    let runtime = service
        .start_fs_watch(FsWatchConfig {
            inbox: inbox.path().into(),
        })
        .await
        .expect("start");
    assert!(
        metrics.render().contains("memory_fs_watch_queue_depth 2"),
        "initial backlog must include both rows"
    );
    tokio::time::timeout(std::time::Duration::from_secs(15), async {
        loop {
            let completed = db.query("SELECT count() AS count FROM inbox_revision WHERE state = 'processed' GROUP ALL", None, "org").await.expect("count completed");
            let completed = completed.as_array().and_then(|rows| rows.first()).and_then(|row| row.get("count")).and_then(|value| value.as_u64()).unwrap_or(0);
            if completed == 2 && store.queue_depth().await.expect("depth") == 0
                && metrics.render().contains("memory_fs_watch_queue_depth 0")
            {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("gauge should refresh after backlog drains");
    runtime.shutdown().await;
}
