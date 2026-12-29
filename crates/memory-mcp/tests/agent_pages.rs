#[path = "common/observation.rs"]
mod observation;
use observation::store_observation;
mod common;

use memory_mcp::memory::api::{PolicyTagVisibility, RecallDetail, RecallPages};
use memory_mcp::storage::{DbClient, EpisodeStoreClient};

#[tokio::test]
async fn discovery_continuation_keeps_the_original_lead_and_its_limitations() {
    use memory_mcp::memory::api::{RecallRequest, RecallSelector, SourceLimitation};
    let memory = common::TestMemory::new(false).await;
    let text = format!("Cobalt diary. {}", "A lengthy entry. ".repeat(24));
    let source = store_observation(&memory.service, &text)
        .await
        .expect("store");
    let pages = RecallPages::new(EpisodeStoreClient::from(&memory.service));
    let tags = PolicyTagVisibility::new(vec![]);
    let first = pages
        .recall(
            "local",
            &tags,
            RecallRequest::Select {
                selector: RecallSelector::Hints {
                    query: None,
                    hints: "Cobalt diary archive".into(),
                },
                detail: RecallDetail::Brief,
                boundary: None.into(),
                window: None,
            },
        )
        .await
        .expect("first page");
    store_observation(&memory.service, "Cobalt diary archive")
        .await
        .expect("later entry");

    let end = pages
        .resume("local", &tags, &first.cursor.expect("continuation"))
        .await
        .expect("resume");

    let item = end.read.selection[0].as_ref().expect("continued lead");
    assert_eq!(item.source_id, source.source_id);
    assert_eq!(item.content, text.chars().skip(300).collect::<String>());
    assert!(item.partial_match);
    assert!(
        end.read
            .limitations
            .contains(&SourceLimitation::SearchHints)
    );
    assert_eq!(end.cursor, None);
}

#[tokio::test]
async fn migrated_source_resumes_without_a_fabricated_recording_time() {
    let memory = common::TestMemory::new(false).await;
    let content = "Zephyr legacy ".repeat(24);
    let source = store_observation(&memory.service, &content).await.unwrap();
    memory
        .db_client
        .query("UPDATE episode SET known_revision=NONE", None, "org")
        .await
        .unwrap();
    let pages = RecallPages::new(EpisodeStoreClient::from(&memory.service));
    let tags = PolicyTagVisibility::new(vec![]);
    let first = pages
        .addressed("local", &tags, &[source.source_id], RecallDetail::Brief)
        .await
        .unwrap();
    let second = pages
        .resume("local", &tags, &first.cursor.unwrap())
        .await
        .unwrap();
    let start = first.read.selection[0].as_ref().unwrap();
    let end = second.read.selection[0].as_ref().unwrap();
    assert_eq!(format!("{}{}", start.content, end.content), content);
    assert!(start.recorded_at.is_none() && end.recorded_at.is_none());
}

#[tokio::test]
async fn unicode_cursor_ignores_later_inserts_and_reconstructs_each_scalar_once() {
    let memory = common::TestMemory::new(false).await;
    let original = "🔍е\u{301}🦀".repeat(140);
    let source = store_observation(&memory.service, &original)
        .await
        .expect("store");
    let pages = RecallPages::new(EpisodeStoreClient::from(&memory.service));
    let tags = PolicyTagVisibility::new(vec![]);
    let first = pages
        .addressed("local", &tags, &[source.source_id], RecallDetail::Brief)
        .await
        .expect("first");
    let cursor = first.cursor.expect("more");
    assert!(!cursor.contains("🔍"));
    store_observation(&memory.service, "late arrival")
        .await
        .expect("insert");
    let second = pages.resume("local", &tags, &cursor).await.expect("resume");
    assert_eq!(first.read.snapshot, second.read.snapshot);
    assert_eq!(first.snapshot, second.snapshot);
    assert_eq!(second.cursor, None);
    let start = &first.read.selection[0].as_ref().expect("start").content;
    let end = &second.read.selection[0].as_ref().expect("end").content;
    assert_eq!(format!("{start}{end}"), original);
}

