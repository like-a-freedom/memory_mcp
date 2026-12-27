// These pool scenarios use a real SurrealDB Mem registry and the production
// runtime factory, with explicit gates around activation. Timer/deadline
// cases are integration evidence even though Cargo places them in lib tests.
use super::*;
use crate::http::registry::RegistryHandle;
use crate::http::registry::models::{NamespaceBinding, Tenant, TenantStatus};
use chrono::Utc;
use std::future::Future;
use std::pin::Pin;
use std::task::Poll;
use surrealdb::Surreal;
use surrealdb::engine::local::Mem;
use tower_service::Service;

async fn acquire_for_deadline_test(
    axum::extract::State(state): axum::extract::State<Arc<crate::http::HttpState>>,
) -> axum::http::StatusCode {
    match state
        .pool
        .acquire_spec_with_limit(&spec("ten_deadline", "tns_deadline"), 4)
        .await
    {
        Ok(_guard) => axum::http::StatusCode::OK,
        Err(_) => axum::http::StatusCode::SERVICE_UNAVAILABLE,
    }
}

fn ready_tenant(id: &str, ns: &str) -> Tenant {
    Tenant {
        id: id.to_string(),
        status: TenantStatus::Ready,
        namespace_binding: NamespaceBinding {
            namespace: ns.to_string(),
            database: "memory".into(),
        },
        plan_version: 1,
        schema_version: 0,
        retry_stage: None,
        provisioning_lease: None,
        created_at: Utc::now(),
        version: 0,
    }
}

fn spec(tenant_id: &str, namespace: &str) -> crate::tenancy::api::TenantRuntimeSpec {
    crate::tenancy::api::TenantRuntimeSpec {
        tenant_id: tenant_id.to_string(),
        namespace: namespace.to_string(),
        database: "memory".to_string(),
        plan_version: 1,
        schema_version: 0,
        status: crate::tenancy::api::TenantLifecycleStatus::Ready,
    }
}

fn tenant_for_spec(spec: &crate::tenancy::api::TenantRuntimeSpec) -> Tenant {
    let status = match spec.status {
        crate::tenancy::api::TenantLifecycleStatus::Ready => TenantStatus::Ready,
        crate::tenancy::api::TenantLifecycleStatus::Deleting => TenantStatus::Deleting,
        crate::tenancy::api::TenantLifecycleStatus::Purged => TenantStatus::Purged,
    };
    Tenant {
        id: spec.tenant_id.clone(),
        status,
        namespace_binding: NamespaceBinding {
            namespace: spec.namespace.clone(),
            database: spec.database.clone(),
        },
        plan_version: spec.plan_version,
        schema_version: spec.schema_version,
        retry_stage: None,
        provisioning_lease: None,
        created_at: Utc::now(),
        version: 0,
    }
}

async fn register_test_tenant(registry: &RegistryHandle, tenant: &Tenant) {
    registry
        .tenants()
        .write_tenant(tenant)
        .await
        .expect("register test tenant");
}

async fn assert_pending_once<F: Future>(mut future: Pin<&mut F>) {
    let observed = std::future::poll_fn(|cx| Poll::Ready(future.as_mut().poll(cx))).await;
    assert!(observed.is_pending(), "the acquisition must be waiting");
}

/// A factory that can be held inside `activate`, so a test can observe a
/// cold activation while it is in flight. Semaphores rather than
/// notifications: a permit set before the test waits is not missed.
struct BlockingFactory {
    inner: crate::bootstrap::integration::tenancy_runtime::RegistryTenantRuntimeFactory,
    registry: Arc<RegistryHandle>,
    entered: Arc<tokio::sync::Semaphore>,
    release: Arc<tokio::sync::Semaphore>,
    calls: Arc<std::sync::atomic::AtomicU64>,
    panic_next: Arc<std::sync::atomic::AtomicBool>,
    fail_next: Arc<std::sync::atomic::AtomicBool>,
    // A prepared success path keeps the retry test focused on pool backoff,
    // rather than the duration of SurrealDB runtime construction.
    prebuilt_runtime: std::sync::Mutex<Option<crate::http::runtime::storage::TenantRuntime>>,
}

#[async_trait::async_trait]
impl crate::tenancy::api::TenantRuntimeFactory for BlockingFactory {
    type Runtime = crate::http::runtime::storage::TenantRuntime;

    async fn activate(
        &self,
        spec: crate::tenancy::api::TenantRuntimeSpec,
    ) -> Result<Self::Runtime, crate::tenancy::api::RuntimeFactoryError> {
        let has_prebuilt_runtime = self
            .prebuilt_runtime
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_some();
        // The test registers the tenant while preparing this runtime, so
        // the timed path does not spend its 100 ms deadline on another DB write.
        if !has_prebuilt_runtime {
            self.registry
                .tenants()
                .write_tenant(&tenant_for_spec(&spec))
                .await
                .map_err(crate::tenancy::api::RuntimeFactoryError::Storage)?;
        }
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.entered.add_permits(1);
        let should_panic = self.panic_next.swap(false, Ordering::SeqCst);
        if self.fail_next.swap(false, Ordering::SeqCst) {
            return Err(crate::tenancy::api::RuntimeFactoryError::Storage(
                crate::error::MemoryError::Unavailable("factory failed on purpose".into()),
            ));
        }
        let permit = self.release.acquire().await.map_err(|_| {
            crate::tenancy::api::RuntimeFactoryError::Storage(
                crate::error::MemoryError::Unavailable("factory released".into()),
            )
        })?;
        permit.forget();
        if should_panic {
            panic!("factory panicked on purpose");
        }
        let prebuilt_runtime = self
            .prebuilt_runtime
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        if let Some(runtime) = prebuilt_runtime {
            return Ok(runtime);
        }
        crate::tenancy::api::TenantRuntimeFactory::activate(&self.inner, spec).await
    }
}

/// Handles onto a [`BlockingFactory`], so a test can hold an activation
/// inside the factory and observe what the pool does meanwhile.
struct BlockingHarness {
    entered: Arc<tokio::sync::Semaphore>,
    release: Arc<tokio::sync::Semaphore>,
    calls: Arc<std::sync::atomic::AtomicU64>,
    panic_next: Arc<std::sync::atomic::AtomicBool>,
    fail_next: Arc<std::sync::atomic::AtomicBool>,
    shutdown: crate::http::shutdown::ShutdownState,
}

impl BlockingHarness {
    /// Wait until one factory call has started.
    async fn wait_until_entered(&self) {
        self.wait_until_entered_within(Duration::from_secs(5)).await;
    }

    async fn wait_until_entered_within(&self, deadline: Duration) {
        tokio::time::timeout(deadline, self.entered.acquire())
            .await
            .expect("activation must enter within the test deadline")
            .expect("an activation must enter the factory")
            .forget();
    }

    /// Let one held activation build its runtime.
    fn release_one(&self) {
        self.release.add_permits(1);
    }

