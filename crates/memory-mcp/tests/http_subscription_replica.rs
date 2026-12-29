//! Durable subscription replica integration suite (Task 7 of the
//! architecture audit remediation plan).
//!
//! Black-box coverage for one tenant's durable subscription store,
//! exercised through the `SubscriptionTestDriver` exposed by
//! `http::subscriptions`. The "second replica from cursor" and
//! "missed wakeup repaired by durable polling" cases use two independent
//! `BoundDbClient` handles against the same tenant namespace so
//! the second reader can observe the first writer's durable
//! commits and prove the polling path repairs a missed wake hint. These tests
//! do not prove process-restart persistence.
//!
//! Run:
//! cargo test -p memory_mcp --features streamable-http,mcp-apps,control-plane,test-fixtures \
//!     --test http_subscription_replica -- --test-threads=1

#![cfg(all(
    feature = "streamable-http",
    feature = "control-plane",
    feature = "test-fixtures"
))]

use std::sync::Arc;

use memory_mcp::http::registry::RegistryHandle;
use memory_mcp::http::subscriptions::stream::CoalescingQueue;
use memory_mcp::http::subscriptions::{SubscriptionTestDriver, ValidatedSubscriptionFilter};
use memory_mcp::platform::persistence::outbox::TenantChangeEvent;
use memory_mcp::storage::BoundDbClient;

/// Two independent `BoundDbClient` handles bound to the same
/// tenant namespace, with a `SubscriptionTestDriver` for each.
struct TwoDrivers {
    writer: SubscriptionTestDriver,
    reader: SubscriptionTestDriver,
    _registry: RegistryHandle,
}

async fn two_drivers(tenant_id: &str, namespace: &str) -> TwoDrivers {
    let registry = RegistryHandle::in_memory_with_default_mem_engine().await;
    let client_a = registry
        .tenant_engine_optional()
        .expect("in-memory engine wired")
        .bind_to_test_namespace(namespace)
        .await;
    let client_b = registry
        .tenant_engine_optional()
        .expect("in-memory engine wired")
        .bind_to_test_namespace(namespace)
        .await;
    let writer = SubscriptionTestDriver::new(
        Arc::new(BoundDbClient::new(client_a, namespace.to_owned())),
        tenant_id.to_owned(),
    );
    let reader = SubscriptionTestDriver::new(
        Arc::new(BoundDbClient::new(client_b, namespace.to_owned())),
        tenant_id.to_owned(),
    );
    writer
        .apply_schema_for_test(namespace)
        .await
        .expect("apply schema for writer");
    TwoDrivers {
        writer,
        reader,
        _registry: registry,
    }
}

fn root_filter(tenant_id: &str, app: &str) -> ValidatedSubscriptionFilter {
    ValidatedSubscriptionFilter::for_tenant(
        tenant_id,
        &rmcp::model::SubscriptionFilter::builder()
            .resource_subscription(format!("ui://memory/apps/{app}"))
            .build(),
    )
    .expect("valid root filter")
}

fn event(sequence: u64, resource_id: &str, revision: u64) -> TenantChangeEvent {
    TenantChangeEvent {
        sequence,
        resource_id: resource_id.to_string(),
        revision,
        change_kind: "updated".to_string(),
        created_at: chrono::Utc::now(),
    }
}

#[tokio::test]
async fn filter_validation_keeps_only_resource_fields() {
    let unsupported = rmcp::model::SubscriptionFilter::builder()
        .tools_list_changed()
        .resource_subscription("ui://memory/apps/graph")
        .build();
    let filter = ValidatedSubscriptionFilter::for_tenant("tenant_a", &unsupported)
        .expect("resource filter remains valid");
    assert_eq!(filter.resource_subscriptions(), ["ui://memory/apps/graph"]);
    assert!(filter.to_rmcp_filter().tools_list_changed.is_none());
}

#[tokio::test]
async fn sequence_is_monotonic_across_appends() {
    let h = two_drivers("tenant_seq", "ns_seq").await;
    h.writer
        .append_event_for_test(&event(1, "ui://memory/apps/graph", 1))
        .await
        .unwrap();
    h.writer
        .append_event_for_test(&event(2, "ui://memory/apps/graph", 2))
        .await
        .unwrap();
    h.writer
        .append_event_for_test(&event(3, "ui://memory/apps/inspector", 1))
        .await
        .unwrap();
    let filter = root_filter("tenant_seq", "graph");
    let batch = h.writer.next_batch(0, &filter).await.unwrap();
    assert_eq!(batch.len(), 2, "expected 2 graph events, got {batch:?}");
    assert_eq!(batch[0].sequence, 1);
    assert_eq!(batch[1].sequence, 2);
    // Advancing the cursor past the committed graph events
    // returns nothing (the only post-cursor event is for
    // `inspector`, filtered out by this test's resource filter).
    let batch = h.writer.next_batch(2, &filter).await.unwrap();
    assert!(batch.is_empty(), "graph filter must not return inspector");
}