#[tokio::test]
async fn withdrawn_target_and_foreign_cursor_fail_like_an_unknown_cursor() {
    use memory_mcp::memory::api::WithdrawalStore;
    let memory = common::TestMemory::new(false).await;
    let source = store_observation(&memory.service, &"a".repeat(400))
        .await
        .expect("store");
    let store = EpisodeStoreClient::from(&memory.service);
    let pages = RecallPages::new(store.clone());
    let tags = PolicyTagVisibility::new(vec![]);
    let first = pages
        .addressed(
            "local",
            &tags,
            std::slice::from_ref(&source.source_id),
            RecallDetail::Brief,
        )
        .await
        .expect("first");
    let token = first.cursor.expect("more");
    let foreign = pages
        .resume("someone", &tags, &token)
        .await
        .err()
        .expect("foreign");
    let unknown = pages
        .resume("local", &tags, "absent")
        .await
        .err()
        .expect("unknown");
    store
        .withdraw(&source.source_id, "retired", &[])
        .await
        .expect("retire");
    let withdrawn = pages
        .resume("local", &tags, &token)
        .await
        .err()
        .expect("withdrawn");
    assert_eq!(foreign.to_string(), unknown.to_string());
    assert_eq!(withdrawn.to_string(), unknown.to_string());
    assert!(withdrawn.to_string().contains("cursor_invalidated"));
}

#[tokio::test]
async fn snapshot_refinement_does_not_advance_the_knowledge_boundary() {
    let memory = common::TestMemory::new(false).await;
    let original = store_observation(&memory.service, "first")
        .await
        .expect("store");
    let pages = RecallPages::new(EpisodeStoreClient::from(&memory.service));
    let tags = PolicyTagVisibility::new(vec![]);
    let first = pages
        .addressed("local", &tags, &[original.source_id], RecallDetail::Brief)
        .await
        .expect("first");
    let late = store_observation(&memory.service, "later")
        .await
        .expect("insert");
    let refined = pages
        .refine(
            "local",
            &tags,
            &first.snapshot,
            &[late.source_id],
            RecallDetail::Full,
        )
        .await
        .expect("refine");
    assert_eq!(refined.read.snapshot, first.read.snapshot);
    assert_eq!(refined.read.selection, vec![None]);
}

#[tokio::test]
async fn addressed_page_rejects_an_unbounded_reference_list_before_lookup() {
    let memory = common::TestMemory::new(false).await;
    let pages = RecallPages::new(EpisodeStoreClient::from(&memory.service));
    let ids = vec!["src_missing".to_owned(); 65];
    let result = pages
        .addressed(
            "local",
            &PolicyTagVisibility::new(vec![]),
            &ids,
            RecallDetail::Brief,
        )
        .await;
    std::assert_matches!(result.err(), Some(memory_mcp::MemoryError::Validation(_)));
}

#[tokio::test]
async fn discovery_ranking_ignores_the_vocabulary_of_inaccessible_sources() {
    use memory_mcp::memory::api::{RecallRequest, RecallSelector};
    let memory = common::TestMemory::new(false).await;
    let linen = store_observation(&memory.service, "Gallery linen exhibit.")
        .await
        .expect("linen");
    let silk = store_observation(&memory.service, "Gallery silk exhibit.")
        .await
        .expect("silk");
    store_observation(&memory.service, "Private gallery silk exhibit.")
        .await
        .expect("restricted");
    memory.db_client.query(
        "UPDATE episode SET policy_tags=['private'] WHERE content='Private gallery silk exhibit.'",
        None,"org").await.expect("restrict");
    let pages = RecallPages::new(EpisodeStoreClient::from(&memory.service));

    let page = pages
        .recall(
            "local",
            &PolicyTagVisibility::new(vec![]),
            RecallRequest::Select {
                selector: RecallSelector::Hints {
                    query: None,
                    hints: "silk linen gallery exhibit".into(),
                },
                detail: RecallDetail::Overview,
                boundary: None.into(),
                window: None,
            },
        )
        .await
        .expect("discovery");

    let ids = page
        .read
        .selection
        .iter()
        .flatten()
        .map(|s| s.source_id.as_str())
        .collect::<Vec<_>>();
    // Both visible mentions carry equal weight. Counting the restricted
    // one would make the older fabric look rarer and reverse their order.
    assert_eq!(ids, [silk.source_id, linen.source_id]);
}

#[tokio::test]
async fn query_previews_show_only_positions_authorized_for_this_read() {
    let memory = common::TestMemory::new(false).await;
    store_observation(&memory.service, "Lantern private")
        .await
        .expect("store");
    memory
        .db_client
        .query(
            "UPDATE episode SET policy_tags=['private'] WHERE content='Lantern private'",
            None,
            "org",
        )
        .await
        .expect("restrict");
    let public = store_observation(&memory.service, "Lantern public")
        .await
        .expect("store");
    store_observation(&memory.service, &"Lantern ".repeat(175))
        .await
        .expect("store");
    let pages = RecallPages::new(EpisodeStoreClient::from(&memory.service));
    let first = pages
        .search(
            "local",
            &PolicyTagVisibility::new(vec![]),
            "Lantern",
            RecallDetail::Standard,
            None,
        )
        .await
        .expect("page");
    assert_eq!(first.other_matches.len(), 1);
    assert_eq!(first.other_matches[0].source_id, public.source_id);
}