    fn calls(&self) -> u64 {
        self.calls.load(Ordering::SeqCst)
    }
}

fn blocking_factory(registry: Arc<RegistryHandle>) -> (Arc<BlockingFactory>, BlockingHarness) {
    let entered = Arc::new(tokio::sync::Semaphore::new(0));
    let release = Arc::new(tokio::sync::Semaphore::new(0));
    let calls = Arc::new(std::sync::atomic::AtomicU64::new(0));
    let panic_next = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let fail_next = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let factory = Arc::new(BlockingFactory {
        inner: crate::bootstrap::integration::tenancy_runtime::RegistryTenantRuntimeFactory::new(
            Arc::clone(&registry),
            crate::http::runtime::storage::RuntimeOptions::default(),
        ),
        registry: Arc::clone(&registry),
        entered: Arc::clone(&entered),
        release: Arc::clone(&release),
        calls: Arc::clone(&calls),
        panic_next: Arc::clone(&panic_next),
        fail_next: Arc::clone(&fail_next),
        prebuilt_runtime: std::sync::Mutex::new(None),
    });
    (
        factory,
        BlockingHarness {
            entered,
            release,
            calls,
            panic_next,
            fail_next,
            shutdown: crate::http::shutdown::ShutdownState::new(),
        },
    )
}

async fn mem_registry() -> Arc<RegistryHandle> {
    let db = Surreal::new::<Mem>(()).await.unwrap();
    db.use_ns("control").use_db("control").await.unwrap();
    Arc::new(RegistryHandle::in_memory_with_mem_engine(Arc::new(db)))
}

async fn pool_over_blocking_factory(cap: usize) -> (Arc<Pool>, BlockingHarness) {
    pool_with_blocking_factory(
        cap,
        Duration::ZERO,
        Duration::from_secs(2),
        Duration::from_secs(30),
        DEFAULT_PER_TENANT_CONCURRENCY,
    )
    .await
}

async fn pool_with_blocking_factory(
    cap: usize,
    idle_ttl: Duration,
    capacity_wait: Duration,
    activation_timeout: Duration,
    per_tenant_concurrency: u32,
) -> (Arc<Pool>, BlockingHarness) {
    let (factory, harness) = blocking_factory(mem_registry().await);
    let shutdown = crate::http::shutdown::ShutdownState::new();
    let pool = Arc::new(Pool::with_factory(
        cap,
        idle_ttl,
        capacity_wait,
        activation_timeout,
        per_tenant_concurrency,
        factory,
        shutdown.clone(),
    ));
    (
        pool,
        BlockingHarness {
            shutdown,
            ..harness
        },
    )
}

/// The request that started an activation is the one that owns it. When that
/// request disappears — a deadline expiring, a client disconnecting — the
/// attempt must be released rather than left behind for a task that never
/// runs again. Without the attempt guard this test hangs or reports a stale
/// attempt count.
#[tokio::test]
async fn cancelled_activation_leader_allows_retry() {
    let (pool, harness) = pool_over_blocking_factory(4).await;
    let tenant = spec("ten_cancel", "tns_cancel");
    let leader = tokio::spawn({
        let pool = Arc::clone(&pool);
        let tenant = tenant.clone();
        async move { pool.acquire_spec_with_limit(&tenant, 4).await }
    });
    harness.wait_until_entered().await;
    leader.abort();
    let _ = leader.await;

    harness.release_one();
    let retry = tokio::time::timeout(
        Duration::from_secs(5),
        pool.acquire_spec_with_limit(&tenant, 4),
    )
    .await
    .expect("a retry must terminate rather than wait on a dead producer");
    assert!(retry.is_ok(), "a cancelled attempt must be retryable");
    assert_eq!(harness.calls(), 2, "the retry must activate");
}

/// A caller waiting on someone else's activation must be told when that
/// activation is abandoned. Otherwise it waits for a producer that no longer
/// exists, which is the way a tenant becomes unreachable without a restart.
#[tokio::test]
async fn cancelled_activation_notifies_existing_followers() {
    let (pool, harness) = pool_over_blocking_factory(4).await;
    let tenant = spec("ten_follow", "tns_follow");
    let leader = tokio::spawn({
        let pool = Arc::clone(&pool);
        let tenant = tenant.clone();
        async move { pool.acquire_spec_with_limit(&tenant, 4).await }
    });
    harness.wait_until_entered().await;
    let mut follower = Box::pin(pool.acquire_spec_with_limit(&tenant, 4));
    assert_pending_once(follower.as_mut()).await;
    leader.abort();
    let _ = leader.await;

    let followed = tokio::time::timeout(Duration::from_secs(5), follower)
        .await
        .expect("the follower must terminate, not wait forever");
    assert!(followed.is_err(), "an abandoned attempt is not a success");
}

/// Cancelling a follower must not cancel the shared activation: another
/// caller is waiting for that runtime.
#[tokio::test]
async fn cancelling_a_follower_does_not_cancel_activation() {
    let (pool, harness) = pool_over_blocking_factory(4).await;
    let tenant = spec("ten_follower_cancel", "tns_follower_cancel");
    let leader = tokio::spawn({
        let pool = Arc::clone(&pool);
        let tenant = tenant.clone();
        async move { pool.acquire_spec_with_limit(&tenant, 4).await }
    });
    harness.wait_until_entered().await;
    let mut follower = Box::pin(pool.acquire_spec_with_limit(&tenant, 4));
    assert_pending_once(follower.as_mut()).await;
    drop(follower);
    harness.release_one();

    let led = tokio::time::timeout(Duration::from_secs(5), leader)
        .await
        .expect("the leader must still finish")
        .expect("leader task joins");
    assert!(led.is_ok(), "a follower's cancellation is not the leader's");
}

/// An abandoned attempt must not hold the pool hostage: the slot it left
/// behind is reclaimable, so the next tenant can still be served.
#[tokio::test]
async fn cancelled_slots_do_not_exhaust_capacity() {
    let (pool, harness) = pool_over_blocking_factory(1).await;
    let abandoned = spec("ten_abandoned", "tns_abandoned");
    let leader = tokio::spawn({
        let pool = Arc::clone(&pool);
        let tenant = abandoned.clone();
        async move { pool.acquire_spec_with_limit(&tenant, 4).await }
    });
    harness.wait_until_entered().await;
    leader.abort();
    let _ = leader.await;
    harness.release_one();

    let other = tokio::time::timeout(
        Duration::from_secs(5),
        pool.acquire_or_wait(&ready_tenant("ten_next", "tns_next")),
    )
    .await
    .expect("capacity must recover from an abandoned attempt");
    assert!(other.is_ok(), "an abandoned slot must not hold the pool");
}

