//! Runtime pool + admission gate.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use tokio::sync::OwnedSemaphorePermit;
use tokio::sync::Semaphore;

use lru::LruCache;

use crate::error::MemoryError;
use crate::http::registry::models::Tenant;
use crate::http::shutdown::ShutdownState;
use crate::tenancy::api::{
    RuntimeFactoryError, TenantRuntimeFactory, TenantRuntimeIdentity, TenantRuntimeSpec,
};

use crate::http::runtime::guard::{OperationGuard, SlotReservation};
use crate::http::runtime::lifecycle::{RuntimeRevision, SlotState, TenantRuntimeSlot};
use crate::http::runtime::storage::TenantRuntime;

/// Errors returned by bounded runtime acquisition.
#[derive(Debug, thiserror::Error)]
pub enum PoolError {
    #[error("runtime capacity wait timed out")]
    CapacityTimeout,
    #[error("tenant runtime activation failed")]
    ActivationFailed,
    #[error("server is shutting down")]
    ShuttingDown,
}

mod admission;
pub use admission::{AdmissionGate, AdmissionPermit, AdmissionRefusal};

// ─── Pool ─────────────────────────────────────────────────

// Pool defaults live in `crate::http::config` so the 12-factor
// environment loader, the spec-default pool, and the public
// re-exports below share a single source of truth.
pub use crate::http::config::{
    DEFAULT_POOL_CAP, DEFAULT_RUNTIME_ACTIVATION_TIMEOUT as DEFAULT_ACTIVATION_TIMEOUT,
    DEFAULT_RUNTIME_CAPACITY_WAIT as DEFAULT_CAPACITY_WAIT,
    DEFAULT_RUNTIME_IDLE_TTL as DEFAULT_IDLE_TTL,
};
pub use crate::http::registry::models::DEFAULT_PER_TENANT_REQUEST_CONCURRENCY as DEFAULT_PER_TENANT_CONCURRENCY;

/// What one pass over the slot map decided the caller should do.
enum Decision {
    /// The slot holds a runtime this caller may use.
    Serve {
        runtime: Arc<TenantRuntime>,
        semaphore: Arc<Semaphore>,
        reservation: SlotReservation,
    },
    /// Wait for the attempt already running.
    Follow(
        tokio::sync::watch::Receiver<Option<crate::http::runtime::lifecycle::ActivationOutcome>>,
    ),
    /// This caller starts the attempt.
    Lead { generation: u64 },
    /// A recent attempt failed; refuse until its backoff expires.
    Backoff,
    /// Different storage is bound to this tenant id. Never served or replaced.
    ForeignBinding,
    /// An old revision is still in use; wait for its pins to drain.
    Drain,
    /// Release a runtime after the state lock has been dropped, then retry.
    Retire(Arc<TenantRuntime>),
    /// Release a reclaimed slot after the state lock has been dropped.
    Reclaim(TenantRuntimeSlot),
    /// No slot free and nothing reclaimable yet.
    NoRoom { next_expiry: Option<Instant> },
}

/// LRU pool of Tenant Runtimes, and the only owner of their lifecycle.
///
/// One map, one state machine, one activation timeout. It used to be two: the
/// pool kept slots while `tenancy::api` kept its own runtime cache and
/// activation registry with a second capacity limit and a second timeout. Two
/// owners had to be kept in step, and a request that disappeared mid-activation
/// left both of them holding a producer that no longer existed.
///
/// Acquisition is cancellation-safe by construction: the caller that starts an
/// attempt owns it, the attempt's guard releases the slot when the future is
/// dropped, and followers observe that terminal outcome instead of waiting.
pub struct Pool {
    /// Slot bookkeeping. Held only for short synchronous sections: no guard
    /// lives across an await, and runtimes removed here are dropped after the
    /// lock is released.
    state: Mutex<LruCache<String, TenantRuntimeSlot>>,
    /// Woken whenever a slot changes state, so a capacity wait re-checks.
    waiters: Arc<tokio::sync::Notify>,
    cap: usize,
    // Read by `evict_idle` and the tracked scheduler job.
    idle_ttl: Duration,
    capacity_wait: Duration,
    // Enforced by `acquire_spec_with_limit` around one factory activation.
    activation_timeout: Duration,
    // Bound for concurrent in-flight requests against a single tenant runtime.
    per_tenant_concurrency: u32,
    factory: Arc<dyn TenantRuntimeFactory<Runtime = TenantRuntime>>,
    shutdown: ShutdownState,
}

