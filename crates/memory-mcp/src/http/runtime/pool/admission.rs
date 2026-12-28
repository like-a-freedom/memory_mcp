use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tokio::sync::{OwnedSemaphorePermit, Semaphore};

/// Admission gate. Provides global request and subscription
/// budgets plus the `AdmissionPermit` RAII handle.
pub struct AdmissionGate {
    requests: Arc<Semaphore>,
    subscriptions: Arc<Semaphore>,
    closed: AtomicBool,
}

impl Default for AdmissionGate {
    fn default() -> Self {
        Self::new(256)
    }
}

impl AdmissionGate {
    /// Default global in-flight request bound. Environment-configurable
    /// override arrives with the quota system.
    pub fn new(global_limit: u32) -> Self {
        Self::new_with_limits(global_limit, 32)
    }

    pub fn new_with_limits(global_limit: u32, subscription_limit: u32) -> Self {
        let request_limit = (global_limit.max(1) as usize).min(Semaphore::MAX_PERMITS);
        let subscription_limit = (subscription_limit.max(1) as usize).min(Semaphore::MAX_PERMITS);
        Self {
            requests: Arc::new(Semaphore::new(request_limit)),
            subscriptions: Arc::new(Semaphore::new(subscription_limit)),
            closed: AtomicBool::new(false),
        }
    }

    /// Back-compat with the earlier constructor.
    pub fn open() -> Self {
        Self::default()
    }

    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    pub fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
        self.requests.close();
        self.subscriptions.close();
    }

    fn semaphore_for(&self, subscription: bool) -> &Arc<Semaphore> {
        if subscription {
            &self.subscriptions
        } else {
            &self.requests
        }
    }

    fn permit_for(subscription: bool, permit: OwnedSemaphorePermit) -> AdmissionPermit {
        if subscription {
            AdmissionPermit::Subscription { _permit: permit }
        } else {
            AdmissionPermit::Request { _permit: permit }
        }
    }

    /// Try to acquire one request permit without waiting.
    #[allow(clippy::result_unit_err)] // Spec uses Result<_, ()> as the boolean.
    pub fn try_acquire(self: &Arc<Self>) -> Result<AdmissionPermit, ()> {
        self.try_acquire_for(false)
    }

    /// Try to acquire either a request or a subscription
    /// permit without waiting. Long-lived subscriptions use a
    /// separate bounded budget and never consume ordinary request
    /// capacity.
    #[allow(clippy::result_unit_err)]
    pub fn try_acquire_for(self: &Arc<Self>, subscription: bool) -> Result<AdmissionPermit, ()> {
        if self.is_closed() {
            return Err(());
        }
        let permit = self
            .semaphore_for(subscription)
            .clone()
            .try_acquire_owned()
            .map_err(|_| ())?;
        if self.is_closed() {
            return Err(());
        }
        Ok(Self::permit_for(subscription, permit))
    }

    /// Acquire one ordinary request permit, waiting FIFO up to `wait` when the
    /// gate is momentarily full. Returns `Err(())` immediately if the gate is
    /// closed (including while waiting) or `wait` expires.
    #[allow(clippy::result_unit_err)]
    pub async fn acquire_request_within(
        self: &Arc<Self>,
        wait: Duration,
    ) -> Result<AdmissionPermit, ()> {
        if let Ok(permit) = self.try_acquire_for(false) {
            return Ok(permit);
        }
        if self.is_closed() || wait.is_zero() {
            return Err(());
        }
        match tokio::time::timeout(wait, self.requests.clone().acquire_owned()).await {
            Ok(Ok(permit)) if !self.is_closed() => Ok(Self::permit_for(false, permit)),
            _ => Err(()),
        }
    }
}

/// Owned RAII permit. Moving the permit into a
/// `ResponseLease` keeps it alive for the body lifetime.
pub enum AdmissionPermit {
    Request { _permit: OwnedSemaphorePermit },
    Subscription { _permit: OwnedSemaphorePermit },
}

#[cfg(test)]
mod admission_gate_tests {
    use super::AdmissionGate;
    use std::sync::Arc;
    use std::time::Duration;