#[tokio::test]
async fn shutdown_wins_over_a_released_activation() {
    let (pool, harness) = pool_over_blocking_factory(4).await;
    let tenant = spec("ten_shutdown", "tns_shutdown");
    let leader = tokio::spawn({
        let pool = Arc::clone(&pool);
        let tenant = tenant.clone();
        async move { pool.acquire_spec_with_limit(&tenant, 4).await }
    });
    harness.wait_until_entered().await;

    // Release the factory and signal shutdown before polling the leader
    // again; a request must receive the shutdown refusal, not a guard.
    harness.release_one();
    harness.shutdown.begin();
    let result = tokio::time::timeout(Duration::from_secs(5), leader)
        .await
        .expect("shutdown cancels the pending activation")
        .expect("leader task joins");

    std::assert_matches!(result.err(), Some(PoolError::ShuttingDown));
}

#[tokio::test]
async fn shutdown_terminates_a_blocked_activation_producer() {
    let (pool, harness) = pool_over_blocking_factory(4).await;
    let tenant = spec("ten_shutdown_producer", "tns_shutdown_producer");
    let leader = tokio::spawn({
        let pool = Arc::clone(&pool);
        async move { pool.acquire_spec_with_limit(&tenant, 4).await }
    });
    tokio::time::timeout(Duration::from_secs(1), harness.wait_until_entered())
        .await
        .expect("activation producer must enter the factory");

    harness.shutdown.begin();

    let result = tokio::time::timeout(Duration::from_secs(1), leader)
        .await
        .expect("shutdown must cancel a producer blocked in the factory")
        .expect("producer task joins");
    std::assert_matches!(result.err(), Some(PoolError::ShuttingDown));
}

#[tokio::test]
async fn shutdown_terminates_a_blocked_activation_follower() {
    let (pool, harness) = pool_over_blocking_factory(4).await;
    let tenant = spec("ten_shutdown_follower", "tns_shutdown_follower");
    let leader = tokio::spawn({
        let pool = Arc::clone(&pool);
        let tenant = tenant.clone();
        async move { pool.acquire_spec_with_limit(&tenant, 4).await }
    });
    tokio::time::timeout(Duration::from_secs(1), harness.wait_until_entered())
        .await
        .expect("activation producer must enter the factory");

    let mut follower = Box::pin(pool.acquire_spec_with_limit(&tenant, 4));
    assert_pending_once(follower.as_mut()).await;
    harness.shutdown.begin();

    let result = tokio::time::timeout(Duration::from_secs(1), follower)
        .await
        .expect("shutdown must cancel a follower waiting on activation");
    std::assert_matches!(result.err(), Some(PoolError::ShuttingDown));
    let leader_result = tokio::time::timeout(Duration::from_secs(1), leader)
        .await
        .expect("shutdown must also cancel the activation producer")
        .expect("producer task joins");
    std::assert_matches!(leader_result.err(), Some(PoolError::ShuttingDown));
}

#[tokio::test]
async fn shutdown_terminates_a_capacity_waiter() {
    let (pool, harness) = pool_over_blocking_factory(1).await;
    harness.release_one();
    let held = pool
        .acquire_spec_with_limit(&spec("ten_shutdown_full", "tns_shutdown_full"), 4)
        .await
        .expect("first runtime acquires and remains pinned");
    let waiting_tenant = spec("ten_shutdown_wait", "tns_shutdown_wait");
    let mut waiter = Box::pin(pool.acquire_spec_with_limit(&waiting_tenant, 4));
    assert_pending_once(waiter.as_mut()).await;

    harness.shutdown.begin();

    let result = tokio::time::timeout(Duration::from_secs(1), waiter)
        .await
        .expect("shutdown must cancel a capacity wait");
    std::assert_matches!(result.err(), Some(PoolError::ShuttingDown));
    drop(held);
}

#[tokio::test]
async fn shutdown_terminates_a_tenant_permit_waiter_and_releases_its_pin() {
    let (pool, harness) = pool_with_blocking_factory(
        4,
        Duration::ZERO,
        Duration::from_secs(2),
        Duration::from_secs(30),
        1,
    )
    .await;
    harness.release_one();
    let tenant = spec("ten_shutdown_permit", "tns_shutdown_permit");
    let held = pool
        .acquire_spec_with_limit(&tenant, 1)
        .await
        .expect("first request acquires the tenant permit");
    let mut waiter = Box::pin(pool.acquire_spec_with_limit(&tenant, 1));
    assert_pending_once(waiter.as_mut()).await;

    harness.shutdown.begin();

    let result = tokio::time::timeout(Duration::from_secs(1), waiter)
        .await
        .expect("shutdown must cancel a tenant-permit wait");
    std::assert_matches!(result.err(), Some(PoolError::ShuttingDown));
    drop(held);
    assert_eq!(
        pool.evict_idle().await,
        1,
        "the cancelled waiter must release its reserved runtime pin"
    );
}

#[tokio::test]
async fn shutdown_wins_when_a_warm_acquisition_becomes_ready() {
    let (pool, harness) = pool_with_blocking_factory(
        4,
        Duration::ZERO,
        Duration::from_secs(2),
        Duration::from_secs(30),
        1,
    )
    .await;
    harness.release_one();
    let tenant = spec("ten_shutdown_handoff", "tns_shutdown_handoff");
    let held = pool
        .acquire_spec_with_limit(&tenant, 1)
        .await
        .expect("first request holds the permit");
    let mut waiter = Box::pin(pool.acquire_spec_with_limit(&tenant, 1));
    assert_pending_once(waiter.as_mut()).await;

    harness.shutdown.begin();
    drop(held);

    let result = tokio::time::timeout(Duration::from_secs(1), waiter)
        .await
        .expect("a ready permit cannot keep the acquisition pending");
    std::assert_matches!(
        result.err(),
        Some(PoolError::ShuttingDown),
        "a warm runtime must not be handed out after shutdown"
    );
    assert_eq!(
        pool.evict_idle().await,
        1,
        "shutdown cancellation releases the waiter's pin"
    );
}

#[tokio::test]
async fn http_deadline_cancels_activation_and_the_next_request_recovers() {
    let mut state = crate::http::HttpState::default_for_test().await;
    let registry = Arc::new(state.registry.clone());
    let (factory, harness) = blocking_factory(registry);
    let state_mut = Arc::get_mut(&mut state).expect("test state has one owner");
    // Keep the real request deadline active while leaving enough time for
    // the post-cancellation schema activation on slower CI hosts.
    state_mut.config.request_deadline = Duration::from_secs(1);
    state_mut.pool = Arc::new(Pool::with_factory(
        4,
        Duration::ZERO,
        Duration::from_secs(2),
        Duration::from_secs(10),
        4,
        factory,
        state_mut.shutdown.clone(),
    ));

    let mut service = axum::Router::new()
        .route("/", axum::routing::get(acquire_for_deadline_test))
        .layer(axum::middleware::from_fn_with_state(
            Arc::clone(&state),
            crate::http::middleware::request_deadline,
        ))
        .with_state(state);
    let request = || {
        axum::http::Request::builder()
            .uri("/")
            .body(axum::body::Body::empty())
            .expect("request")
    };

    let first = service.call(request()).await.expect("first response");
    assert_eq!(
        first.status(),
        axum::http::StatusCode::REQUEST_TIMEOUT,
        "the actual request deadline must cancel the in-flight acquisition"
    );
    harness.wait_until_entered().await;
    harness.release_one();

    let second = tokio::time::timeout(Duration::from_secs(5), service.call(request()))
        .await
        .expect("the retry after request cancellation must terminate")
        .expect("second response");
    assert_eq!(
        second.status(),
        axum::http::StatusCode::OK,
        "the request after deadline cancellation must activate the tenant"
    );
}