#[tokio::test]
async fn durable_poll_limit_preserves_the_next_cursor_position() {
    let h = two_drivers("tenant_limit", "ns_limit").await;
    h.writer
        .append_event_for_test(&event(1, "ui://memory/apps/graph", 1))
        .await
        .unwrap();
    h.writer
        .append_event_for_test(&event(2, "ui://memory/apps/graph", 2))
        .await
        .unwrap();
    let filter = root_filter("tenant_limit", "graph");
    let first = h.reader.next_batch_limited(0, &filter, 1).await.unwrap();
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].sequence, 1);
    let second = h
        .reader
        .next_batch_limited(first[0].sequence, &filter, 1)
        .await
        .unwrap();
    assert_eq!(second.len(), 1);
    assert_eq!(second[0].sequence, 2);
}

#[tokio::test]
async fn bounded_coalescing_replaces_with_higher_revision_only() {
    let mut q = CoalescingQueue::new(2);
    assert_eq!(
        q.push(event(1, "ui://memory/apps/graph", 1)).unwrap(),
        memory_mcp::http::subscriptions::stream::QueuePush::Enqueued,
    );
    // A higher revision on the same resource replaces the prior entry.
    assert_eq!(
        q.push(event(2, "ui://memory/apps/graph", 2)).unwrap(),
        memory_mcp::http::subscriptions::stream::QueuePush::Coalesced,
    );
    // An older revision does not overwrite.
    assert_eq!(
        q.push(event(3, "ui://memory/apps/graph", 1)).unwrap(),
        memory_mcp::http::subscriptions::stream::QueuePush::Coalesced,
    );
    assert_eq!(q.len(), 1);
    // The single stored entry is the highest-revision one.
    let popped = q.pop_front().expect("single coalesced entry");
    assert_eq!(popped.revision, 2);
    // A different resource enqueues separately. The queue
    // already had one entry which we just popped, so after this
    // push it holds one entry again.
    assert_eq!(
        q.push(event(4, "ui://memory/apps/inspector", 1)).unwrap(),
        memory_mcp::http::subscriptions::stream::QueuePush::Enqueued,
    );
    assert_eq!(q.len(), 1);
    // A second distinct resource fills the bounded capacity.
    assert_eq!(
        q.push(event(5, "ui://memory/apps/lifecycle", 1)).unwrap(),
        memory_mcp::http::subscriptions::stream::QueuePush::Enqueued,
    );
    assert_eq!(q.len(), 2);
    // A third distinct resource overflows the bounded capacity.
    use memory_mcp::http::subscriptions::stream::QueueError;
    assert_eq!(
        q.push(event(6, "ui://memory/apps/graph", 1)).unwrap_err(),
        QueueError::Full,
    );
}

#[tokio::test]
async fn missed_wakeup_is_repaired_by_durable_polling() {
    // A "missed wakeup" simulates the case where the writer
    // commits an event without the replica receiving a wake
    // hint. The replica's polling path (`next_batch` after the
    // committed sequence) must return the event.
    let h = two_drivers("tenant_polling", "ns_polling").await;
    let filter = root_filter("tenant_polling", "graph");
    // Replica polls first: nothing to read.
    let pre = h.reader.next_batch(0, &filter).await.unwrap();
    assert!(pre.is_empty(), "no commits yet");
    // Writer commits an event. The replica did not receive a
    // wake hint (e.g. its listener was disconnected); the next
    // poll must still observe it.
    h.writer
        .append_event_for_test(&event(1, "ui://memory/apps/graph", 1))
        .await
        .unwrap();
    let observed = h.reader.next_batch(0, &filter).await.unwrap();
    assert_eq!(observed.len(), 1);
    assert_eq!(observed[0].sequence, 1);
}

#[tokio::test]
async fn second_replica_picks_up_from_committed_cursor() {
    // A second replica that opens after the writer commits must
    // see the same committed events when it polls from
    // after_sequence = 0.
    let h = two_drivers("tenant_restart", "ns_restart").await;
    let filter = root_filter("tenant_restart", "graph");
    for seq in 1..=3 {
        h.writer
            .append_event_for_test(&event(seq, "ui://memory/apps/graph", seq))
            .await
            .unwrap();
    }
    // The "second replica" is `h.reader` (same namespace,
    // different connection). It starts at sequence 0 and
    // observes the full committed log.
    let events = h.reader.next_batch(0, &filter).await.unwrap();
    assert_eq!(events.len(), 3);
    assert_eq!(events[0].sequence, 1);
    assert_eq!(events[2].sequence, 3);
    // Advancing the cursor past committed events returns nothing.
    let drained = h.reader.next_batch(3, &filter).await.unwrap();
    assert!(drained.is_empty());
}