#[tokio::test]
async fn cursor_rechecks_grants_for_already_consumed_positions() {
    let memory = common::TestMemory::new(false).await;
    let private = store_observation(&memory.service, "earlier")
        .await
        .expect("store");
    memory
        .db_client
        .query(
            "UPDATE episode SET policy_tags=['private'] WHERE content='earlier'",
            None,
            "org",
        )
        .await
        .expect("restrict source");
    let public = store_observation(&memory.service, &"z".repeat(400))
        .await
        .expect("store");
    let pages = RecallPages::new(EpisodeStoreClient::from(&memory.service));
    let first = pages
        .addressed(
            "local",
            &PolicyTagVisibility::new(vec!["private".into()]),
            &[private.source_id, public.source_id],
            RecallDetail::Brief,
        )
        .await
        .expect("first");
    assert!(first.read.selection[0].is_some());
    let result = pages
        .resume(
            "local",
            &PolicyTagVisibility::new(vec![]),
            &first.cursor.expect("more"),
        )
        .await;
    std::assert_matches!(
        result.err(),Some(memory_mcp::MemoryError::Validation(code)) if code=="cursor_invalidated"
    );
}

#[tokio::test]
async fn expired_snapshot_invalidates_a_still_live_cursor() {
    use std::sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    };
    use std::time::{Duration, Instant};
    let memory = common::TestMemory::new(false).await;
    let source = store_observation(&memory.service, &"a".repeat(400))
        .await
        .expect("store");
    let elapsed = Arc::new(AtomicU64::new(0));
    let clock = Arc::clone(&elapsed);
    let start = Instant::now();
    let pages = RecallPages::with_clock(EpisodeStoreClient::from(&memory.service), move || {
        start + Duration::from_secs(clock.fetch_add(1, Ordering::Relaxed))
    });
    let tags = PolicyTagVisibility::new(vec![]);
    let first = pages
        .addressed("local", &tags, &[source.source_id], RecallDetail::Brief)
        .await
        .expect("first");
    elapsed.store(900, Ordering::Relaxed);
    let error = pages
        .resume("local", &tags, first.cursor.as_deref().expect("cursor"))
        .await
        .err()
        .expect("expired snapshot");
    assert!(
        matches!(error, memory_mcp::MemoryError::Validation(ref code) if code == "cursor_invalidated")
    );
}

#[tokio::test]
async fn expiry_and_rebinding_invalidate_both_handles_even_in_same_named_namespace() {
    use std::{
        sync::{
            Arc,
            atomic::{AtomicU64, Ordering},
        },
        time::{Duration, Instant},
    };
    let memory = common::TestMemory::new(false).await;
    let source = store_observation(&memory.service, &"a".repeat(400))
        .await
        .expect("store");
    let store = EpisodeStoreClient::from(&memory.service);
    let elapsed = Arc::new(AtomicU64::new(0));
    let now = Instant::now();
    let clock = elapsed.clone();
    let pages = RecallPages::with_clock(store.clone(), move || {
        now + Duration::from_secs(clock.load(Ordering::Relaxed))
    });
    let tags = PolicyTagVisibility::new(vec![]);
    let ids = [source.source_id];
    let first = pages
        .addressed("local", &tags, &ids, RecallDetail::Brief)
        .await
        .expect("first");
    let cursor = first.cursor.expect("more");
    let rebound = RecallPages::new(store);
    let stale = rebound
        .resume("local", &tags, &cursor)
        .await
        .err()
        .expect("rebound cursor");
    let old = rebound
        .refine("local", &tags, &first.snapshot, &ids, RecallDetail::Full)
        .await
        .err()
        .expect("rebound snapshot");
    elapsed.store(899, Ordering::Relaxed);
    pages
        .resume("local", &tags, &cursor)
        .await
        .expect("last valid second");
    pages
        .refine("local", &tags, &first.snapshot, &ids, RecallDetail::Brief)
        .await
        .expect("snapshot remains valid until expiry");
    elapsed.store(900, Ordering::Relaxed);
    let expired = pages
        .resume("local", &tags, &cursor)
        .await
        .err()
        .expect("expired cursor");
    let invalid = pages
        .refine("local", &tags, &first.snapshot, &ids, RecallDetail::Brief)
        .await
        .err()
        .expect("expired snapshot");
    elapsed.store(901, Ordering::Relaxed);
    let after = pages
        .resume("local", &tags, &cursor)
        .await
        .err()
        .expect("cursor stays expired");
    assert_eq!(after.to_string(), stale.to_string());
    assert_eq!(expired.to_string(), stale.to_string());
    assert_eq!(invalid.to_string(), old.to_string());
    assert!(invalid.to_string().contains("snapshot_invalidated"));
}