/// One activation attempt, owned by the request that started it.
///
/// `Drop` runs when that request is cancelled — a deadline expiring, a client
/// disconnecting — and it is why cancellation cannot strand a tenant. It is
/// synchronous on purpose: cleanup must not depend on another task being
/// scheduled, because the whole failure this closes is work that was left for a
/// task that never ran.
struct ActivationAttempt {
    pool: Arc<Pool>,
    tenant_id: String,
    generation: u64,
    completed: bool,
}

enum AttemptCompletion {
    Published(Result<Arc<TenantRuntime>, MemoryError>),
    Shutdown,
}

impl ActivationAttempt {
    fn complete(&mut self, outcome: Result<Arc<TenantRuntime>, MemoryError>) -> AttemptCompletion {
        self.completed = true;
        let completion = {
            let mut map = self.pool.lock_state();
            let published = self.pool.shutdown.publish_while_running(|| {
                if let Some(slot) = map.get_mut(&self.tenant_id) {
                    slot.finish_attempt(self.generation, outcome.clone(), Instant::now())
                } else {
                    false
                }
            });
            match published {
                None => {
                    if let Some(slot) = map.get_mut(&self.tenant_id) {
                        slot.abandon(self.generation);
                    }
                    AttemptCompletion::Shutdown
                }
                Some(true) => AttemptCompletion::Published(outcome),
                Some(false) => AttemptCompletion::Published(Err(MemoryError::Unavailable(
                    "tenant runtime activation was superseded".into(),
                ))),
            }
        };
        self.pool.waiters.notify_waiters();
        completion
    }
}

impl Drop for ActivationAttempt {
    fn drop(&mut self) {
        if self.completed {
            return;
        }
        // The request that started this attempt is gone. Return the slot to
        // `Absent` — retryable, and deliberately without a failure backoff: the
        // activation did not fail, nobody waited for its answer.
        {
            let mut map = self.pool.lock_state();
            if let Some(slot) = map.get_mut(&self.tenant_id) {
                slot.abandon(self.generation);
            }
        }
        self.pool.waiters.notify_waiters();
    }
}

async fn revoke_handles(runtime: &TenantRuntime) {
    if runtime.mcp_service.recall_pages().retire().await.is_err() {
        crate::http::logging::log_warn(
            "http.runtime.recall_eviction",
            "could not expire recall handles during eviction",
        );
    }
}

impl Pool {
    pub fn new(
        cap: usize,
        idle_ttl: Duration,
        capacity_wait: Duration,
        activation_timeout: Duration,
        per_tenant_concurrency: u32,
        registry: Arc<crate::http::registry::RegistryHandle>,
    ) -> Self {
        Self::with_factory(
            cap,
            idle_ttl,
            capacity_wait,
            activation_timeout,
            per_tenant_concurrency,
            Arc::new(
                crate::bootstrap::integration::tenancy_runtime::RegistryTenantRuntimeFactory::new(
                    Arc::clone(&registry),
                    crate::http::runtime::storage::RuntimeOptions::default(),
                ),
            ),
            ShutdownState::new(),
        )
    }

    /// Build a pool over an explicit factory and shutdown signal.
    ///
    /// The factory seam has two adapters — the registry-backed one in
    /// production and a blocking or failing one in tests — which is what makes
    /// activation behaviour testable without a live control plane. The shutdown
    /// signal is the instance's, so acquisition stops when the server does.
    pub(crate) fn with_factory(
        cap: usize,
        idle_ttl: Duration,
        capacity_wait: Duration,
        activation_timeout: Duration,
        per_tenant_concurrency: u32,
        factory: Arc<dyn TenantRuntimeFactory<Runtime = TenantRuntime>>,
        shutdown: ShutdownState,
    ) -> Self {
        let cap = cap.max(1);
        Self {
            state: Mutex::new(LruCache::new(
                std::num::NonZeroUsize::new(cap).unwrap_or(std::num::NonZeroUsize::MIN),
            )),
            waiters: Arc::new(tokio::sync::Notify::new()),
            cap,
            idle_ttl,
            capacity_wait,
            activation_timeout,
            per_tenant_concurrency,
            factory,
            shutdown,
        }
    }