#[tokio::test]
async fn authorization_expiry_rejects_live_session_filter() {
    // A filter pinning a concrete app session must be rejected
    // until the session is provisioned in the tenant's
    // `app_session` table. The integration path mirrors the
    // existing module test, but exercises the
    // driver-level `validate_filter` to confirm the durable
    // store carries the same authorization check.
    let h = two_drivers("tenant_authz", "ns_authz").await;
    let filter = ValidatedSubscriptionFilter::for_tenant(
        "tenant_authz",
        &rmcp::model::SubscriptionFilter::builder()
            .resource_subscription("ui://memory/app/graph/session-1")
            .build(),
    )
    .expect("valid session URI");
    let err = h
        .writer
        .validate_filter(&filter)
        .await
        .expect_err("concrete session without a live row must be rejected");
    std::assert_matches!(err, memory_mcp::error::MemoryError::Auth(_));
}

#[tokio::test]
async fn cross_tenant_subscription_is_rejected() {
    // A store bound to tenant_a must not serve a filter that
    // names tenant_b, even when the resource URIs are valid.
    let h = two_drivers("tenant_a", "ns_x").await;
    let wrong = root_filter("tenant_b", "graph");
    let err =
        h.writer.next_batch(0, &wrong).await.expect_err(
            "filter for another tenant must be rejected before any data leaves the store",
        );
    std::assert_matches!(err, memory_mcp::error::MemoryError::Auth(_));
}

