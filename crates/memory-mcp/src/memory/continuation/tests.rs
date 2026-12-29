//! Integration scenarios with an embedded database and controlled handle faults.
use super::*;
use crate::memory::api::{RememberAuthority, RememberBatch, remember_batch};
use crate::memory::episode_store::AgentItemOutcome;
use crate::service::MemoryService;
use crate::storage::{DbClient, SurrealDbClient};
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
    async fn authorize(&self) -> Result<(), MemoryError> {
        Ok(())
    }
}

async fn first_page() -> (RecallPages, SourcePage, String) {
    let db = Arc::new(
        SurrealDbClient::connect_in_memory_with_namespaces(
            &format!("continuation_{}", uuid::Uuid::new_v4().simple()),
            &["org".to_owned()],
            "warn",
        )
        .await
        .expect("connect"),
    );
    db.apply_migrations("org").await.expect("migrations");
    let service = MemoryService::new(db, "org".into(), "warn".into(), 50, 100).expect("service");
    let content = "a".repeat(400);
    let outcomes = remember_batch(
        &service,
        &Local,
        &RememberBatch {
            items: vec![content.as_str().into()],
            idempotency_key: None,
        },
    )
    .await
    .expect("remember");
    let [AgentItemOutcome::Stored(id)] = outcomes.as_slice() else {
        panic!("expected stored source")
    };
    let pages = RecallPages::new(EpisodeStoreClient::from(&service));
    let access = PolicyTagVisibility::new(vec![]);
    let first = pages
        .addressed(
            "local",
            &access,
            std::slice::from_ref(id),
            RecallDetail::Brief,
        )
        .await
        .expect("first page");
    (pages, first, content)
}

fn fail_snapshot_once(pages: &mut RecallPages, token: String, error: MemoryError) {
    let handles = std::mem::replace(&mut pages.handles, Handles::local(Instant::now));
    let Handles::Local(local) = handles else {
        panic!("local handles")
    };
    pages.handles = Handles::Controlled {
        local,
        fault: tokio::sync::Mutex::new(Some((token, error))),
    };
}

#[tokio::test]
async fn snapshot_lookup_timeout_preserves_cursor_for_retry() {
    let (mut pages, first, content) = first_page().await;
    let access = PolicyTagVisibility::new(vec![]);
    let cursor = first.cursor.as_ref().expect("cursor");
    fail_snapshot_once(
        &mut pages,
        first.snapshot.clone(),
        MemoryError::DatabaseTimeout,
    );

    let failure = pages
        .resume("local", &access, cursor)
        .await
        .err()
        .expect("timeout");
    assert!(
        matches!(failure, MemoryError::DatabaseTimeout),
        "{failure:?}"
    );
    let second = pages.resume("local", &access, cursor).await.expect("retry");
    assert_eq!(first.read.snapshot, second.read.snapshot);
    assert_eq!(
        format!(
            "{}{}",
            first.read.selection[0].as_ref().expect("first").content,
            second.read.selection[0].as_ref().expect("second").content
        ),
        content
    );
}

#[tokio::test]
async fn snapshot_lookup_preserves_storage_failure() {
    let (mut pages, first, _) = first_page().await;
    fail_snapshot_once(
        &mut pages,
        first.snapshot,
        MemoryError::Storage("injected".into()),
    );
    let failure = pages
        .resume(
            "local",
            &PolicyTagVisibility::new(vec![]),
            first.cursor.as_deref().expect("cursor"),
        )
        .await
        .err()
        .expect("storage error");
    assert!(
        matches!(failure, MemoryError::Storage(ref message) if message == "injected"),
        "{failure:?}"
    );
}

#[tokio::test]
async fn snapshot_lookup_preserves_unrelated_validation_failure() {
    let (mut pages, first, _) = first_page().await;
    fail_snapshot_once(
        &mut pages,
        first.snapshot,
        MemoryError::Validation("snapshot_invalidated".into()),
    );
    let failure = pages
        .resume(
            "local",
            &PolicyTagVisibility::new(vec![]),
            first.cursor.as_deref().expect("cursor"),
        )
        .await
        .err()
        .expect("validation error");
    assert!(
        matches!(failure, MemoryError::Validation(ref message) if message == "snapshot_invalidated"),
        "{failure:?}"
    );
}