    /// Spec-default pool: 32 / 15-min / 2-sec / 30-sec / 4.
    pub fn with_defaults(registry: Arc<crate::http::registry::RegistryHandle>) -> Self {
        Self::new(
            DEFAULT_POOL_CAP,
            DEFAULT_IDLE_TTL,
            DEFAULT_CAPACITY_WAIT,
            DEFAULT_ACTIVATION_TIMEOUT,
            DEFAULT_PER_TENANT_CONCURRENCY,
            registry,
        )
    }

    /// Build the runtime pool from the validated HTTP environment contract.
    pub fn from_http_config(
        config: &crate::http::config::HttpConfig,
        registry: Arc<crate::http::registry::RegistryHandle>,
    ) -> Self {
        Self::from_http_config_with_shutdown(
            config,
            registry,
            ShutdownState::new(),
            None,
            Arc::new(crate::embedding::providers::task_runner::BackgroundTaskRunner::new()),
        )
    }

    /// As [`Pool::from_http_config`], sharing the instance's shutdown signal
    /// and carrying the deployment-level policy into every tenant runtime this
    /// pool activates.
    pub(crate) fn from_http_config_with_shutdown(
        config: &crate::http::config::HttpConfig,
        registry: Arc<crate::http::registry::RegistryHandle>,
        shutdown: ShutdownState,
        deployment_policy: Option<crate::http::runtime::bootstrap::DeploymentPolicy>,
        background_task_runner: Arc<crate::embedding::providers::task_runner::BackgroundTaskRunner>,
    ) -> Self {
        let per_tenant_concurrency = config
            .signup_plan_limits
            .as_ref()
            .map_or(DEFAULT_PER_TENANT_CONCURRENCY, |limits| {
                limits.per_tenant_request_concurrency
            });
        let mut options = crate::http::runtime::storage::RuntimeOptions::from_http_config(config)
            .with_background_task_runner(background_task_runner);
        if let Some(policy) = deployment_policy {
            options = options.with_cache_limits(policy.cache_limits);
            options = options.with_lifecycle_config(policy.lifecycle);
            options = options.with_query_logging(
                policy.query_logging_enabled,
                policy.query_log_retention_days,
            );
            options.embedding_similarity_threshold = policy.embedding_similarity_threshold;
            options.claim_config = policy.claim_config;
            if let Some(extractor) = policy.entity_extractor {
                options = options.with_entity_extractor(extractor);
            }
            if let Some(embedding) = policy.embedding {
                options = options.with_embedding_policy(embedding);
            }
        }
        Self::with_factory(
            config.pool_cap,
            config.runtime_idle_ttl,
            config.runtime_capacity_wait,
            config.runtime_activation_timeout,
            per_tenant_concurrency,
            Arc::new(
                crate::bootstrap::integration::tenancy_runtime::RegistryTenantRuntimeFactory::new(
                    registry, options,
                ),
            ),
            shutdown,
        )
    }

    /// The configured maximum number of concurrently resident runtimes.
    ///
    /// No caller reads this today: `/health/ready` and the metrics
    /// report the configured value from `HttpConfig` rather than from
    /// the pool, so this is the pool's own view of its bound and is
    /// kept as the place a caller would read it from.
    pub fn capacity(&self) -> usize {
        self.cap
    }