#[tokio::test]
#[cfg(feature = "mcp-apps")]
async fn subscription_eviction_releases_unrelated_tenant_runtime_dependencies() {
    use std::time::Duration;

    use async_trait::async_trait;
    use axum::body::Body;
    use http_body_util::BodyExt;
    use memory_mcp::error::MemoryError;
    use memory_mcp::http::config::HttpConfig;
    use memory_mcp::http::leases::migration::{ApplyMigrations, SurrealTenantMigrations};
    use memory_mcp::http::principal::AuthenticatedPrincipal;
    use memory_mcp::http::principal::auth::{Authenticator, RateLimiter};
    use memory_mcp::http::principal::cache::PrincipalCache;
    use memory_mcp::http::registry::models::{
        Account, AccountStatus, ApiKey, ApiKeyStatus, KeyedVerifier, NamespaceBinding, Tenant,
        TenantStatus,
    };
    use memory_mcp::http::registry::storage::{AccountStore, ApiKeyStore, InMemoryStore};
    use memory_mcp::http::subscriptions::SubscriptionStore;
    use memory_mcp::http::test_state::HttpStateTestBuilder;
    use memory_mcp::tenancy::api::{TenantLifecycleStatus, TenantRuntimeSpec};
    use serde_json::{Value, json};
    use tokio::sync::Notify;
    use tokio_util::sync::CancellationToken;

    struct DropProbeSubscriptionStore {
        started: Arc<Notify>,
        dropped: Arc<Notify>,
        release_sequence: Arc<Notify>,
        validations: std::sync::atomic::AtomicUsize,
    }

    impl Drop for DropProbeSubscriptionStore {
        fn drop(&mut self) {
            self.dropped.notify_one();
        }
    }

    #[async_trait]
    impl SubscriptionStore for DropProbeSubscriptionStore {
        async fn validate_filter(
            &self,
            _: &ValidatedSubscriptionFilter,
        ) -> Result<(), MemoryError> {
            // A second lookup models the session closing after admission.
            if self
                .validations
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
                > 0
            {
                return Err(MemoryError::Auth("session closed after admission".into()));
            }
            Ok(())
        }

        async fn current_sequence(&self) -> Result<u64, MemoryError> {
            self.started.notify_one();
            self.release_sequence.notified().await;
            Ok(0)
        }

        async fn next_batch(
            &self,
            after_sequence: u64,
            _filter: &ValidatedSubscriptionFilter,
            _limit: usize,
        ) -> Result<Vec<TenantChangeEvent>, MemoryError> {
            Ok(if after_sequence == 0 {
                vec![TenantChangeEvent {
                    sequence: 1,
                    resource_id: "ui://memory/app/graph/closed-session".into(),
                    revision: 1,
                    change_kind: "updated".into(),
                    created_at: chrono::Utc::now(),
                }]
            } else {
                Vec::new()
            })
        }
    }

    let mut http_config = HttpConfig::default_for_test();
    http_config.runtime_idle_ttl = Duration::ZERO;
    let key_id = "ak_01234567-89ab-4cde-8f01-23456789abcd";
    http_config.operator_key_ids = Some(vec![key_id.into()]);
    let runtime_registry = RegistryHandle::in_memory_with_default_mem_engine().await;
    let runtime_tenant = Tenant {
        id: "tenant_subscription".to_string(),
        status: TenantStatus::Ready,
        namespace_binding: NamespaceBinding {
            namespace: "ns_subscription".to_string(),
            database: "memory".to_string(),
        },
        plan_version: 1,
        schema_version: 44,
        retry_stage: None,
        provisioning_lease: None,
        created_at: chrono::Utc::now(),
        version: 1,
    };
    runtime_registry
        .tenants()
        .write_tenant(&runtime_tenant)
        .await
        .expect("register runtime tenant");
    let migrations = SurrealTenantMigrations::new(
        runtime_registry
            .tenant_engine()
            .expect("runtime tenant engine"),
    );
    migrations
        .ensure_namespace("ns_subscription", "memory")
        .await
        .expect("create runtime tenant namespace");
    migrations
        .apply_migrations("ns_subscription", "memory")
        .await
        .expect("provision runtime tenant schema");
    let state = HttpStateTestBuilder::new()
        .await
        .with_config(http_config)
        .with_registry(runtime_registry)
        .build()
        .await
        .expect("HTTP test state builds");
    let runtime_spec = TenantRuntimeSpec {
        tenant_id: "tenant_subscription".to_string(),
        namespace: "ns_subscription".to_string(),
        database: "memory".to_string(),
        plan_version: 1,
        schema_version: 7,
        status: TenantLifecycleStatus::Ready,
    };
    let operation = state
        .pool
        .acquire_spec_with_limit(&runtime_spec, 4)
        .await
        .expect("tenant runtime activates");
    let runtime_weak = Arc::downgrade(operation.runtime());
    let service_weak = Arc::downgrade(&operation.runtime().mcp_service.service());

    let registry = Arc::new(InMemoryStore::default());
    let account = Account {
        id: "account_subscription".to_string(),
        status: AccountStatus::Active,
        tenant_id: "tenant_subscription".to_string(),
        created_at: chrono::Utc::now(),
        display_name: None,
    };
    let api_key = ApiKey {
        id: key_id.to_string(),
        account_id: account.id.clone(),
        name: "ownership test".to_string(),
        verifier: KeyedVerifier([0; 32]),
        status: ApiKeyStatus::Active,
        created_at: chrono::Utc::now(),
        expires_at: None,
        last_used_at: None,
        version: 0,
        grants: vec!["memory:read".into(), "memory:write".into()],
    };
    AccountStore::write_account(registry.as_ref(), &account)
        .await
        .expect("seed authenticated account");
    ApiKeyStore::write_api_key(registry.as_ref(), &api_key)
        .await
        .expect("seed active subscription key");
    let authenticator = Arc::new(Authenticator::new(
        registry.clone(),
        registry,
        Arc::new(PrincipalCache::new(8)),
        Vec::new(),
        Arc::new(RateLimiter::new(8, Duration::from_secs(1), 32)),
    ));
    let principal = AuthenticatedPrincipal::ApiKey {
        account: Arc::new(account),
        key_id: api_key.id,
        verifier_binding: (&api_key.verifier).into(),
        grants: api_key.grants,
    };

    let store_started = Arc::new(Notify::new());
    let store_dropped = Arc::new(Notify::new());
    let release_sequence = Arc::new(Notify::new());
    let subscription_store = Arc::new(DropProbeSubscriptionStore {
        started: store_started.clone(),
        dropped: store_dropped.clone(),
        release_sequence: release_sequence.clone(),
        validations: std::sync::atomic::AtomicUsize::new(0),
    });
    let store_weak = Arc::downgrade(&subscription_store);
    let shutdown = CancellationToken::new();
    let handler = operation
        .runtime()
        .mcp_service
        .clone()
        .with_durable_subscriptions(subscription_store.clone())
        .for_http_request(principal, authenticator.clone(), &[0; 32])
        .unwrap()
        .with_subscription_limits(4, Duration::from_mins(1));
    drop(operation);
    let filter = rmcp::model::SubscriptionFilter::builder()
        .resource_subscription("ui://memory/app/graph/closed-session")
        .build();
    let mut params =
        serde_json::to_value(rmcp::model::SubscriptionsListenRequestParams::new(filter))
            .expect("serialize listen parameters");
    params["_meta"] = json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientInfo": {"name": "ownership-test", "version": "0.0.0"},
        "io.modelcontextprotocol/clientCapabilities": {}
    });

    let request = axum::http::Request::builder()
        .method("POST")
        .uri("/mcp")
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("mcp-protocol-version", "2026-07-28")
        .header("mcp-method", "subscriptions/listen")
        .body(Body::from(
            json!({
                "jsonrpc": "2.0",
                "id": 31,
                "method": "subscriptions/listen",
                "params": params
            })
            .to_string(),
        ))
        .expect("subscription request builds");
    let shutdown_for_request = shutdown.clone();
    let mut first_response = tokio::spawn(async move {
        let response = memory_mcp::http::transport::forward_subscription_for_test(
            handler,
            request,
            HttpConfig::default_for_test(),
            shutdown_for_request,
        )
        .await;
        assert_eq!(response.status(), axum::http::StatusCode::OK);
        let mut body = response.into_body();
        let frame = body.frame().await;
        (body, frame)
    });
    tokio::select! {
        started = tokio::time::timeout(Duration::from_secs(2), store_started.notified()) => started.expect("the subscription reads its starting sequence"),
        response = &mut first_response => panic!("acknowledgment preceded starting sequence: {}", response.is_ok()),
    }
    assert_eq!(
        subscription_store
            .validations
            .load(std::sync::atomic::Ordering::SeqCst),
        0,
        "capture the cursor before checking session ownership"
    );
    assert!(
        tokio::time::timeout(Duration::from_millis(100), &mut first_response)
            .await
            .is_err(),
        "acknowledgment must wait until the starting sequence is established"
    );
    release_sequence.notify_one();
    let (mut body, first_frame) = tokio::time::timeout(Duration::from_secs(2), first_response)
        .await
        .expect("stream acknowledgment arrives")
        .expect("subscription task succeeds");
    let first_frame = first_frame
        .expect("the response starts an SSE stream")
        .expect("SSE frame is valid");
    let first_data = first_frame
        .into_data()
        .expect("the first SSE response is a data frame");
    let ack = str::from_utf8(&first_data).expect("ack frame is UTF-8");
    let ack_json: Value = serde_json::from_str(
        ack.strip_prefix("data: ")
            .expect("ack frame uses SSE data framing")
            .trim(),
    )
    .expect("ack frame contains JSON");
    assert_eq!(
        ack_json["params"]["notifications"]["resourceSubscriptions"][0],
        "ui://memory/app/graph/closed-session",
        "{ack_json}"
    );
    let update = tokio::time::timeout(Duration::from_secs(3), body.frame())
        .await
        .expect("update after the captured cursor is delivered")
        .expect("subscription remains open")
        .expect("valid SSE frame")
        .into_data()
        .unwrap();
    let update = str::from_utf8(&update).unwrap();
    assert!(
        update.contains("notifications/resources/updated"),
        "{update}"
    );
    drop(subscription_store);
    drop(authenticator);

    assert_eq!(state.pool.evict_idle().await, 1);
    assert!(
        runtime_weak.upgrade().is_none(),
        "idle eviction releases the prior tenant runtime"
    );
    assert!(
        service_weak.upgrade().is_none(),
        "an active stream must not retain the evicted tenant service generation"
    );
    let reactivated = state
        .pool
        .acquire_spec_with_limit(&runtime_spec, 4)
        .await
        .expect("same tenant runtime reactivates while subscription remains active");
    let reactivated_service_weak = Arc::downgrade(&reactivated.runtime().mcp_service.service());
    assert!(
        !service_weak.ptr_eq(&reactivated_service_weak),
        "reactivation uses a distinct tenant service generation"
    );
    drop(reactivated);
    assert!(
        store_weak.upgrade().is_some(),
        "the stream keeps its subscription store alive while polling"
    );
    assert!(
        service_weak.upgrade().is_none(),
        "the active subscription owns its narrow dependencies, not MemoryService"
    );

    assert_eq!(state.pool.evict_idle().await, 1);
    assert!(
        reactivated_service_weak.upgrade().is_none(),
        "a later idle generation is also released while the old stream is active"
    );
    let reactivated_again = state
        .pool
        .acquire_spec_with_limit(&runtime_spec, 4)
        .await
        .expect("the tenant can reactivate repeatedly during an older stream");
    assert!(
        !reactivated_service_weak.ptr_eq(&Arc::downgrade(
            &reactivated_again.runtime().mcp_service.service()
        )),
        "each reactivation creates a new tenant service generation"
    );
    drop(reactivated_again);
    assert_eq!(state.pool.evict_idle().await, 1);
    assert!(
        reactivated_service_weak.upgrade().is_none(),
        "repeated eviction does not leave duplicate service generations alive"
    );

    shutdown.cancel();
    let shutdown_frame = tokio::time::timeout(Duration::from_secs(2), body.frame())
        .await
        .expect("server shutdown signals the subscription")
        .expect("shutdown frame exists")
        .expect("valid shutdown frame")
        .into_data()
        .expect("shutdown data frame");
    let shutdown_frame = str::from_utf8(&shutdown_frame).expect("UTF-8 shutdown frame");
    let notification: Value = serde_json::from_str(
        shutdown_frame
            .strip_prefix("data: ")
            .expect("SSE data")
            .trim(),
    )
    .expect("JSON notification");
    assert_eq!(notification["method"], "notifications/cancelled");
    assert_eq!(notification["params"]["requestId"], 31);
    assert_eq!(
        notification["params"]["_meta"]["io.modelcontextprotocol/subscriptionId"],
        31
    );
    let completion_frame = tokio::time::timeout(Duration::from_secs(2), body.frame())
        .await
        .expect("graceful subscription completion arrives")
        .expect("completion frame exists")
        .expect("valid completion frame")
        .into_data()
        .expect("completion data frame");
    let completion_frame = str::from_utf8(&completion_frame).expect("UTF-8 completion frame");
    let completion: Value = serde_json::from_str(
        completion_frame
            .strip_prefix("data: ")
            .expect("SSE data")
            .trim(),
    )
    .expect("JSON completion");
    assert_eq!(completion["id"], 31);
    assert_eq!(completion["result"]["resultType"], "complete");
    assert_eq!(
        completion["result"]["_meta"]["io.modelcontextprotocol/subscriptionId"],
        31
    );
    tokio::time::timeout(Duration::from_secs(2), store_dropped.notified())
        .await
        .expect("server shutdown releases the subscription store");
    assert!(
        store_weak.upgrade().is_none(),
        "the subscription store is released when its stream ends"
    );
    drop(body);
}