#[tokio::test]
async fn timed_out_activation_retries_after_backoff() {
    let tenant = spec("ten_timeout_backoff", "tns_timeout_backoff");
    let registry = mem_registry().await;
    register_test_tenant(&registry, &tenant_for_spec(&tenant)).await;
    let (factory, harness) = blocking_factory(Arc::clone(&registry));
    let prebuilt_runtime =
        crate::tenancy::api::TenantRuntimeFactory::activate(&factory.inner, tenant.clone())
            .await
            .expect("the retry runtime is prepared before the timeout scenario");
    *factory
        .prebuilt_runtime
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(prebuilt_runtime);
    let pool = Arc::new(Pool::with_factory(
        4,
        Duration::ZERO,
        Duration::from_secs(2),
        Duration::from_millis(100),
        DEFAULT_PER_TENANT_CONCURRENCY,
        factory,
        harness.shutdown.clone(),
    ));
    let leader = tokio::spawn({
        let pool = Arc::clone(&pool);
        let tenant = tenant.clone();
        async move { pool.acquire_spec_with_limit(&tenant, 4).await }
    });
    tokio::time::timeout(Duration::from_secs(1), harness.wait_until_entered())
        .await
        .expect("activation producer must enter the factory");
    let mut follower = Box::pin(pool.acquire_spec_with_limit(&tenant, 4));
    assert_pending_once(follower.as_mut()).await;
    let timed_out = tokio::time::timeout(Duration::from_secs(1), leader)
        .await
        .expect("activation timeout must finish the producer")
        .expect("producer task joins");
    std::assert_matches!(timed_out.err(), Some(PoolError::ActivationFailed));
    let followed = tokio::time::timeout(Duration::from_secs(1), follower)
        .await
        .expect("activation timeout must also terminate followers");
    std::assert_matches!(followed.err(), Some(PoolError::ActivationFailed));
    assert_eq!(harness.calls(), 1);

    harness.release_one();
    std::assert_matches!(
        pool.acquire_spec_with_limit(&tenant, 4).await.err(),
        Some(PoolError::ActivationFailed)
    );
    assert_eq!(
        harness.calls(),
        1,
        "a retry inside negative backoff must not re-enter the factory"
    );

    let retry_at = tokio::time::Instant::from_std(
        Instant::now()
            + crate::http::runtime::lifecycle::ACTIVATION_BACKOFF
            + Duration::from_millis(20),
    );
    tokio::time::timeout(Duration::from_secs(6), tokio::time::sleep_until(retry_at))
        .await
        .expect("the activation backoff deadline must be finite");
    let recovered = tokio::time::timeout(
        Duration::from_secs(10),
        pool.acquire_spec_with_limit(&tenant, 4),
    )
    .await
    .expect("activation must be retryable after the backoff expires");
    let recovered = recovered.expect("tenant runtime activation must succeed");
    assert_eq!(recovered.runtime().tenant_id, tenant.tenant_id);
    assert_eq!(harness.calls(), 2);
}

#[tokio::test]
async fn revision_replacement_waits_until_old_guards_drain() {
    let (pool, harness) = pool_over_blocking_factory(1).await;
    harness.release_one();
    let mut original = spec("ten_revision_drain", "tns_revision_drain");
    let old_guard = pool
        .acquire_spec_with_limit(&original, 4)
        .await
        .expect("old revision");
    harness.wait_until_entered().await;
    let old_runtime = Arc::clone(old_guard.runtime());
    original.plan_version = 2;
    let replacement = original;

    let mut waiter = Box::pin(pool.acquire_spec_with_limit(&replacement, 4));
    assert_pending_once(waiter.as_mut()).await;
    assert_eq!(harness.calls(), 1);

    drop(old_guard);
    assert_pending_once(waiter.as_mut()).await;
    harness.wait_until_entered().await;
    assert_eq!(harness.calls(), 2);
    harness.release_one();
    let new_guard = tokio::time::timeout(Duration::from_secs(5), waiter)
        .await
        .expect("the pin release wakes the replacement")
        .expect("replacement activates");
    assert_eq!(new_guard.runtime().tenant_id, "ten_revision_drain");
    assert!(
        !Arc::ptr_eq(&old_runtime, new_guard.runtime()),
        "a revised tenant receives a newly activated runtime"
    );
    drop(new_guard);
}

#[tokio::test]
async fn capacity_wait_retries_when_a_pin_is_released() {
    let registry = mem_registry().await;
    let held_tenant = ready_tenant("ten_capacity_held", "tns_capacity_held");
    let waiting_tenant = ready_tenant("ten_capacity_waiter", "tns_capacity_waiter");
    register_test_tenant(&registry, &held_tenant).await;
    register_test_tenant(&registry, &waiting_tenant).await;
    let pool = Arc::new(Pool::new(
        1,
        Duration::ZERO,
        Duration::from_secs(2),
        DEFAULT_ACTIVATION_TIMEOUT,
        DEFAULT_PER_TENANT_CONCURRENCY,
        Arc::clone(&registry),
    ));
    let held = pool
        .acquire_or_wait(&held_tenant)
        .await
        .expect("first runtime");
    let mut waiter = Box::pin(pool.acquire_or_wait(&waiting_tenant));
    assert_pending_once(waiter.as_mut()).await;
    drop(held);

    let acquired = tokio::time::timeout(Duration::from_secs(5), waiter)
        .await
        .expect("releasing a pin wakes the capacity waiter");
    assert!(acquired.is_ok());
}

#[tokio::test]
async fn idle_ttl_expiry_wakes_capacity_waiter() {
    let idle_ttl = Duration::from_millis(300);
    let (pool, harness) = pool_with_blocking_factory(
        1,
        idle_ttl,
        Duration::from_secs(2),
        Duration::from_secs(30),
        DEFAULT_PER_TENANT_CONCURRENCY,
    )
    .await;
    harness.release_one();
    harness.release_one();
    let held = pool
        .acquire_spec_with_limit(&spec("ten_ttl_held", "tns_ttl_held"), 4)
        .await
        .expect("first runtime acquires");
    drop(held);

    let waiting_tenant = spec("ten_ttl_waiter", "tns_ttl_waiter");
    let mut waiter = Box::pin(pool.acquire_spec_with_limit(&waiting_tenant, 4));
    assert_pending_once(waiter.as_mut()).await;
    let acquired = tokio::time::timeout(Duration::from_secs(2), waiter)
        .await
        .expect("the idle-TTL expiry must wake the capacity waiter");
    let acquired = acquired.expect("idle tenant was evicted");
    assert_eq!(acquired.runtime().tenant_id, "ten_ttl_waiter");
    assert_eq!(harness.calls(), 2);
}

