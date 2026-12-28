use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use tokio::sync::{OwnedSemaphorePermit, Semaphore};

/// Why an admission acquisition failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdmissionRefusal {
    Closed,
    Exhausted,
}

struct WaitingGuard<'a>(&'a AtomicUsize);

impl<'a> WaitingGuard<'a> {
    fn enter(counter: &'a AtomicUsize) -> Self {
        counter.fetch_add(1, Ordering::Release);
        Self(counter)
    }
}

impl Drop for WaitingGuard<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Admission gate. Provides global request and subscription
/// budgets plus the `AdmissionPermit` RAII handle.
pub struct AdmissionGate {
    requests: Arc<Semaphore>,
    subscriptions: Arc<Semaphore>,
    waiting: AtomicUsize,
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
            waiting: AtomicUsize::new(0),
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

    /// Number of ordinary request callers currently queued for a permit.
    pub fn waiting_requests(&self) -> usize {
        self.waiting.load(Ordering::Acquire)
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
    /// gate is momentarily full. Returns `AdmissionRefusal::Closed` immediately
    /// if the gate is closed (including while waiting) or
    /// `AdmissionRefusal::Exhausted` if `wait` is zero or expires before
    /// handoff completes.
    pub async fn acquire_request_within(
        self: &Arc<Self>,
        wait: Duration,
    ) -> Result<AdmissionPermit, AdmissionRefusal> {
        if self.is_closed() {
            return Err(AdmissionRefusal::Closed);
        }
        if wait.is_zero() {
            return Err(AdmissionRefusal::Exhausted);
        }
        let deadline = tokio::time::Instant::now().checked_add(wait);
        if let Ok(permit) = self.try_acquire_for(false) {
            if deadline.is_some_and(|limit| tokio::time::Instant::now() >= limit) {
                return Err(AdmissionRefusal::Exhausted);
            }
            return Ok(permit);
        }
        if self.is_closed() {
            return Err(AdmissionRefusal::Closed);
        }
        let _waiting = WaitingGuard::enter(&self.waiting);
        let acquire = self.requests.clone().acquire_owned();
        let acquired = match deadline {
            Some(limit) => tokio::time::timeout_at(limit, acquire).await,
            None => Ok(acquire.await),
        };
        match acquired {
            Ok(Ok(permit)) => {
                if self.is_closed() {
                    Err(AdmissionRefusal::Closed)
                } else if deadline.is_some_and(|limit| tokio::time::Instant::now() >= limit) {
                    Err(AdmissionRefusal::Exhausted)
                } else {
                    Ok(Self::permit_for(false, permit))
                }
            }
            Ok(Err(_)) => Err(AdmissionRefusal::Closed),
            Err(_) => {
                if self.is_closed() {
                    Err(AdmissionRefusal::Closed)
                } else {
                    Err(AdmissionRefusal::Exhausted)
                }
            }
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
    use super::{AdmissionGate, AdmissionRefusal};
    use std::future::Future;
    use std::pin::{Pin, pin};
    use std::sync::Arc;
    use std::task::Poll;
    use std::time::Duration;

    async fn poll_once<F: Future>(mut future: Pin<&mut F>) -> Poll<F::Output> {
        std::future::poll_fn(|cx| Poll::Ready(future.as_mut().poll(cx))).await
    }

    async fn assert_pending_once<F: Future>(future: Pin<&mut F>) {
        assert!(
            poll_once(future).await.is_pending(),
            "the acquisition must be waiting"
        );
    }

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

        let mut waiter = pin!(gate.acquire_request_within(Duration::from_secs(1)));
        assert_pending_once(waiter.as_mut()).await;

        drop(second);
        assert!(matches!(poll_once(waiter).await, Poll::Ready(Ok(_))));
        assert_eq!(gate.waiting_requests(), 0);
    }

    #[tokio::test(start_paused = true)]
    async fn request_wait_times_out_when_capacity_stays_exhausted() {
        let gate = Arc::new(AdmissionGate::new(1));
        let _held = gate.try_acquire().expect("held slot");

        let result = gate.acquire_request_within(Duration::from_millis(50)).await;
        assert!(matches!(result, Err(AdmissionRefusal::Exhausted)));
    }

    #[tokio::test(start_paused = true)]
    async fn request_wait_fails_immediately_when_wait_is_zero() {
        let gate = Arc::new(AdmissionGate::new(1));

        // Even with a free slot, a zero wait budget must refuse immediately.
        let result = gate.acquire_request_within(Duration::ZERO).await;
        assert!(matches!(result, Err(AdmissionRefusal::Exhausted)));
    }

    #[tokio::test(start_paused = true)]
    async fn request_wait_rejects_permit_ready_at_deadline() {
        let gate = Arc::new(AdmissionGate::new(1));
        let held = gate.try_acquire().expect("held slot");

        let mut waiter = pin!(gate.acquire_request_within(Duration::from_millis(50)));
        assert_pending_once(waiter.as_mut()).await;

        tokio::time::advance(Duration::from_millis(50)).await;
        drop(held);

        let result = waiter.await;
        assert!(matches!(result, Err(AdmissionRefusal::Exhausted)));
        assert!(
            gate.try_acquire().is_ok(),
            "rejected permit must be returned"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn request_wait_wakes_and_fails_when_gate_closes() {
        let gate = Arc::new(AdmissionGate::new(1));
        let _held = gate.try_acquire().expect("held slot");

        let mut waiter = pin!(gate.acquire_request_within(Duration::from_secs(60)));
        assert_pending_once(waiter.as_mut()).await;

        gate.close();
        match poll_once(waiter).await {
            Poll::Ready(Err(AdmissionRefusal::Closed)) => {}
            _ => panic!("close must immediately resolve waiter as Closed"),
        }
    }

    #[tokio::test(start_paused = true)]
    async fn request_wait_drop_after_permit_handoff_does_not_leak_permits() {
        let gate = Arc::new(AdmissionGate::new(1));
        let held = gate.try_acquire().expect("held slot");

        let mut first = Box::pin(gate.acquire_request_within(Duration::from_secs(10)));
        assert_pending_once(first.as_mut()).await;

        let mut second = pin!(gate.acquire_request_within(Duration::from_secs(10)));
        assert_pending_once(second.as_mut()).await;

        // Release hands the permit to `first`; drop `first` before polling it again.
        drop(held);
        drop(first);

        assert!(matches!(poll_once(second).await, Poll::Ready(Ok(_))));
    }

    #[tokio::test(start_paused = true)]
    async fn request_wait_serves_waiters_in_fifo_order() {
        let gate = Arc::new(AdmissionGate::new(1));
        let held = gate.try_acquire().expect("held slot");

        let mut first = pin!(gate.acquire_request_within(Duration::from_secs(10)));
        assert_pending_once(first.as_mut()).await;

        let mut second = pin!(gate.acquire_request_within(Duration::from_secs(10)));
        assert_pending_once(second.as_mut()).await;

        drop(held);
        // Second waiter must remain pending even before the first is polled again.
        assert_pending_once(second.as_mut()).await;

        let first_permit = match poll_once(first).await {
            Poll::Ready(Ok(permit)) => permit,
            _ => panic!("first waiter must receive the released permit"),
        };
        assert_pending_once(second.as_mut()).await;

        drop(first_permit);
        assert!(matches!(poll_once(second).await, Poll::Ready(Ok(_))));
    }
}