    #[test]
    fn request_budget_refuses_acquisitions_above_its_limit() {
        let gate = Arc::new(AdmissionGate::new(1));
        let _first = gate.try_acquire().expect("first request permit");

        assert!(gate.try_acquire().is_err());
    }

    #[test]
    fn subscriptions_use_a_separate_budget_from_requests() {
        let gate = Arc::new(AdmissionGate::new(1));
        let request = gate.try_acquire().expect("request permit");
        let subscription = gate
            .try_acquire_for(true)
            .expect("subscription has its own budget");

        assert!(gate.try_acquire().is_err());
        drop(request);
        drop(subscription);
        assert!(gate.try_acquire().is_ok());
    }

    #[tokio::test(start_paused = true)]
    async fn request_wait_acquires_slot_released_before_deadline() {
        let gate = Arc::new(AdmissionGate::new(2));
        let _first = gate.try_acquire().expect("first slot");
        let second = gate.try_acquire().expect("second slot");

        let waiter = tokio::spawn({
            let gate = gate.clone();
            async move { gate.acquire_request_within(Duration::from_secs(1)).await }
        });
        tokio::task::yield_now().await;
        assert!(!waiter.is_finished());

        drop(second);
        let permit = waiter.await.expect("waiter task");
        assert!(permit.is_ok());
    }

    #[tokio::test(start_paused = true)]
    async fn request_wait_times_out_when_capacity_stays_exhausted() {
        let gate = Arc::new(AdmissionGate::new(1));
        let _held = gate.try_acquire().expect("held slot");

        let result = gate.acquire_request_within(Duration::from_millis(50)).await;
        assert!(result.is_err());
    }

    #[tokio::test(start_paused = true)]
    async fn request_wait_fails_immediately_when_wait_is_zero() {
        let gate = Arc::new(AdmissionGate::new(1));
        let _held = gate.try_acquire().expect("held slot");

        let result = gate.acquire_request_within(Duration::ZERO).await;
        assert!(result.is_err());
    }

    #[tokio::test(start_paused = true)]
    async fn request_wait_wakes_and_fails_when_gate_closes() {
        let gate = Arc::new(AdmissionGate::new(1));
        let _held = gate.try_acquire().expect("held slot");

        let waiter = tokio::spawn({
            let gate = gate.clone();
            async move { gate.acquire_request_within(Duration::from_secs(60)).await }
        });
        tokio::task::yield_now().await;
        assert!(!waiter.is_finished());

        gate.close();
        let result = tokio::time::timeout(Duration::from_millis(10), waiter)
            .await
            .expect("close must wake waiter immediately")
            .expect("waiter task");
        assert!(result.is_err());
    }

    #[tokio::test(start_paused = true)]
    async fn request_wait_drop_does_not_leak_permits() {
        let gate = Arc::new(AdmissionGate::new(1));
        let held = gate.try_acquire().expect("held slot");

        let waiter = tokio::spawn({
            let gate = gate.clone();
            async move { gate.acquire_request_within(Duration::from_secs(10)).await }
        });
        tokio::task::yield_now().await;
        waiter.abort();
        let _ = waiter.await;

        drop(held);
        assert!(gate.try_acquire().is_ok());
    }

    #[tokio::test(start_paused = true)]
    async fn request_wait_serves_waiters_in_fifo_order() {
        let gate = Arc::new(AdmissionGate::new(1));
        let held = gate.try_acquire().expect("held slot");

        let first = tokio::spawn({
            let gate = gate.clone();
            async move { gate.acquire_request_within(Duration::from_secs(10)).await }
        });
        tokio::task::yield_now().await;

        let second = tokio::spawn({
            let gate = gate.clone();
            async move { gate.acquire_request_within(Duration::from_secs(10)).await }
        });
        tokio::task::yield_now().await;

        drop(held);
        tokio::task::yield_now().await;
        assert!(first.is_finished());
        assert!(!second.is_finished());

        let first_permit = first.await.expect("first task").expect("first permit");
        drop(first_permit);
        assert!(second.await.expect("second task").is_ok());
    }
}