#[cfg(feature = "mcp-apps")]
mod stream_lifecycle {
    use super::*;
    use async_trait::async_trait;
    use axum::body::Body;
    use http_body_util::BodyExt;
    use memory_mcp::error::MemoryError;
    use memory_mcp::http::config::HttpConfig;
    use memory_mcp::http::principal::{
        AuthenticatedPrincipal,
        auth::{Authenticator, RateLimiter},
        cache::PrincipalCache,
    };
    use memory_mcp::http::registry::models::{
        Account, AccountStatus, ApiKey, ApiKeyStatus, KeyedVerifier,
    };
    use memory_mcp::http::registry::storage::{AccountStore, ApiKeyStore, InMemoryStore};
    use memory_mcp::http::subscriptions::SubscriptionStore;
    use memory_mcp::mcp::MemoryMcp;
    use memory_mcp::service::MemoryService;
    use memory_mcp::storage::{DbClient, SurrealDbClient};
    use serde_json::{Value, json};
    use std::time::Duration;
    use tokio::sync::Notify;
    use tokio_util::sync::CancellationToken;

    struct ControlledStore {
        started: Arc<Notify>,
        fail: Arc<Notify>,
        dropped: Arc<Notify>,
    }
    struct DropSignal(Arc<Notify>);
    impl Drop for DropSignal {
        fn drop(&mut self) {
            self.0.notify_one();
        }
    }
    #[async_trait]
    impl SubscriptionStore for ControlledStore {
        async fn current_sequence(&self) -> Result<u64, MemoryError> {
            Ok(0)
        }
        async fn next_batch(
            &self,
            _: u64,
            _: &ValidatedSubscriptionFilter,
            _limit: usize,
        ) -> Result<Vec<TenantChangeEvent>, MemoryError> {
            let _drop_signal = DropSignal(self.dropped.clone());
            self.started.notify_one();
            self.fail.notified().await;
            Err(MemoryError::Storage(
                "controlled subscription failure".into(),
            ))
        }
    }