#[tokio::test]
async fn expired_failure_backoff_releases_capacity_for_another_tenant() {
    let (pool, harness) = pool_with_blocking_factory(
        1,
        Duration::ZERO,
        Duration::from_secs(7),
        Duration::from_secs(30),
        DEFAULT_PER_TENANT_CONCURRENCY,
    )
    .await;
    harness.fail_next.store(true, Ordering::SeqCst);
    let failed_tenant = spec("ten_failed_capacity", "tns_failed_capacity");
    let failed = pool.acquire_spec_with_limit(&failed_tenant, 4).await;
    std::assert_matches!(failed.err(), Some(PoolError::ActivationFailed));
    harness.wait_until_entered().await;
    assert_eq!(harness.calls(), 1);

    let waiting = tokio::spawn({
        let pool = Arc::clone(&pool);
        async move {
            pool.acquire_spec_with_limit(&spec("ten_after_failed", "tns_after_failed"), 4)
                .await
        }
    });
    let activation_deadline =
        crate::http::runtime::lifecycle::ACTIVATION_BACKOFF + Duration::from_secs(2);
    harness.wait_until_entered_within(activation_deadline).await;
    assert_eq!(harness.calls(), 2);
    harness.release_one();
    let acquired = tokio::time::timeout(Duration::from_secs(2), waiting)
        .await
        .expect("the waiting tenant completes after activation")
        .expect("waiter task joins")
        .expect("backoff expiry releases capacity");
    assert_eq!(acquired.runtime().tenant_id, "ten_after_failed");
}

/// Real-timer integration: renew through public acquisition, then observe
/// the waiter between the original and renewed idle deadlines.
#[tokio::test]
async fn warm_reacquisition_preserves_capacity_until_the_renewed_idle_deadline() {
    let ttl = Duration::from_secs(1);
    let (pool, harness) = pool_with_blocking_factory(
        1,
        ttl,
        Duration::from_secs(4),
        Duration::from_secs(30),
        DEFAULT_PER_TENANT_CONCURRENCY,
    )
    .await;
    harness.release_one();
    let tenant = spec("ten_idle_renewal", "tns_idle_renewal");
    let first = pool
        .acquire_spec_with_limit(&tenant, 4)
        .await
        .expect("first runtime");
    harness.wait_until_entered().await;
    drop(first);
    let released_at = Instant::now();
    let mut waiter = tokio::spawn({
        let pool = Arc::clone(&pool);
        async move {
            pool.acquire_spec_with_limit(&spec("ten_idle_waiter", "tns_idle_waiter"), 4)
                .await
        }
    });
    tokio::time::sleep_until(tokio::time::Instant::from_std(
        released_at + Duration::from_millis(500),
    ))
    .await;
    let refreshed = pool
        .acquire_spec_with_limit(&tenant, 4)
        .await
        .expect("warm runtime");
    drop(refreshed);
    let renewed_at = Instant::now();
    tokio::time::sleep_until(tokio::time::Instant::from_std(
        released_at + Duration::from_millis(1100),
    ))
    .await;
    assert!(
        Instant::now() < renewed_at + ttl,
        "observation precedes renewed expiry"
    );
    assert!(
        !waiter.is_finished(),
        "old expiry must not release renewed runtime"
    );
    assert_eq!(
        harness.calls(),
        1,
        "no second activation at the old deadline"
    );
    harness
        .wait_until_entered_within(Duration::from_secs(2))
        .await;
    harness.release_one();
    let acquired = tokio::time::timeout(Duration::from_secs(3), &mut waiter)
        .await
        .expect("bounded idle expiry")
        .expect("waiter joins")
        .expect("new tenant acquires");
    assert_eq!(acquired.runtime().tenant_id, "ten_idle_waiter");
}

#[tokio::test]
async fn capacity_wakeups_do_not_extend_the_deadline() {
    let capacity_wait = Duration::from_millis(200);
    let (pool, harness) = pool_with_blocking_factory(
        1,
        Duration::ZERO,
        capacity_wait,
        Duration::from_secs(30),
        DEFAULT_PER_TENANT_CONCURRENCY,
    )
    .await;
    harness.release_one();
    let keeper_tenant = spec("ten_deadline_held", "tns_deadline_held");
    let held = pool
        .acquire_spec_with_limit(&keeper_tenant, 4)
        .await
        .expect("first runtime acquires");
    let waiting_tenant = spec("ten_deadline_wait", "tns_deadline_wait");
    let mut waiter = Box::pin(pool.acquire_spec_with_limit(&waiting_tenant, 4));
    assert_pending_once(waiter.as_mut()).await;

    // Observe the caller's actual waker, not the pool's private notifier.
    struct CallerWaker(std::sync::atomic::AtomicU64);
    impl std::task::Wake for CallerWaker {
        fn wake(self: Arc<Self>) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }
    let wakes = Arc::new(CallerWaker(std::sync::atomic::AtomicU64::new(0)));
    let waker = std::task::Waker::from(Arc::clone(&wakes));
    let started_at = Instant::now();
    {
        let mut observe = || {
            let mut context = std::task::Context::from_waker(&waker);
            waiter.as_mut().poll(&mut context)
        };
        assert!(observe().is_pending());
        let pulse = pool
            .acquire_spec_with_limit(&keeper_tenant, 4)
            .await
            .expect("warm pulse");
        wakes.0.store(0, Ordering::SeqCst);
        drop(pulse);
        assert!(
            wakes.0.load(Ordering::SeqCst) > 0,
            "public release wakes the caller"
        );
        assert!(observe().is_pending(), "caller consumes the first wakeup");
        tokio::time::sleep_until(tokio::time::Instant::from_std(
            started_at + Duration::from_millis(80),
        ))
        .await;
        let pulse = pool
            .acquire_spec_with_limit(&keeper_tenant, 4)
            .await
            .expect("warm pulse");
        wakes.0.store(0, Ordering::SeqCst);
        drop(pulse);
        assert!(
            wakes.0.load(Ordering::SeqCst) > 0,
            "second public release wakes the caller"
        );
        assert!(observe().is_pending(), "caller consumes the second wakeup");
        tokio::time::sleep_until(tokio::time::Instant::from_std(
            started_at + Duration::from_millis(160),
        ))
        .await;
        let pulse = pool
            .acquire_spec_with_limit(&keeper_tenant, 4)
            .await
            .expect("warm pulse");
        wakes.0.store(0, Ordering::SeqCst);
        drop(pulse);
        assert!(
            wakes.0.load(Ordering::SeqCst) > 0,
            "third public release wakes the caller"
        );
        assert!(observe().is_pending(), "caller consumes the third wakeup");
    }
    let result = tokio::time::timeout(Duration::from_secs(1), &mut waiter)
        .await
        .expect("public acquisitions must not extend the capacity deadline");
    let elapsed = started_at.elapsed();
    std::assert_matches!(result.err(), Some(PoolError::CapacityTimeout));
    assert!(
        elapsed < Duration::from_millis(300),
        "the waiter must finish near its original deadline despite repeated releases"
    );
    drop(held);
}

