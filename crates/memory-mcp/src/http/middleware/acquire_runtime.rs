//! Tenant runtime acquisition.
//!
//! Runs after `authenticate` so the principal is available. Resolves
//! the Tenant via `account_resolver`, acquires a global admission
//! permit (or a separate subscription permit for
//! `subscriptions/listen`), and acquires a pinned runtime from the
//! pool. On any error returns a clean 4xx/5xx so the caller never
//! sees a half-acquired state.

use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use std::sync::Arc;

use crate::http::HttpState;
use crate::http::principal::AuthenticatedPrincipal;
use crate::http::runtime::guard::{AdmissionPermitRef, OperationGuardRef};
use crate::http::runtime::pool::AdmissionRefusal;
use crate::operations::quota::{QuotaDecision, QuotaPlan};

use super::preflight::{ValidatedMcpRequest, quota_denied_response};

/// Tenant runtime acquisition. Runs after `authenticate` so the
/// principal is available. See the module docs for the full state
/// machine.
pub async fn acquire_runtime(
    axum::extract::State(state): axum::extract::State<Arc<HttpState>>,
    mut req: axum::extract::Request,
    next: Next,
) -> Response {
    // Keep quota failures correlated even when the response only carries
    // a generic service error.
    let request_id = req
        .extensions()
        .get::<crate::http::logging::RequestId>()
        .copied();
    let Some(principal) = req.extensions().get::<AuthenticatedPrincipal>().cloned() else {
        return (
            axum::http::StatusCode::UNAUTHORIZED,
            "missing authenticated principal",
        )
            .into_response();
    };
    let tenant = match crate::tenancy::api::resolve_tenant_runtime(
        state.tenant_resolver.as_ref(),
        principal.account_id(),
    )
    .await
    {
        Ok(tenant) => tenant,
        Err(crate::error::MemoryError::Auth(message)) if message.contains("suspended") => {
            return (axum::http::StatusCode::FORBIDDEN, "tenant suspended").into_response();
        }
        Err(crate::error::MemoryError::NotFound(_)) => {
            return (axum::http::StatusCode::NOT_FOUND, "tenant not found").into_response();
        }
        Err(_) => {
            return (
                axum::http::StatusCode::SERVICE_UNAVAILABLE,
                "tenant unavailable",
            )
                .into_response();
        }
    };
    let validated = req.extensions().get::<ValidatedMcpRequest>().cloned();
    let is_subscription = validated
        .as_ref()
        .is_some_and(|request| request.subscription);
    // Wait briefly for an ordinary request slot (bounded by both the
    // configured capacity wait and the remaining request deadline) so short
    // bursts queue instead of immediately returning 503. Subscriptions stay
    // nonblocking because long-lived streams do not free quickly. Excess
    // traffic is still shed before loading the plan or committing any quota.
    let permit_result = if is_subscription {
        state.admission.try_acquire_for(true).map_err(|()| {
            if state.admission.is_closed() {
                AdmissionRefusal::Closed
            } else {
                AdmissionRefusal::Exhausted
            }
        })
    } else {
        let wait_budget = match crate::platform::request_budget::remaining() {
            Some(remaining) => state.config.runtime_capacity_wait.min(remaining),
            None => state.config.runtime_capacity_wait,
        };
        match state.admission.acquire_request_within(wait_budget).await {
            Ok(permit)
                if crate::platform::request_budget::remaining()
                    .is_some_and(|remaining| remaining.is_zero()) =>
            {
                drop(permit);
                Err(AdmissionRefusal::Exhausted)
            }
            other => other,
        }
    };
    let permit = match permit_result {
        Ok(permit) => permit,
        Err(refusal) => {
            use crate::http::logging::{REQUEST_REFUSED, SUBSCRIPTION_REFUSED, log_warn_at};

            let op = if is_subscription {
                SUBSCRIPTION_REFUSED
            } else {
                REQUEST_REFUSED
            };
            let response_detail = "admission capacity exhausted";
            let log_detail = match refusal {
                AdmissionRefusal::Closed => "admission gate closed",
                AdmissionRefusal::Exhausted => response_detail,
            };
            log_warn_at(op, log_detail, request_id);
            return (axum::http::StatusCode::SERVICE_UNAVAILABLE, response_detail).into_response();
        }
    };
    let ingest_cost = validated.and_then(|request| request.ingest_cost);
    let registry_plan = match state.registry.usage().load_plan(tenant.plan_version).await {
        Ok(plan) => plan,
        Err(error) => {
            crate::http::logging::log_warn_at(
                "http.quota.plan_load_failed",
                &format!("{error}"),
                request_id,
            );
            return (
                axum::http::StatusCode::SERVICE_UNAVAILABLE,
                "quota registry unavailable",
            )
                .into_response();
        }
    };
    let plan = QuotaPlan::from(&registry_plan);
    if let Some((source_bytes, episodes)) = ingest_cost {
        let decision = match state
            .registry
            .usage()
            .reserve_ingest_usage(
                &tenant.tenant_id,
                source_bytes,
                episodes,
                &plan,
                chrono::Utc::now(),
            )
            .await
        {
            Ok(decision) => decision,
            Err(error) => {
                crate::http::logging::log_warn_at(
                    "http.quota.reserve_failed",
                    &format!("{error}"),
                    request_id,
                );
                return (
                    axum::http::StatusCode::SERVICE_UNAVAILABLE,
                    "quota registry unavailable",
                )
                    .into_response();
            }
        };
        if let QuotaDecision::Deny {
            reason,
            retry_after_secs,
            guidance,
        } = decision
        {
            return quota_denied_response(reason, retry_after_secs, guidance);
        }
    }
    let Ok(guard) = state
        .pool
        .acquire_spec_with_limit(&tenant, plan.per_tenant_request_concurrency)
        .await
    else {
        return (
            axum::http::StatusCode::SERVICE_UNAVAILABLE,
            "runtime pool capacity exhausted",
        )
            .into_response();
    };
    // The handler extracts these by `remove::<T>`. Wrap in
    // `Arc` to satisfy axum's `Extension<T: Clone>` bound.
    let permit_ref = AdmissionPermitRef(std::sync::Arc::new(permit));
    let guard_ref = OperationGuardRef(std::sync::Arc::new(guard));
    req.extensions_mut().insert(permit_ref);
    req.extensions_mut().insert(guard_ref);
    let mut resp = next.run(req).await;
    // Log context: hex of the first 8 bytes of the SHA-256 of
    // the tenant id. Cheap and stable across processes.
    use sha2::Digest;
    let digest = sha2::Sha256::digest(tenant.tenant_id.as_bytes());
    let fingerprint = hex::encode(&digest[..8]);
    // Preserve the id `request_log` already recorded: this layer only adds
    // what it resolved, and a fresh id here would orphan the access-log entry
    // that shares the request. Read before the mutable borrow.
    let request_id = resp
        .extensions()
        .get::<crate::http::logging::TenantLogContext>()
        .map_or_default(|ctx| ctx.request_id.clone());
    resp.extensions_mut()
        .insert(crate::http::logging::TenantLogContext {
            credential_kind: principal.credential_kind().to_string(),
            tenant_fingerprint: fingerprint,
            request_id,
        });
    resp
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        Router,
        body::Body,
        http::{Request, StatusCode},
        routing::post,
    };
    use http_body_util::BodyExt;
    use std::time::{Duration, Instant};
    use tower_service::Service;

    struct StubReadyResolver;

    #[async_trait::async_trait]
    impl crate::tenancy::api::ResolveTenantPort for StubReadyResolver {
        async fn resolve_tenant(
            &self,
            account_id: &str,
        ) -> Result<crate::tenancy::api::TenantResolution, crate::error::MemoryError> {
            Ok(crate::tenancy::api::TenantResolution::Ready(
                crate::tenancy::api::TenantRuntimeSpec {
                    tenant_id: format!("tenant-{account_id}"),
                    namespace: "ns".into(),
                    database: "db".into(),
                    plan_version: 1,
                    schema_version: 1,
                    status: crate::tenancy::api::TenantLifecycleStatus::Ready,
                },
            ))
        }
    }

    fn test_principal() -> AuthenticatedPrincipal {
        AuthenticatedPrincipal::ApiKey {
            account: Arc::new(crate::http::registry::models::Account {
                id: "acct-1".into(),
                tenant_id: "tenant-acct-1".into(),
                display_name: None,
                status: crate::http::registry::models::AccountStatus::Active,
                created_at: chrono::Utc::now(),
            }),
            key_id: "ak-1".into(),
            grants: vec!["memory:read".into()],
            verifier_binding: crate::http::principal::KeyVerifierBinding::from(
                &crate::http::registry::models::KeyedVerifier([1; 32]),
            ),
        }
    }

    async fn test_state_with_one_slot() -> Arc<HttpState> {
        let mut state = HttpState::default_for_test().await;
        let inner = Arc::get_mut(&mut state).expect("unique test state");
        inner.config.runtime_capacity_wait = Duration::from_secs(30);
        inner.admission = Arc::new(crate::http::runtime::pool::AdmissionGate::new(1));
        inner.tenant_resolver = Arc::new(StubReadyResolver);
        state
    }

    fn test_request() -> Request<Body> {
        let mut req = Request::builder()
            .method("POST")
            .uri("/mcp")
            .body(Body::empty())
            .expect("request");
        req.extensions_mut().insert(test_principal());
        req
    }

    #[tokio::test]
    async fn inner_request_budget_bounds_admission_wait_without_outer_deadline() {
        let state = test_state_with_one_slot().await;
        let _held = state.admission.try_acquire().expect("held slot");
        let mut router = Router::new()
            .route("/mcp", post(|| async { StatusCode::OK }))
            .layer(axum::middleware::from_fn_with_state(state, acquire_runtime));

        let resp = tokio::time::timeout(
            Duration::from_secs(2),
            crate::platform::request_budget::scope(
                Instant::now() + Duration::from_millis(80),
                router.call(test_request()),
            ),
        )
        .await
        .expect("acquire_runtime must respect ambient request_budget rather than waiting 30s")
        .expect("response");
        assert_eq!(resp.status(), StatusCode::SERVICE_UNAVAILABLE);
        let body = resp.into_body().collect().await.expect("body").to_bytes();
        assert_eq!(&body[..], b"admission capacity exhausted");
    }

    #[tokio::test]
    async fn expired_request_budget_refuses_even_when_slot_is_free() {
        let state = test_state_with_one_slot().await;
        let mut router = Router::new()
            .route("/mcp", post(|| async { StatusCode::OK }))
            .layer(axum::middleware::from_fn_with_state(state, acquire_runtime));

        let resp =
            crate::platform::request_budget::scope(Instant::now(), router.call(test_request()))
                .await
                .expect("response");
        assert_eq!(resp.status(), StatusCode::SERVICE_UNAVAILABLE);
        let body = resp.into_body().collect().await.expect("body").to_bytes();
        assert_eq!(&body[..], b"admission capacity exhausted");
    }
}