    /// Clone the bounded set of currently resident runtimes.
    ///
    /// Loading and failed slots do not own runtimes. The pool lock is held only
    /// while these at-most-`cap` handles are cloned; callers may await owner
    /// snapshots after this method returns without blocking eviction.
    pub(crate) fn resident_runtime_handles(&self) -> Vec<Arc<TenantRuntime>> {
        self.lock_state()
            .iter()
            .filter_map(|(_, slot)| match &slot.state {
                SlotState::Ready { runtime } | SlotState::Draining { runtime } => {
                    Some(Arc::clone(runtime))
                }
                SlotState::Absent | SlotState::Loading | SlotState::Failed { .. } => None,
            })
            .collect()
    }

    /// Take the slot bookkeeping lock.  Poisoning is ignored rather than propagated: every critical section here is a few field writes with no fallible step, so a panic elsewhere cannot leave the map inconsistent, and refusing every later request because an unrelated task panicked would turn one failure into an outage.
    /// Take the slot bookkeeping lock.
    ///
    /// Poisoning is ignored rather than propagated: every critical section here
    /// is a few field writes with no fallible step, so a panic elsewhere cannot
    /// leave the map inconsistent, and refusing every later request because an
    /// unrelated task panicked would turn one failure into an outage.
    fn lock_state(&self) -> MutexGuard<'_, LruCache<String, TenantRuntimeSlot>> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn revision(&self, spec: &TenantRuntimeSpec, per_tenant_concurrency: u32) -> RuntimeRevision {
        RuntimeRevision {
            plan_version: spec.plan_version,
            schema_version: spec.schema_version,
            concurrency: per_tenant_concurrency.max(1),
        }
    }

    /// The next time an unpinned slot may become reclaimable without an
    /// external notification.
    fn next_reclaimable_at(
        &self,
        map: &LruCache<String, TenantRuntimeSlot>,
        now: Instant,
    ) -> Option<Instant> {
        map.iter()
            .filter(|(_, slot)| slot.pins.load(Ordering::SeqCst) == 0)
            .filter_map(|(_, slot)| match &slot.state {
                SlotState::Ready { .. } => slot
                    .last_used
                    .checked_add(self.idle_ttl)
                    .filter(|expiry| *expiry > now),
                SlotState::Failed { retry_at } if *retry_at > now => Some(*retry_at),
                _ => None,
            })
            .min()
    }

    fn no_room(&self, map: &LruCache<String, TenantRuntimeSlot>, now: Instant) -> Decision {
        Decision::NoRoom {
            next_expiry: self.next_reclaimable_at(map, now),
        }
    }

    /// Decide what the caller should do, mutating the map where that is the
    /// decision (starting an attempt, reclaiming room).
    fn decide(
        &self,
        map: &mut LruCache<String, TenantRuntimeSlot>,
        identity: &TenantRuntimeIdentity,
        revision: RuntimeRevision,
        now: Instant,
    ) -> Decision {
        if let Some(slot) = map.get_mut(&identity.tenant_id) {
            if &slot.identity != identity {
                return Decision::ForeignBinding;
            }
            if matches!(slot.state, SlotState::Loading) {
                if let Some(receiver) = slot.subscribe() {
                    return Decision::Follow(receiver);
                }
                return self.no_room(map, now);
            }
            if slot.revision == revision && slot.in_negative_backoff(now) {
                return Decision::Backoff;
            }
            match std::mem::replace(&mut slot.state, SlotState::Absent) {
                SlotState::Ready { runtime } => {
                    if slot.revision == revision {
                        slot.state = SlotState::Ready {
                            runtime: Arc::clone(&runtime),
                        };
                        let semaphore = Arc::clone(&slot.concurrency);
                        let reservation =
                            SlotReservation::acquire(&slot.pins, Arc::clone(&self.waiters));
                        slot.last_used = now;
                        return Decision::Serve {
                            runtime,
                            semaphore,
                            reservation,
                        };
                    }
                    // Stop admitting work to the old revision. Existing guards
                    // keep their runtime alive, while this slot blocks new
                    // activation until all those guards have released their pins.
                    slot.state = SlotState::Draining { runtime };
                    slot.revision = revision;
                    return if slot.pins.load(Ordering::SeqCst) == 0 {
                        self.retire_draining(slot)
                    } else {
                        Decision::Drain
                    };
                }
                SlotState::Draining { runtime } => {
                    slot.state = SlotState::Draining { runtime };
                    slot.revision = revision;
                    return if slot.pins.load(Ordering::SeqCst) == 0 {
                        self.retire_draining(slot)
                    } else {
                        Decision::Drain
                    };
                }
                SlotState::Failed { retry_at } if retry_at > now && slot.revision == revision => {
                    slot.state = SlotState::Failed { retry_at };
                    return Decision::Backoff;
                }
                SlotState::Absent | SlotState::Failed { .. } => {}
                SlotState::Loading => {
                    slot.state = SlotState::Loading;
                    return Decision::NoRoom { next_expiry: None };
                }
            }

            slot.revision = revision;
            slot.concurrency = Arc::new(Semaphore::new(revision.concurrency.max(1) as usize));
            let (generation, _receiver) = slot.begin_loading();
            return Decision::Lead { generation };
        }

        if map.len() >= self.cap {
            let victim = map
                .iter()
                .find(|(_, slot)| slot.is_reclaimable(now, self.idle_ttl))
                .map(|(tenant_id, _)| tenant_id.clone());
            match victim {
                // Removing before inserting matters: `LruCache::put` evicts the
                // least-recently-used entry when the map is full, and that entry
                // may be pinned or mid-activation.
                Some(victim) => {
                    let Some(retired) = map.pop(&victim) else {
                        return self.no_room(map, now);
                    };
                    return Decision::Reclaim(retired);
                }
                None => return self.no_room(map, now),
            }
        }
        map.put(
            identity.tenant_id.clone(),
            TenantRuntimeSlot::new(identity.clone(), revision),
        );
        let Some(slot) = map.get_mut(&identity.tenant_id) else {
            // Unreachable: the entry was inserted immediately above.
            return self.no_room(map, now);
        };
        let (generation, _receiver) = slot.begin_loading();
        Decision::Lead { generation }
    }

    /// Move a drained runtime out of its slot and return it to the caller for
    /// destruction after the pool state lock is released.
    fn retire_draining(&self, slot: &mut TenantRuntimeSlot) -> Decision {
        match std::mem::replace(&mut slot.state, SlotState::Absent) {
            SlotState::Draining { runtime } => {
                slot.concurrency =
                    Arc::new(Semaphore::new(slot.revision.concurrency.max(1) as usize));
                Decision::Retire(runtime)
            }
            other => {
                slot.state = other;
                Decision::NoRoom { next_expiry: None }
            }
        }
    }

    /// Remove idle, unpinned Ready runtimes. Dropping the last runtime
    /// handle closes its tenant-bound stores; no data or Registry row is removed.
    pub async fn evict_idle(&self) -> usize {
        let now = Instant::now();
        let mut unloaded = Vec::new();
        let mut removed_any = false;
        {
            let mut map = self.lock_state();
            let candidates: Vec<String> = map
                .iter()
                .filter(|(_, slot)| slot.is_reclaimable(now, self.idle_ttl))
                .map(|(tenant_id, _)| tenant_id.clone())
                .collect();
            for tenant_id in candidates {
                if let Some(slot) = map.pop(&tenant_id) {
                    removed_any = true;
                    if let SlotState::Ready { runtime } = slot.state {
                        unloaded.push(runtime);
                    }
                }
            }
        }
        // Runtimes are dropped here, outside the lock: closing a tenant's stores
        // can block, and nothing else may be waiting on bookkeeping.
        let evicted = unloaded.len();
        for runtime in unloaded {
            revoke_handles(&runtime).await;
        }
        if removed_any {
            self.waiters.notify_waiters();
        }
        evicted
    }

    /// Tracked scheduler job for idle runtime eviction.
    pub fn eviction_scheduler_job(pool: Arc<Self>) -> crate::http::leases::scheduler::SchedulerJob {
        crate::http::leases::scheduler::SchedulerJob::new(
            crate::http::leases::scheduler::MaintenanceJob::RuntimeEviction,
            move |_registry, _schedule| {
                let pool = pool.clone();
                Box::pin(async move {
                    let _ = pool.evict_idle().await;
                    Ok(())
                })
            },
        )
    }

    async fn acquire_tenant_permit(
        &self,
        semaphore: Arc<Semaphore>,
        deadline: Instant,
    ) -> Result<OwnedSemaphorePermit, PoolError> {
        let shutdown = self.shutdown.token();
        tokio::select! {
            biased;
            _ = shutdown.cancelled() => Err(PoolError::ShuttingDown),
            acquired = tokio::time::timeout_at(deadline.into(), semaphore.acquire_owned()) => {
                match acquired {
                    Ok(Ok(permit)) => Ok(permit),
                    // The semaphore is closed only when the slot is gone.
                    Ok(Err(_)) => Err(PoolError::ShuttingDown),
                    Err(_) => Err(PoolError::CapacityTimeout),
                }
            }
        }
    }

    /// Acquire a runtime for the given tenant.
    pub async fn acquire_or_wait(
        self: &Arc<Self>,
        tenant: &Tenant,
    ) -> Result<OperationGuard, PoolError> {
        self.acquire_or_wait_with_limit(tenant, self.per_tenant_concurrency)
            .await
    }

    /// Acquire using the tenant's durable plan concurrency limit. Existing
    /// callers retain `acquire_or_wait`; HTTP passes the loaded plan here so a
    /// plan change cannot be replaced by the process default on cold activation.
    pub async fn acquire_or_wait_with_limit(
        self: &Arc<Self>,
        tenant: &Tenant,
        per_tenant_concurrency: u32,
    ) -> Result<OperationGuard, PoolError> {
        self.acquire_spec_with_limit(
            &crate::tenancy::api::TenantRuntimeSpec {
                tenant_id: tenant.id.clone(),
                namespace: tenant.namespace_binding.namespace.clone(),
                database: tenant.namespace_binding.database.clone(),
                plan_version: tenant.plan_version,
                schema_version: tenant.schema_version,
                // A caller that reached this method already proved the tenant
                // is `Ready`; the request path refuses every other status
                // before it gets here. A maintenance caller wanting to bind a
                // deleting tenant goes through `acquire_spec_with_limit` with
                // a spec that states the status itself.
                status: crate::tenancy::api::TenantLifecycleStatus::Ready,
            },
            per_tenant_concurrency,
        )
        .await
    }

    pub async fn acquire_spec_with_limit(
        self: &Arc<Self>,
        spec: &TenantRuntimeSpec,
        per_tenant_concurrency: u32,
    ) -> Result<OperationGuard, PoolError> {
        let identity = spec.identity();
        let revision = self.revision(spec, per_tenant_concurrency);
        let capacity_deadline = Instant::now() + self.capacity_wait;

        loop {
            if self.shutdown.is_shutting_down() {
                return Err(PoolError::ShuttingDown);
            }
            // Registered before the decision, so a release that lands between
            // the check and the wait still wakes this caller.
            let notified = self.waiters.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            let decision = {
                let mut map = self.lock_state();
                self.decide(&mut map, &identity, revision, Instant::now())
            };

            match decision {
                Decision::Serve {
                    runtime,
                    semaphore,
                    reservation,
                } => {
                    let permit = self
                        .acquire_tenant_permit(semaphore, Instant::now() + self.capacity_wait)
                        .await?;
                    // Acquiring a permit is not the final handoff: shutdown
                    // may begin after that await. Publish the lease through the
                    // same gate that fences runtime activation.
                    return self
                        .shutdown
                        .publish_while_running(|| reservation.into_guard(runtime, permit))
                        .ok_or(PoolError::ShuttingDown);
                }
                Decision::Backoff => return Err(PoolError::ActivationFailed),
                Decision::Drain => {
                    if Instant::now() >= capacity_deadline {
                        return Err(PoolError::CapacityTimeout);
                    }
                    let shutdown = self.shutdown.token();
                    tokio::select! {
                        _ = notified => {}
                        _ = shutdown.cancelled() => return Err(PoolError::ShuttingDown),
                        _ = tokio::time::sleep_until(capacity_deadline.into()) => {
                            return Err(PoolError::CapacityTimeout);
                        }
                    }
                }
                Decision::Retire(runtime) => {
                    // Runtime teardown closes tenant stores and may be slow.
                    // This branch runs after `decide` released the pool lock.
                    revoke_handles(&runtime).await;
                    drop(runtime);
                    self.waiters.notify_waiters();
                }
                Decision::Reclaim(slot) => {
                    // The last runtime reference is dropped outside the global
                    // bookkeeping lock; an eviction never blocks other tenants.
                    if let SlotState::Ready { runtime } | SlotState::Draining { runtime } =
                        &slot.state
                    {
                        revoke_handles(runtime).await;
                    }
                    drop(slot);
                    self.waiters.notify_waiters();
                }
                Decision::ForeignBinding => {
                    crate::http::logging::log_warn(
                        "http.runtime.binding_conflict",
                        &format!(
                            "tenant {} is resident for a different namespace or database",
                            identity.tenant_id
                        ),
                    );
                    return Err(PoolError::ActivationFailed);
                }
                Decision::Follow(mut receiver) => {
                    let shutdown = self.shutdown.token();
                    let outcome = tokio::select! {
                        _ = shutdown.cancelled() => return Err(PoolError::ShuttingDown),
                        changed = receiver.wait_for(|value| value.is_some()) => match changed {
                            Ok(value) => value.clone().unwrap_or_else(|| {
                                Err(MemoryError::Unavailable(
                                    "tenant runtime activation reported no outcome".into(),
                                ))
                            }),
                            // The attempt's guard dropped the sender without an
                            // answer: the request that owned it went away.
                            Err(_) => Err(MemoryError::Unavailable(
                                "tenant runtime activation was abandoned".into(),
                            )),
                        },
                    };
                    match outcome {
                        Ok(()) => continue,
                        Err(_) => return Err(PoolError::ActivationFailed),
                    }
                }
                Decision::Lead { generation } => {
                    let mut attempt = ActivationAttempt {
                        pool: Arc::clone(self),
                        tenant_id: identity.tenant_id.clone(),
                        generation,
                        completed: false,
                    };
                    let shutdown = self.shutdown.token();
                    let activation = tokio::select! {
                        biased;
                        _ = shutdown.cancelled() => {
                            // The guard is dropped with the attempt, returning
                            // the slot to `Absent` rather than leaving a
                            // producer behind.
                            return Err(PoolError::ShuttingDown);
                        }
                        activation = tokio::time::timeout(
                            self.activation_timeout,
                            self.factory.activate(spec.clone()),
                        ) => match activation {
                            Ok(Ok(runtime)) => Ok(Arc::new(runtime)),
                            Ok(Err(RuntimeFactoryError::Storage(error))) => Err(error),
                            Err(_) => Err(MemoryError::Unavailable(
                                "tenant runtime activation timed out".into(),
                            )),
                        },
                    };
                    match attempt.complete(activation) {
                        AttemptCompletion::Published(Ok(_)) => continue,
                        AttemptCompletion::Shutdown => return Err(PoolError::ShuttingDown),
                        AttemptCompletion::Published(Err(error)) => {
                            crate::http::logging::log_warn(
                                "http.runtime.activation_failed",
                                &format!("tenant {}: {error}", identity.tenant_id),
                            );
                            return Err(PoolError::ActivationFailed);
                        }
                    }
                }
                Decision::NoRoom { next_expiry } => {
                    if Instant::now() >= capacity_deadline {
                        return Err(PoolError::CapacityTimeout);
                    }
                    let shutdown = self.shutdown.token();
                    let wake_at = next_expiry
                        .map_or(capacity_deadline, |expiry| expiry.min(capacity_deadline));
                    tokio::select! {
                        _ = notified => {}
                        _ = shutdown.cancelled() => return Err(PoolError::ShuttingDown),
                        _ = tokio::time::sleep_until(wake_at.into()) => {
                            if wake_at >= capacity_deadline {
                                return Err(PoolError::CapacityTimeout);
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