/// A factory that panics must leave the tenant retryable. The unwinding
/// runs the attempt's guard, which is the entire point of putting cleanup in
/// `Drop` rather than after the await.
#[tokio::test]
async fn factory_panic_does_not_poison_activation() {
    let (pool, harness) = pool_over_blocking_factory(4).await;
    harness.panic_next.store(true, Ordering::SeqCst);
    let tenant = spec("ten_panic", "tns_panic");
    let leader = tokio::spawn({
        let pool = Arc::clone(&pool);
        let tenant = tenant.clone();
        async move { pool.acquire_spec_with_limit(&tenant, 4).await }
    });
    harness.wait_until_entered().await;
    let mut follower = Box::pin(pool.acquire_spec_with_limit(&tenant, 4));
    assert_pending_once(follower.as_mut()).await;
    harness.release_one();
    let Err(panicked) = leader.await else {
        panic!("a panicking factory must fail the leader task");
    };
    assert!(panicked.is_panic(), "the leader must report the panic");
    let followed = tokio::time::timeout(Duration::from_secs(1), follower)
        .await
        .expect("factory panic must terminate existing followers");
    std::assert_matches!(followed.err(), Some(PoolError::ActivationFailed));

    harness.release_one();
    let retry = tokio::time::timeout(
        Duration::from_secs(5),
        pool.acquire_spec_with_limit(&tenant, 4),
    )
    .await
    .expect("a retry after a panic must terminate");
    assert!(
        retry.is_ok(),
        "a panicking factory must not poison the tenant"
    );
    assert_eq!(harness.calls(), 2);
}

/// A runtime a caller is waiting to use must not be unloaded underneath it.
#[tokio::test]
async fn runtime_is_pinned_before_waiting_for_tenant_permit() {
    let (pool, harness) = pool_with_blocking_factory(
        1,
        Duration::ZERO,
        Duration::from_secs(2),
        Duration::from_secs(30),
        1,
    )
    .await;
    harness.release_one();
    let tenant = spec("ten_pin_wait", "tns_pin_wait");
    let held = pool
        .acquire_spec_with_limit(&tenant, 1)
        .await
        .expect("first guard");

    // The second caller is parked on the tenant's concurrency limit, having
    // already chosen the runtime it will use.
    let mut waiting = Box::pin(pool.acquire_spec_with_limit(&tenant, 1));
    assert_pending_once(waiting.as_mut()).await;
    drop(held);

    assert_eq!(
        pool.evict_idle().await,
        0,
        "a runtime a caller is about to use is not idle"
    );

    let second = tokio::time::timeout(Duration::from_secs(5), waiting)
        .await
        .expect("the waiter must acquire once the permit is free");
    let second = second.expect("the public acquisition succeeds");
    assert_eq!(second.runtime().tenant_id, "ten_pin_wait");
    drop(second);
    assert_eq!(
        pool.evict_idle().await,
        1,
        "an unused runtime can now unload"
    );
}

/// A tenant id bound to different storage is refused, not silently served
/// from the runtime that belongs to another namespace.
#[tokio::test]
async fn binding_mismatch_is_rejected_while_ready() {
    let pool = test_pool().await;
    let resident = pool
        .acquire_or_wait(&ready_tenant("ten_bind", "tns_bind_a"))
        .await
        .expect("first binding");

    let foreign = pool
        .acquire_or_wait(&ready_tenant("ten_bind", "tns_bind_b"))
        .await;
    assert!(
        foreign.is_err(),
        "a tenant bound to another namespace must not be served"
    );
    let original = pool
        .acquire_or_wait(&ready_tenant("ten_bind", "tns_bind_a"))
        .await
        .expect("the original binding remains usable");
    assert_eq!(original.runtime().namespace, "tns_bind_a");
    assert!(
        Arc::ptr_eq(resident.runtime(), original.runtime()),
        "a refused binding cannot replace the resident runtime"
    );
}

#[tokio::test]
async fn binding_mismatch_is_rejected_while_loading() {
    let (pool, harness) = pool_over_blocking_factory(4).await;
    let resident = spec("ten_bind_loading", "tns_bind_loading");
    let leader = tokio::spawn({
        let pool = Arc::clone(&pool);
        let tenant = resident.clone();
        async move { pool.acquire_spec_with_limit(&tenant, 4).await }
    });
    harness.wait_until_entered().await;

    let foreign = pool
        .acquire_spec_with_limit(&spec("ten_bind_loading", "tns_other"), 4)
        .await;
    assert!(
        foreign.is_err(),
        "a loading slot must not be joined by a different binding"
    );

    harness.release_one();
    let led = tokio::time::timeout(Duration::from_secs(5), leader)
        .await
        .expect("leader terminates")
        .expect("task joins");
    assert!(led.is_ok(), "the original binding still activates");
}

async fn test_pool() -> Arc<Pool> {
    let registry = mem_registry().await;
    register_test_tenant(&registry, &ready_tenant("ten_bind", "tns_bind_a")).await;
    Arc::new(Pool::with_defaults(registry))
}

#[tokio::test]
async fn releasing_a_pin_wakes_drain_and_capacity_waiters() {
    let (pool, harness) = pool_with_blocking_factory(
        1,
        Duration::ZERO,
        Duration::from_secs(2),
        Duration::from_secs(30),
        DEFAULT_PER_TENANT_CONCURRENCY,
    )
    .await;
    harness.release_one();
    let mut original = spec("ten_notify", "tns_notify");
    let old_guard = pool
        .acquire_spec_with_limit(&original, 4)
        .await
        .expect("acquire runtime");
    harness.wait_until_entered().await;
    original.plan_version = 2;
    let mut drain_waiter = Box::pin(pool.acquire_spec_with_limit(&original, 4));
    assert_pending_once(drain_waiter.as_mut()).await;
    let capacity_tenant = spec("ten_capacity", "tns_capacity");
    let mut capacity_waiter = Box::pin(pool.acquire_spec_with_limit(&capacity_tenant, 4));
    assert_pending_once(capacity_waiter.as_mut()).await;

    drop(old_guard);
    assert_pending_once(drain_waiter.as_mut()).await;
    assert_pending_once(capacity_waiter.as_mut()).await;
    harness.wait_until_entered().await;
    assert_eq!(harness.calls(), 2);
    harness.release_one();

    let replacement = tokio::time::timeout(Duration::from_secs(5), &mut drain_waiter)
        .await
        .expect("the drain waiter activates the new revision")
        .expect("the new revision acquires");
    assert_eq!(replacement.runtime().tenant_id, "ten_notify");
    assert_pending_once(capacity_waiter.as_mut()).await;

    drop(replacement);
    assert_pending_once(capacity_waiter.as_mut()).await;
    harness.wait_until_entered().await;
    assert_eq!(harness.calls(), 3);
    harness.release_one();
    let acquired = tokio::time::timeout(Duration::from_secs(5), capacity_waiter)
        .await
        .expect("the capacity waiter recovers after the pin is released")
        .expect("the waiting tenant acquires");
    assert_eq!(acquired.runtime().tenant_id, "ten_capacity");
}