    struct Fixture {
        body: Body,
        fail: Arc<Notify>,
        dropped: Arc<Notify>,
    }
    #[tokio::test]
    async fn foreign_tenant_cannot_bind_request_access() {
        let (mcp, principal, auth) = Fixture::authenticated("other").await;
        std::assert_matches!(
            mcp.for_http_request(principal, auth, &[0; 32]).err(),
            Some(memory_mcp::MemoryError::Auth(_))
        );
    }

    impl Fixture {
        async fn authenticated(
            tenant: &str,
        ) -> (MemoryMcp, AuthenticatedPrincipal, Arc<Authenticator>) {
            let db = Arc::new(
                SurrealDbClient::connect_in_memory_with_namespaces(
                    "subscription_lifecycle",
                    &["org".into()],
                    "warn",
                )
                .await
                .unwrap(),
            );
            db.apply_migrations("org").await.unwrap();
            let tasks = Arc::new(memory_mcp::http::tasks::worker::DurableTaskStore::new(
                Arc::new(BoundDbClient::new(db.clone(), "org")),
                "tenant".into(),
            ));
            let service = MemoryService::new(db, "org".into(), "warn".into(), 50, 100).unwrap();
            let registry = Arc::new(InMemoryStore::default());
            let account = Account {
                id: "account".into(),
                status: AccountStatus::Active,
                tenant_id: tenant.into(),
                created_at: chrono::Utc::now(),
                display_name: None,
            };
            let key = ApiKey {
                id: "key".into(),
                account_id: account.id.clone(),
                name: "test".into(),
                verifier: KeyedVerifier([0; 32]),
                status: ApiKeyStatus::Active,
                created_at: chrono::Utc::now(),
                expires_at: None,
                last_used_at: None,
                version: 0,
                grants: vec!["memory:read".into(), "memory:write".into()],
            };
            AccountStore::write_account(registry.as_ref(), &account)
                .await
                .unwrap();
            ApiKeyStore::write_api_key(registry.as_ref(), &key)
                .await
                .unwrap();
            let authenticator = Arc::new(Authenticator::new(
                registry.clone(),
                registry,
                Arc::new(PrincipalCache::new(8)),
                Vec::new(),
                Arc::new(RateLimiter::new(8, Duration::from_secs(1), 32)),
            ));
            (
                MemoryMcp::new_http(service, "tenant", Default::default(), tasks, true),
                AuthenticatedPrincipal::ApiKey {
                    account: Arc::new(account),
                    key_id: key.id,
                    verifier_binding: (&key.verifier).into(),
                    grants: key.grants,
                },
                authenticator,
            )
        }
        async fn start() -> Self {
            let (mcp, principal, authenticator) = Self::authenticated("tenant").await;
            let started = Arc::new(Notify::new());
            let fail = Arc::new(Notify::new());
            let dropped = Arc::new(Notify::new());
            let store = ControlledStore {
                started: started.clone(),
                fail: fail.clone(),
                dropped: dropped.clone(),
            };
            let handler = mcp
                .with_durable_subscriptions(Arc::new(store))
                .for_http_request(principal, authenticator, &[0; 32])
                .unwrap();
            let request = axum::http::Request::builder().method("POST").uri("/mcp")
                .header("host", "localhost").header("content-type", "application/json")
                .header("accept", "application/json, text/event-stream")
                .header("mcp-protocol-version", "2026-07-28").header("mcp-method", "subscriptions/listen")
                .body(Body::from(json!({"jsonrpc":"2.0", "id":31, "method":"subscriptions/listen", "params":{
                    "notifications":{"resourceSubscriptions":["ui://memory/apps/graph"]},
                    "_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28", "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"}, "io.modelcontextprotocol/clientCapabilities":{}}
                }}).to_string())).unwrap();
            let response = memory_mcp::http::transport::forward_subscription_for_test(
                handler,
                request,
                HttpConfig::default_for_test(),
                CancellationToken::new(),
            )
            .await;
            assert_eq!(response.status(), axum::http::StatusCode::OK);
            let mut body = response.into_body();
            let ack = next_message(&mut body).await;
            assert_eq!(ack["method"], "notifications/subscriptions/acknowledged");
            tokio::time::timeout(Duration::from_secs(3), started.notified())
                .await
                .expect("poll starts");
            Self {
                body,
                fail,
                dropped,
            }
        }
    }
    async fn next_message(body: &mut Body) -> Value {
        let frame = tokio::time::timeout(Duration::from_secs(3), body.frame())
            .await
            .expect("frame deadline")
            .expect("frame exists")
            .expect("valid frame")
            .into_data()
            .unwrap();
        let text = str::from_utf8(&frame).unwrap();
        serde_json::from_str(text.strip_prefix("data: ").unwrap().trim()).unwrap()
    }

    struct TwoEventStore;
    #[async_trait]
    impl SubscriptionStore for TwoEventStore {
        async fn current_sequence(&self) -> Result<u64, MemoryError> {
            Ok(0)
        }
        async fn next_batch(
            &self,
            after: u64,
            _: &ValidatedSubscriptionFilter,
            limit: usize,
        ) -> Result<Vec<TenantChangeEvent>, MemoryError> {
            Ok([
                (1, "ui://memory/apps/graph"),
                (2, "ui://memory/apps/inspector"),
            ]
            .into_iter()
            .filter(|(sequence, _)| *sequence > after)
            .take(limit)
            .map(|(sequence, uri)| TenantChangeEvent {
                sequence,
                resource_id: uri.into(),
                revision: 1,
                change_kind: "updated".into(),
                created_at: chrono::Utc::now(),
            })
            .collect())
        }
    }

    #[tokio::test]
    async fn capacity_one_delivers_two_distinct_events_from_one_poll() {
        let (mcp, principal, authenticator) = Fixture::authenticated("tenant").await;
        let handler = mcp
            .with_durable_subscriptions(Arc::new(TwoEventStore))
            .with_subscription_limits(1, Duration::from_secs(60))
            .for_http_request(principal, authenticator, &[0; 32])
            .unwrap();
        let request = axum::http::Request::builder().method("POST").uri("/mcp")
            .header("host", "localhost").header("content-type", "application/json")
            .header("accept", "application/json, text/event-stream")
            .header("mcp-protocol-version", "2026-07-28").header("mcp-method", "subscriptions/listen")
            .body(Body::from(json!({"jsonrpc":"2.0", "id":31, "method":"subscriptions/listen", "params":{
                "notifications":{"resourceSubscriptions":["ui://memory/apps/graph", "ui://memory/apps/inspector"]},
                "_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28", "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"}, "io.modelcontextprotocol/clientCapabilities":{}}
            }}).to_string())).unwrap();
        let response = memory_mcp::http::transport::forward_subscription_for_test(
            handler,
            request,
            HttpConfig::default_for_test(),
            CancellationToken::new(),
        )
        .await;
        assert_eq!(response.status(), axum::http::StatusCode::OK);
        let mut body = response.into_body();
        assert_eq!(
            next_message(&mut body).await["method"],
            "notifications/subscriptions/acknowledged"
        );
        let first = next_message(&mut body).await;
        let second = next_message(&mut body).await;
        assert_eq!(first["method"], "notifications/resources/updated");
        assert_eq!(first["params"]["uri"], "ui://memory/apps/graph");
        assert_eq!(second["method"], "notifications/resources/updated");
        assert_eq!(second["params"]["uri"], "ui://memory/apps/inspector");
    }

    #[tokio::test]
    async fn client_disconnect_cancels_the_active_subscription_poll() {
        let fixture = Fixture::start().await;
        drop(fixture.body);
        tokio::time::timeout(Duration::from_secs(3), fixture.dropped.notified())
            .await
            .expect("poll is cancelled when client disconnects");
    }

    #[tokio::test]
    async fn subscription_failure_notifies_before_returning_error() {
        let mut fixture = Fixture::start().await;
        fixture.fail.notify_one();
        let notification = next_message(&mut fixture.body).await;
        assert_eq!(notification["method"], "notifications/cancelled");
        assert_eq!(notification["params"]["requestId"], 31);
        assert_eq!(
            notification["params"]["_meta"]["io.modelcontextprotocol/subscriptionId"],
            31
        );
        let result = next_message(&mut fixture.body).await;
        assert_eq!(result["id"], 31);
        assert_eq!(result["error"]["code"], -32603);
    }
}