struct Local;
#[async_trait::async_trait]
impl memory_mcp::memory::api::RememberAuthority for Local {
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

#[tokio::test]
async fn query_cursor_ignores_legacy_mentions_and_insert_and_replays_identically() {
    use memory_mcp::memory::api::{RememberBatch, remember_batch};
    use memory_mcp::memory::episode_store::AgentItemOutcome::Stored;
    let memory = common::TestMemory::new(false).await;
    let text = format!("Atlas {}", "🦀".repeat(500));
    let receipts = remember_batch(
        &memory.service,
        &Local,
        &RememberBatch {
            items: vec!["Atlas earlier".into(), text.as_str().into()],
            idempotency_key: None,
        },
    )
    .await
    .expect("store");
    let [Stored(earlier), Stored(later)] = receipts.as_slice() else {
        panic!("receipts")
    };
    let pages = RecallPages::new(EpisodeStoreClient::from(&memory.service));
    let tags = PolicyTagVisibility::new(vec![]);
    let first = pages
        .search("local", &tags, "Atlas", RecallDetail::Brief, None)
        .await
        .expect("first");
    let token = first.cursor.expect("more");
    let [Some(head)] = first.read.selection.as_slice() else {
        panic!("first fragment")
    };
    assert_eq!(&head.source_id, later);
    memory.db_client.query(
        "LET $episode = (SELECT VALUE episode_id FROM agent_source_identity WHERE public_id=$public)[0];
         CREATE event_projection_job:old SET job_id='old',episode_id=$episode,processing_version=1,
         status='completed',mentions=[[0,5]],origin_kind='unknown',created_at='2026-01-01T00:00:00Z'",
        Some(serde_json::json!({"public":later})), "org",
    ).await.expect("seed retained offsets");
    store_observation(&memory.service, "Atlas new")
        .await
        .expect("insert");
    let next = pages.resume("local", &tags, &token).await.expect("next");
    let replay = pages.resume("local", &tags, &token).await.expect("replay");
    assert_eq!(next.read.selection, replay.read.selection);
    let [Some(tail), Some(last)] = next.read.selection.as_slice() else {
        panic!("pinned order")
    };
    assert_eq!(&tail.source_id, later);
    assert_eq!(&last.source_id, earlier);
    assert_eq!(format!("{}{}", head.content, tail.content), text);
    assert!(next.cursor.is_none());
    let refined = pages
        .search(
            "local",
            &tags,
            "Atlas",
            RecallDetail::Full,
            Some(&first.snapshot),
        )
        .await
        .expect("refine");
    assert_eq!(refined.read.selection.len(), 2);
}

#[tokio::test]
async fn changed_attribution_invalidates_a_cursor_even_when_the_text_is_identical() {
    let memory = common::TestMemory::new(false).await;
    let parent = store_observation(&memory.service, "earlier")
        .await
        .expect("basis");
    let source = store_observation(&memory.service, &"a".repeat(400))
        .await
        .expect("report");
    let pages = RecallPages::new(EpisodeStoreClient::from(&memory.service));
    let tags = PolicyTagVisibility::new(vec![]);
    let first = pages
        .addressed(
            "local",
            &tags,
            std::slice::from_ref(&source.source_id),
            RecallDetail::Brief,
        )
        .await
        .expect("first");
    memory
        .db_client
        .query(
            "CREATE agent_source_dependency SET source_id=$report, target_source_id=$basis",
            Some(serde_json::json!({"report":source.source_id,"basis":parent.source_id})),
            "org",
        )
        .await
        .expect("simulate changed attribution");
    let result = pages
        .resume("local", &tags, &first.cursor.expect("more"))
        .await;
    std::assert_matches!(
        result.err(),Some(memory_mcp::MemoryError::Validation(code)) if code=="cursor_invalidated"
    );
}

#[cfg(all(feature = "streamable-http", feature = "test-fixtures"))]
#[tokio::test]
async fn replica_cursor_resumes_in_same_tenant_until_issuing_runtime_eviction() {
    use memory_mcp::http::{
        config::HttpConfig, leases::migration::CURRENT_SCHEMA_VERSION, registry::RegistryHandle,
        test_state::HttpStateTestBuilder,
    };
    use memory_mcp::tenancy::api::{TenantLifecycleStatus, TenantRuntimeSpec};
    let registry = RegistryHandle::in_memory_with_default_mem_engine().await;
    let mut config = HttpConfig::default_for_test();
    config.runtime_idle_ttl = std::time::Duration::ZERO;
    use memory_mcp::http::leases::migration::{ApplyMigrations, SurrealTenantMigrations};
    let migrations =
        SurrealTenantMigrations::new(registry.tenant_engine_optional().expect("engine").clone());
    for ns in ["tns_alpha", "tns_beta"] {
        migrations
            .ensure_namespace(ns, "memory")
            .await
            .expect("namespace");
        migrations
            .apply_migrations(ns, "memory")
            .await
            .expect("provision");
    }
    let a = HttpStateTestBuilder::new()
        .await
        .with_registry(registry.clone())
        .with_config(config)
        .build()
        .await
        .expect("replica a");
    let b = HttpStateTestBuilder::new()
        .await
        .with_registry(registry)
        .build()
        .await
        .expect("replica b");
    let spec = |id: &str| TenantRuntimeSpec {
        tenant_id: format!("ten_{id}"),
        namespace: format!("tns_{id}"),
        database: "memory".into(),
        plan_version: 1,
        schema_version: CURRENT_SCHEMA_VERSION,
        status: TenantLifecycleStatus::Ready,
    };
    let first = a
        .pool
        .acquire_spec_with_limit(&spec("alpha"), 4)
        .await
        .expect("first");
    let second = b
        .pool
        .acquire_spec_with_limit(&spec("alpha"), 4)
        .await
        .expect("second");
    let other = b
        .pool
        .acquire_spec_with_limit(&spec("beta"), 4)
        .await
        .expect("other");
    let tags = PolicyTagVisibility::new(vec![]);
    let mcp = &first.runtime().mcp_service;
    let source = store_observation(mcp.service().as_ref(), &"я".repeat(410))
        .await
        .expect("write");
    let page = mcp
        .recall_pages()
        .addressed("same", &tags, &[source.source_id], RecallDetail::Brief)
        .await
        .expect("first page");
    let cursor = page.cursor.expect("more");
    let peer = second.runtime().mcp_service.recall_pages();
    let next = peer
        .resume("same", &tags, &cursor)
        .await
        .expect("second page");
    assert_eq!(
        next.read.selection[0].as_ref().expect("tail").content,
        "я".repeat(110)
    );
    let denied = other
        .runtime()
        .mcp_service
        .recall_pages()
        .resume("same", &tags, &cursor)
        .await
        .err()
        .expect("wrong namespace");
    let foreign = peer
        .resume("other", &tags, &cursor)
        .await
        .err()
        .expect("wrong owner");
    let stale = mcp.clone();
    drop(first);
    assert_eq!(a.pool.evict_idle().await, 1);
    let expired = peer
        .resume("same", &tags, &cursor)
        .await
        .err()
        .expect("evicted");
    assert_eq!(expired.to_string(), denied.to_string());
    assert_eq!(expired.to_string(), foreign.to_string());
    assert!(expired.to_string().contains("cursor_invalidated"));
    let result = stale
        .recall_pages()
        .addressed("same", &tags, &["src_missing".into()], RecallDetail::Brief)
        .await;
    assert!(
        result.is_err(),
        "a retired runtime must not issue new handles"
    );
}

async fn store_attributed(memory: &common::TestMemory, text: &str, bytes: usize) -> String {
    observation::store_item(
        &memory.service,
        memory_mcp::memory::api::RememberItem {
            source_ref: Some("r".repeat(bytes)),
            interpretation: Some("x".repeat(bytes)),
            ..text.into()
        },
    )
    .await
    .expect("store")
    .source_id
}

#[tokio::test]
async fn complete_attributed_source_keeps_its_last_characters_on_the_first_page() {
    let memory = common::TestMemory::new(false).await;
    let text = format!("{}ok", "\u{1f}".repeat(2706));
    let id = store_attributed(&memory, &text, 8000).await;
    let pages = RecallPages::new(EpisodeStoreClient::from(&memory.service));
    let tags = PolicyTagVisibility::new(vec![]);

    let page = pages
        .addressed("local", &tags, &[id], RecallDetail::Full)
        .await
        .expect("page");

    let payload = memory_mcp::mcp::recall_payload(&page).expect("payload");
    assert!(page.cursor.is_none());
    assert_eq!(payload["items"][0]["content"], text);
    assert!(payload.to_string().len() <= 32768);
}

#[tokio::test]
async fn split_attributed_source_reserves_space_for_the_actual_text_cursor() {
    let memory = common::TestMemory::new(false).await;
    let text = format!("{}ok", "\u{1f}".repeat(2730));
    let id = store_attributed(&memory, &text, 8000).await;
    let pages = RecallPages::new(EpisodeStoreClient::from(&memory.service));
    let tags = PolicyTagVisibility::new(vec![]);

    let first = pages
        .addressed("local", &tags, &[id], RecallDetail::Full)
        .await
        .expect("first page");
    let last = pages
        .resume("local", &tags, first.cursor.as_deref().expect("next"))
        .await
        .expect("last page");

    let payload = memory_mcp::mcp::recall_payload(&first).expect("payload");
    assert!(payload.to_string().len() <= 32768);
    assert!(last.cursor.is_none());
    let prefix = &first.read.selection[0].as_ref().expect("prefix").content;
    let suffix = &last.read.selection[0].as_ref().expect("suffix").content;
    assert_eq!(first.next_source_offset, Some(prefix.chars().count()));
    assert_eq!(format!("{prefix}{suffix}"), text);
}

#[tokio::test]
async fn overview_of_two_short_attributed_texts_does_not_reserve_a_preview_warning() {
    let memory = common::TestMemory::new(false).await;
    let text = "a".repeat(220);
    let id = store_attributed(&memory, &text, 7910).await;
    let pages = RecallPages::new(EpisodeStoreClient::from(&memory.service));
    let tags = PolicyTagVisibility::new(vec![]);

    let page = pages
        .addressed("local", &tags, &[id.clone(), id], RecallDetail::Overview)
        .await
        .expect("page");

    let payload = memory_mcp::mcp::recall_payload(&page).expect("payload");
    assert!(page.cursor.is_none());
    assert_eq!(payload["items"][0]["content"], text);
    assert_eq!(payload["items"][1]["content"], text);
    assert!(
        !page
            .read
            .limitations
            .contains(&memory_mcp::memory::api::SourceLimitation::SourcePreview)
    );
    assert!(payload.to_string().len() <= 32768);
}

#[tokio::test]
async fn overview_keeps_a_preview_warning_on_the_page_that_shows_the_excerpt() {
    use memory_mcp::memory::api::SourceLimitation;
    let memory = common::TestMemory::new(false).await;
    let id = store_attributed(&memory, &"a".repeat(206), 7880).await;
    let long = store_observation(&memory.service, &"l".repeat(301))
        .await
        .expect("store");
    let pages = RecallPages::new(EpisodeStoreClient::from(&memory.service));
    let tags = PolicyTagVisibility::new(vec![]);

    let first = pages
        .addressed(
            "local",
            &tags,
            &[id.clone(), id, long.source_id],
            RecallDetail::Overview,
        )
        .await
        .expect("page");
    let last = pages
        .resume("local", &tags, first.cursor.as_deref().expect("next"))
        .await
        .expect("last page");

    assert_eq!(first.read.selection.len(), 2);
    assert_eq!(first.next_source_offset, Some(0));
    assert!(
        !first
            .read
            .limitations
            .contains(&SourceLimitation::SourcePreview)
    );
    assert_eq!(last.start_index, 2);
    assert!(
        last.read
            .limitations
            .contains(&SourceLimitation::SourcePreview)
    );
    assert!(last.cursor.is_none());
    assert_eq!(
        last.read.selection[0]
            .as_ref()
            .expect("preview")
            .content
            .len(),
        300
    );
}

#[tokio::test]
async fn complete_escaped_sources_do_not_pay_for_an_unused_cursor() {
    let memory = common::TestMemory::new(false).await;
    // Each control character costs six bytes in JSON. Both texts and their
    // metadata fit, but reserving a continuation would push them over 32 KiB.
    let text = format!("{}ok", "\u{1f}".repeat(2685));
    let source = store_observation(&memory.service, &text)
        .await
        .expect("store");
    let pages = RecallPages::new(EpisodeStoreClient::from(&memory.service));
    let tags = PolicyTagVisibility::new(vec![]);

    let page = pages
        .addressed(
            "local",
            &tags,
            &[source.source_id.clone(), source.source_id],
            RecallDetail::Full,
        )
        .await
        .expect("page");

    let payload = memory_mcp::mcp::recall_payload(&page).expect("payload");
    assert!(page.cursor.is_none());
    assert_eq!(page.next_source_offset, None);
    assert!(
        !page
            .read
            .limitations
            .contains(&memory_mcp::memory::api::SourceLimitation::Truncated)
    );
    assert_eq!(payload["items"][0]["content"], text);
    assert_eq!(payload["items"][1]["content"], text);
    assert!(payload.to_string().len() <= 32768);
}

#[tokio::test]
async fn escaped_items_share_the_serialized_page_budget_without_skipping_positions() {
    let memory = common::TestMemory::new(false).await;
    let text = "a\u{1f}".repeat(2900);
    let source = store_observation(&memory.service, &text)
        .await
        .expect("store");
    let pages = RecallPages::new(EpisodeStoreClient::from(&memory.service));
    let tags = PolicyTagVisibility::new(vec![]);
    let first = pages
        .addressed(
            "local",
            &tags,
            &[source.source_id.clone(), source.source_id],
            RecallDetail::Full,
        )
        .await
        .expect("page");
    assert_eq!(first.read.selection.len(), 1);
    let payload = memory_mcp::mcp::recall_payload(&first).expect("payload");
    assert!(payload.to_string().len() <= 32768);
    assert_eq!(payload["items"][0]["content"], text);
    assert_eq!(payload["coverage"], "partial");
    assert!(payload.get("known_revision").is_none());
    let last = pages
        .resume("local", &tags, first.cursor.as_deref().expect("next"))
        .await
        .expect("resume");
    assert!(last.cursor.is_none());
    assert_eq!(last.read.selection.len(), 1);
    assert_eq!(
        last.read.selection[0].as_ref().expect("second").content,
        text
    );
}

#[tokio::test]
async fn oversized_attribution_cannot_issue_an_empty_continuation() {
    let memory = common::TestMemory::new(false).await;
    let source = store_observation(&memory.service, "evidence")
        .await
        .expect("store");
    memory
        .db_client
        .query(
            "UPDATE episode SET agent_interpretation=$text",
            Some(serde_json::json!({"text":"x".repeat(32768)})),
            "org",
        )
        .await
        .expect("large attribution");
    let pages = RecallPages::new(EpisodeStoreClient::from(&memory.service));
    let tags = PolicyTagVisibility::new(vec![]);
    let result = pages
        .addressed("local", &tags, &[source.source_id], RecallDetail::Brief)
        .await;
    std::assert_matches!(
        result.err(),Some(memory_mcp::MemoryError::Validation(msg)) if msg.contains("budget")
    );
}

#[test]
fn recall_selector_conflicts_fail_before_lookup() {
    use memory_mcp::mcp::RecallParams;
    use serde_json::json;
    assert!(RecallParams::parse(json!({"query":"x","ids":["src_a"]})).is_err());
    assert!(RecallParams::parse(json!({"cursor":"t","detail":"brief"})).is_err());
    assert!(RecallParams::parse(json!({"cursor":"t","window":null})).is_err());
    assert!(
        RecallParams::parse(json!({"ids":["a"],"snapshot":"s","known_at":"2020-01-01T00:00:00Z"}))
            .is_err()
    );
    assert!(
        RecallParams::parse(json!({"query":"x","snapshot":"s","valid_at":"2020-01-01T00:00:00Z"}))
            .is_err()
    );
    assert!(RecallParams::parse(json!({"query":" "})).is_err());
    assert!(RecallParams::parse(json!({"ids":[]})).is_err());
    assert!(RecallParams::parse(json!({"query":"x","namespace":"other"})).is_err());
    assert!(RecallParams::parse(json!({"query":"x","window":{"axis":"event"}})).is_err());
}

#[tokio::test]
async fn rust_page_parser_retains_the_cap_and_the_selection_parser_never_drops_it() {
    use memory_mcp::mcp::RecallParams;
    use serde_json::json;
    let memory = common::TestMemory::new(false).await;
    let a = store_observation(&memory.service, "East")
        .await
        .expect("first");
    let b = store_observation(&memory.service, "West")
        .await
        .expect("second");
    let input = json!({"ids":[a.source_id, b.source_id], "detail":"overview", "page_size":1});
    assert!(RecallParams::parse(input.clone()).is_err());
    let request = RecallParams::parse_page(input).expect("sized selection");
    let pages = RecallPages::new(EpisodeStoreClient::from(&memory.service));
    let page = pages
        .recall_page("local", &PolicyTagVisibility::new(vec![]), request)
        .await
        .expect("page");
    assert_eq!(page.read.selection.len(), 1);
    assert!(page.cursor.is_some());
}

#[tokio::test]
async fn recall_cursor_preserves_window_while_refinement_changes_it() {
    use memory_mcp::mcp::{RecallParams, recall_payload};
    use serde_json::json;
    let memory = common::TestMemory::new(false).await;
    let source = store_observation(&memory.service, &"z".repeat(420))
        .await
        .expect("store");
    let pages = RecallPages::new(EpisodeStoreClient::from(&memory.service));
    let tags = PolicyTagVisibility::new(vec![]);
    let req=RecallParams::parse(json!({"ids":[source.source_id],"detail":"brief","window":{"axis":"recording","from":"2000-01-01"}})).expect("params");
    let first = pages.recall("local", &tags, req).await.expect("page");
    let req = RecallParams::parse(json!({"cursor":first.cursor})).expect("cursor");
    let second = pages.recall("local", &tags, req).await.expect("resume");
    assert_eq!(second.source_offset, 300);
    assert_eq!(
        recall_payload(&second).expect("payload")["window"]["axis"],
        "recording"
    );
    let req=RecallParams::parse(json!({"ids":[source.source_id],"snapshot":first.snapshot,"window":{"axis":"recording","before":"2000-01-01"}})).expect("new window");
    let refined = pages.recall("local", &tags, req).await.expect("refine");
    assert_eq!(first.read.snapshot, refined.read.snapshot);
    assert_eq!(
        recall_payload(&refined).expect("payload")["items"],
        json!([{"status":"unavailable"}])
    );
}

#[tokio::test]
async fn current_snapshot_refinement_cannot_restore_a_withdrawn_cached_hit() {
    use memory_mcp::memory::api::WithdrawalStore;
    let memory = common::TestMemory::new(false).await;
    let source = store_observation(&memory.service, "walrus reference")
        .await
        .expect("store");
    let store = EpisodeStoreClient::from(&memory.service);
    let pages = RecallPages::new(store.clone());
    let tags = PolicyTagVisibility::new(vec![]);
    let first = pages
        .search("local", &tags, "walrus", RecallDetail::Brief, None)
        .await
        .expect("prime");
    assert_eq!(first.read.selection.len(), 1);
    store
        .withdraw(&source.source_id, "retired", &[])
        .await
        .expect("retract");
    let replay = pages
        .search(
            "local",
            &tags,
            "walrus",
            RecallDetail::Brief,
            Some(&first.snapshot),
        )
        .await
        .expect("refine");
    assert!(replay.read.selection.is_empty());
}

// Isolate the last serialization guard from pagination's reserved cursor space.
fn escaped_page(bytes: usize) -> memory_mcp::memory::api::SourcePage {
    use memory_mcp::memory::api::{RecalledObservation, SourcePage, SourceRead};
    use memory_mcp::models::ContextSnapshot;

    let mut page = SourcePage {
        subject: None,
        other_matches: vec![],
        read: SourceRead {
            conflicts: vec![],
            selection: vec![Some(RecalledObservation {
                preview_offset: None,
                partial_match: false,
                evidence: vec![],
                attribution: Default::default(),
                source_id: format!("src_v1_{}", "a".repeat(32)),
                content: "🦀\"\\".into(),
                observed_at: None,
                recorded_at: None,
            })],
            snapshot: ContextSnapshot {
                valid_at: chrono::DateTime::UNIX_EPOCH,
                known_at: chrono::DateTime::UNIX_EPOCH,
                known_revision: 1,
            },
            effective_window: None,
            limitations: vec![],
        },
        snapshot: "b".repeat(64),
        cursor: None,
        start_index: 0,
        source_offset: 0,
        next_source_offset: None,
    };
    let envelope = memory_mcp::mcp::recall_payload(&page).expect("base page");
    let padding = bytes - envelope.to_string().len();
    let content = &mut page.read.selection[0].as_mut().expect("item").content;
    // Six JSON bytes per control character, within the full-detail scalar cap.
    content.push_str(&"\u{1f}".repeat(padding / 6));
    content.push_str(&"x".repeat(padding % 6));
    page
}

#[test]
fn serialized_recall_page_below_limit() {
    let payload = memory_mcp::mcp::recall_payload(&escaped_page(32767)).expect("below limit");
    assert_eq!(payload.to_string().len(), 32767);
}

#[test]
fn serialized_recall_page_at_limit() {
    let payload = memory_mcp::mcp::recall_payload(&escaped_page(32768)).expect("at limit");
    assert_eq!(payload.to_string().len(), 32768);
}

#[test]
fn serialized_recall_page_above_limit() {
    let result = memory_mcp::mcp::recall_payload(&escaped_page(32769));
    std::assert_matches!(
        result, Err(memory_mcp::MemoryError::Validation(msg)) if msg.contains("budget")
    );
}