#[tokio::test]
async fn resident_runtime_handles_exclude_loading_and_include_ready() {
    let (pool, harness) = pool_over_blocking_factory(1).await;
    let acquisition_pool = Arc::clone(&pool);
    let runtime_spec = spec("ten_snapshot_loading", "tns_snapshot_loading");
    let acquisition = tokio::spawn(async move {
        acquisition_pool
            .acquire_spec_with_limit(&runtime_spec, 4)
            .await
    });

    harness.wait_until_entered().await;
    assert!(
        pool.resident_runtime_handles().is_empty(),
        "a Loading slot does not yet retain a runtime"
    );

    harness.release_one();
    let guard = acquisition
        .await
        .expect("activation task joins")
        .expect("runtime activates");
    drop(guard);
    assert_eq!(pool.resident_runtime_handles().len(), 1);
}

#[tokio::test]
async fn idle_runtime_is_evicted_to_recover_capacity() {
    let registry = mem_registry().await;
    let tenant_x = ready_tenant("ten_x", "tns_x");
    let tenant_y = ready_tenant("ten_y", "tns_y");
    register_test_tenant(&registry, &tenant_x).await;
    register_test_tenant(&registry, &tenant_y).await;
    let pool = Arc::new(Pool::new(
        1,
        Duration::ZERO,
        Duration::from_millis(20),
        DEFAULT_ACTIVATION_TIMEOUT,
        DEFAULT_PER_TENANT_CONCURRENCY,
        Arc::clone(&registry),
    ));
    let guard = pool
        .acquire_or_wait(&tenant_x)
        .await
        .expect("first runtime acquires");
    drop(guard);
    let second = pool
        .acquire_or_wait(&tenant_y)
        .await
        .expect("idle runtime makes capacity available");
    assert_eq!(second.runtime().tenant_id, "ten_y");
    drop(second);
}

#[tokio::test]
async fn idle_eviction_removes_only_unpinned_runtimes() {
    let (pool, harness) = pool_with_blocking_factory(
        3,
        Duration::ZERO,
        Duration::from_secs(2),
        Duration::from_secs(30),
        DEFAULT_PER_TENANT_CONCURRENCY,
    )
    .await;
    harness.release_one();
    harness.release_one();
    harness.release_one();
    harness.release_one();
    harness.release_one();

    let idle_a = pool
        .acquire_spec_with_limit(&spec("ten_a", "tns_a"), 4)
        .await
        .expect("tenant A acquires");
    let runtime_a = Arc::clone(idle_a.runtime());
    drop(idle_a);
    let pinned_b = pool
        .acquire_spec_with_limit(&spec("ten_b", "tns_b"), 4)
        .await
        .expect("tenant B acquires");
    let idle_c = pool
        .acquire_spec_with_limit(&spec("ten_c", "tns_c"), 4)
        .await
        .expect("tenant C acquires");
    let runtime_c = Arc::clone(idle_c.runtime());
    drop(idle_c);

    assert_eq!(pool.evict_idle().await, 2);

    let same_b = pool
        .acquire_spec_with_limit(&spec("ten_b", "tns_b"), 4)
        .await
        .expect("a pinned runtime remains reusable");
    assert!(
        Arc::ptr_eq(pinned_b.runtime(), same_b.runtime()),
        "eviction retains the runtime held by an operation"
    );
    drop(same_b);
    drop(pinned_b);

    let new_a = pool
        .acquire_spec_with_limit(&spec("ten_a", "tns_a"), 4)
        .await
        .expect("an evicted tenant can activate again");
    let new_c = pool
        .acquire_spec_with_limit(&spec("ten_c", "tns_c"), 4)
        .await
        .expect("a second evicted tenant can activate again");
    assert!(!Arc::ptr_eq(&runtime_a, new_a.runtime()));
    assert!(!Arc::ptr_eq(&runtime_c, new_c.runtime()));
    assert_eq!(harness.calls(), 5);
}

// Integration scenarios below use a real SurrealDB Mem registry and the
// production runtime factory. Their gates hold the real activation path
// open; these are not isolated pool policy units.

/// A cold leader remains in the factory until a public follower is pending.
#[tokio::test]
async fn single_flight_activation_runs_once() {
    let (pool, harness) = pool_over_blocking_factory(1).await;
    let tenant = spec("ten_single", "tns_single");
    let leader = tokio::spawn({
        let pool = Arc::clone(&pool);
        let tenant = tenant.clone();
        async move { pool.acquire_spec_with_limit(&tenant, 4).await }
    });
    harness.wait_until_entered().await;

    let mut follower = Box::pin(pool.acquire_spec_with_limit(&tenant, 4));
    assert_pending_once(follower.as_mut()).await;
    assert_eq!(
        harness.calls(),
        1,
        "the blocked cold path has one factory call"
    );
    harness.release_one();

    let leader_guard = tokio::time::timeout(Duration::from_secs(5), leader)
        .await
        .expect("cold leader completes")
        .expect("leader task joins")
        .expect("leader acquires");
    let follower_guard = tokio::time::timeout(Duration::from_secs(5), follower)
        .await
        .expect("follower acquires the published runtime")
        .expect("follower acquisition succeeds");

    assert_eq!(leader_guard.runtime().tenant_id, "ten_single");
    assert_eq!(follower_guard.runtime().tenant_id, "ten_single");
    assert!(
        Arc::ptr_eq(leader_guard.runtime(), follower_guard.runtime()),
        "overlapping cold acquisitions return the same runtime"
    );

    drop(leader_guard);
    drop(follower_guard);
    harness.release_one();
    let recovered = tokio::time::timeout(
        Duration::from_secs(5),
        pool.acquire_spec_with_limit(&spec("ten_recovered", "tns_recovered"), 4),
    )
    .await
    .expect("dropping both guards returns pool capacity")
    .expect("the next tenant acquires");
    assert_eq!(recovered.runtime().tenant_id, "ten_recovered");
    assert_eq!(harness.calls(), 2);
}