/// Drain the real rmcp acknowledgement and then leave only one byte of
/// transport capacity. The resource update cannot finish until the deadline.
#[tokio::test]
async fn blocked_subscription_sink_times_out() {
    use memory_mcp::http::subscriptions::stream::{
        DeliveryError, SEND_TIMEOUT, send_invalidation_with_timeout,
    };
    use rmcp::model::{ProtocolVersion, ServerCapabilities, ServerConfig, SubscriptionFilter};
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::time::{Duration, timeout};

    struct Publisher(tokio::sync::mpsc::Sender<Result<(), DeliveryError>>);
    impl rmcp::ServerHandler for Publisher {
        fn get_info(&self) -> ServerConfig {
            ServerConfig::new(
                ServerCapabilities::builder()
                    .enable_resources()
                    .enable_resources_subscribe()
                    .build(),
            )
            .with_protocol_version(ProtocolVersion::V_2026_07_28)
        }

        fn accepted_subscription_filter(
            &self,
            requested: &SubscriptionFilter,
        ) -> Option<SubscriptionFilter> {
            Some(requested.clone())
        }

        async fn listen(
            &self,
            context: rmcp::service::SubscriptionContext,
        ) -> Result<(), rmcp::ErrorData> {
            let result = send_invalidation_with_timeout(
                context.sink(),
                event(1, "ui://memory/apps/graph", 1),
            )
            .await;
            self.0.send(result).await.expect("test receiver");
            Ok(())
        }
    }

    let (tx, mut rx) = tokio::sync::mpsc::channel(1);
    let (mut client, server) = tokio::io::duplex(1);
    let _service = rmcp::service::serve_directly(Publisher(tx), server, None);
    let request = serde_json::json!({"jsonrpc":"2.0", "id":31,"method":"subscriptions/listen","params":{
        "notifications":{"resourceSubscriptions":["ui://memory/apps/graph"]},
        "_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28", "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"}, "io.modelcontextprotocol/clientCapabilities":{}}
    }});
    timeout(Duration::from_secs(3), async {
        client
            .write_all(format!("{request}\n").as_bytes())
            .await
            .unwrap();
        let mut ack = String::new();
        BufReader::new(&mut client)
            .read_line(&mut ack)
            .await
            .unwrap();
        assert!(
            ack.contains("notifications/subscriptions/acknowledged"),
            "{ack}"
        );
    })
    .await
    .expect("ack deadline");
    assert_eq!(
        timeout(SEND_TIMEOUT + Duration::from_secs(2), rx.recv())
            .await
            .expect("delivery deadline"),
        Some(Err(DeliveryError::Timeout))
    );
}