/// Component integration: constructed lease releases its actual guard.
#[tokio::test]
async fn dropping_an_unconsumed_response_body_releases_runtime_and_admission() {
    use crate::http::runtime::guard::{LeasedBody, ResponseLease};

    let (pool, harness) = pool_over_blocking_factory(1).await;
    harness.release_one();
    let held_runtime = pool
        .acquire_spec_with_limit(&spec("ten_response", "tns_response"), 4)
        .await
        .expect("runtime acquires");
    harness.wait_until_entered().await;
    let gate = Arc::new(AdmissionGate::new(1));
    let permit = gate.try_acquire().expect("first permit");
    let body = LeasedBody::new(
        axum::body::Body::from("hello"),
        ResponseLease::new(Some(Arc::new(held_runtime)), Arc::new(permit)),
    );
    let next_tenant = spec("ten_after_response", "tns_after");
    let mut capacity_waiter = Box::pin(pool.acquire_spec_with_limit(&next_tenant, 4));
    assert_pending_once(capacity_waiter.as_mut()).await;
    assert!(gate.try_acquire().is_err(), "the body retains admission");

    drop(body);
    assert!(gate.try_acquire().is_ok(), "body drop returns admission");
    assert_pending_once(capacity_waiter.as_mut()).await;
    harness.wait_until_entered().await;
    harness.release_one();
    let acquired = tokio::time::timeout(Duration::from_secs(5), capacity_waiter)
        .await
        .expect("body drop releases the runtime pin")
        .expect("the next tenant acquires");
    assert_eq!(acquired.runtime().tenant_id, "ten_after_response");
}

/// Full router integration: lease attachment must retain the real gate.
#[cfg(feature = "test-fixtures")]
#[tokio::test]
async fn actual_http_response_retains_admission_until_body_drop() {
    use crate::http::config::HttpConfig;
    use crate::http::test_state::HttpStateTestBuilder;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};

    const API_KEY: &str =
        "mem_sk_ak_aaaa0000-0000-4000-8000-000000000000_isolationtest0000000000000000000";
    let mut config = HttpConfig::default_for_test();
    config.global_request_limit = 1;
    let state = HttpStateTestBuilder::new()
        .await
        .with_config(config)
        .build()
        .await
        .expect("HTTP state");
    crate::http::test_bootstrap::apply_bootstrap_entries(&state, &format!("lease_test={API_KEY}"))
        .await
        .expect("ready tenant");
    let mut router = crate::http::router::build_router(state, None).expect("real router");
    let request = || {
        Request::builder()
                .method("POST")
                .uri("/mcp")
                .header("host", "localhost")
                .header("content-type", "application/json")
                .header("accept", "application/json, text/event-stream")
                .header("authorization", format!("Bearer {API_KEY}"))
                .header("mcp-protocol-version", "2026-07-28")
                .header("mcp-method", "tools/list")
                .body(Body::from(serde_json::json!({
                    "jsonrpc": "2.0", "id": 1, "method": "tools/list",
                    "params": {"_meta": {
                        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
                        "io.modelcontextprotocol/clientInfo": {"name": "lease-test", "version": "0"},
                        "io.modelcontextprotocol/clientCapabilities": {}
                    }}
                }).to_string()))
                .expect("MCP request")
    };
    let held = tokio::time::timeout(Duration::from_secs(10), router.call(request()))
        .await
        .expect("bounded first response")
        .expect("first response");
    assert_eq!(held.status(), StatusCode::OK);
    let refused = tokio::time::timeout(Duration::from_secs(5), router.call(request()))
        .await
        .expect("bounded refusal")
        .expect("refused response");
    assert_eq!(refused.status(), StatusCode::SERVICE_UNAVAILABLE);
    drop(held);
    let recovered = tokio::time::timeout(Duration::from_secs(10), router.call(request()))
        .await
        .expect("bounded recovery")
        .expect("recovered response");
    assert_eq!(recovered.status(), StatusCode::OK);
}

#[tokio::test]
async fn a_pinned_runtime_causes_capacity_timeout_for_a_distinct_tenant() {
    let registry = mem_registry().await;
    let t1 = ready_tenant("ten_cap_1", "tns_cap_1");
    let t2 = ready_tenant("ten_cap_2", "tns_cap_2");
    register_test_tenant(&registry, &t1).await;
    register_test_tenant(&registry, &t2).await;
    let pool = Arc::new(Pool::new(
        1,
        DEFAULT_IDLE_TTL,
        std::time::Duration::from_millis(50),
        DEFAULT_ACTIVATION_TIMEOUT,
        DEFAULT_PER_TENANT_CONCURRENCY,
        Arc::clone(&registry),
    ));
    let _first = pool.acquire_or_wait(&t1).await.expect("first acquire");
    let r = pool.acquire_or_wait(&t2).await;
    std::assert_matches!(
        r.err(),
        Some(PoolError::CapacityTimeout),
        "second acquire must time out"
    );
}

#[tokio::test]
async fn negative_cache_swallows_repeated_failures() {
    let (pool, harness) = pool_over_blocking_factory(4).await;
    harness.fail_next.store(true, Ordering::SeqCst);
    let tenant = spec("ten_neg", "tns_neg");

    let first = pool.acquire_spec_with_limit(&tenant, 4).await;
    std::assert_matches!(first.err(), Some(PoolError::ActivationFailed));
    assert_eq!(harness.calls(), 1);

    let backoff = pool.acquire_spec_with_limit(&tenant, 4).await;
    std::assert_matches!(backoff.err(), Some(PoolError::ActivationFailed));
    assert_eq!(
        harness.calls(),
        1,
        "a request inside negative backoff does not invoke the factory again"
    );
}

#[tokio::test]
async fn a_reclaimed_slot_can_serve_a_later_tenant() {
    let registry = mem_registry().await;
    let tenant_a = ready_tenant("ten_a", "tns_a");
    let tenant_b = ready_tenant("ten_b", "tns_b");
    let tenant_c = ready_tenant("ten_c", "tns_c");
    register_test_tenant(&registry, &tenant_a).await;
    register_test_tenant(&registry, &tenant_b).await;
    register_test_tenant(&registry, &tenant_c).await;
    let pool = Arc::new(Pool::new(
        2,
        Duration::ZERO,
        Duration::from_millis(50),
        DEFAULT_ACTIVATION_TIMEOUT,
        DEFAULT_PER_TENANT_CONCURRENCY,
        Arc::clone(&registry),
    ));

    let tenant_a = pool
        .acquire_or_wait(&tenant_a)
        .await
        .expect("first tenant activates");
    drop(tenant_a);
    let tenant_b = pool
        .acquire_or_wait(&tenant_b)
        .await
        .expect("second tenant activates");
    drop(tenant_b);
    let tenant_c = pool
        .acquire_or_wait(&tenant_c)
        .await
        .expect("a reclaimed slot activates for the next tenant");
    assert_eq!(tenant_c.runtime().tenant_id, "ten_c");
}
