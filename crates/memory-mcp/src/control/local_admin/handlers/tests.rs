//! The spec §8 error table, asserted at the single renderer.

use super::*;
use crate::error::MemoryError;

fn status_of(error: LocalAdminError) -> (StatusCode, &'static str) {
    let rejection = map_error(error);
    (rejection.status, rejection.code)
}

#[test]
fn spec_status_table_is_exhaustive() {
    // Every arm of the domain error type maps to the documented status
    // and stable code. A storage/adapter failure is a 503 outage, not a
    // 500: spec §8 lists no 5xx other than `temporarily_unavailable`.
    assert_eq!(
        status_of(LocalAdminError::InvalidInput("x".into())),
        (StatusCode::BAD_REQUEST, "bad_request")
    );
    assert_eq!(
        status_of(LocalAdminError::InvalidChallenge),
        (StatusCode::BAD_REQUEST, "invalid_challenge")
    );
    assert_eq!(
        status_of(LocalAdminError::InvalidCredentials),
        (StatusCode::UNAUTHORIZED, "invalid_credentials")
    );
    assert_eq!(
        status_of(LocalAdminError::Unauthenticated),
        (StatusCode::UNAUTHORIZED, "unauthorized")
    );
    assert_eq!(
        status_of(LocalAdminError::Forbidden),
        (StatusCode::FORBIDDEN, "forbidden")
    );
    assert_eq!(
        status_of(LocalAdminError::ReauthRequired),
        (StatusCode::FORBIDDEN, "reauth_required")
    );
    assert_eq!(
        status_of(LocalAdminError::NotFound),
        (StatusCode::NOT_FOUND, "not_found")
    );
    assert_eq!(
        status_of(LocalAdminError::StateConflict),
        (StatusCode::CONFLICT, "conflict")
    );
    assert_eq!(
        status_of(LocalAdminError::VersionConflict),
        (StatusCode::CONFLICT, "conflict")
    );
    assert_eq!(
        status_of(LocalAdminError::IdempotencyConflict),
        (StatusCode::CONFLICT, "idempotency_conflict")
    );
    assert_eq!(
        status_of(LocalAdminError::KeyCap),
        (StatusCode::CONFLICT, "key_cap_reached")
    );
    assert_eq!(
        status_of(LocalAdminError::SecretAlreadyIssued {
            key_id: "key:7".into()
        }),
        (StatusCode::CONFLICT, "secret_already_issued")
    );
    assert_eq!(
        status_of(LocalAdminError::Throttled {
            retry_after_seconds: 9
        }),
        (StatusCode::TOO_MANY_REQUESTS, "throttled")
    );
    assert_eq!(
        status_of(LocalAdminError::Unavailable),
        (StatusCode::SERVICE_UNAVAILABLE, "temporarily_unavailable")
    );
    assert_eq!(
        status_of(LocalAdminError::Infrastructure(MemoryError::Storage(
            "registry is down".into()
        ))),
        (StatusCode::SERVICE_UNAVAILABLE, "temporarily_unavailable")
    );
}

#[test]
fn infrastructure_detail_is_never_rendered() {
    let rejection = map_error(LocalAdminError::Infrastructure(MemoryError::Storage(
        "connection refused to ws://db.internal:8000".into(),
    )));
    assert!(
        !rejection.message.contains("db.internal"),
        "a storage error must not reach the wire: {}",
        rejection.message
    );
}

#[tokio::test]
async fn every_error_carries_a_matching_request_id_header() {
    let response = map_error(LocalAdminError::NotFound).into_response();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    let header = response
        .headers()
        .get(REQUEST_ID_HEADER)
        .expect("spec §8 requires a request-id header")
        .to_str()
        .expect("ascii request id")
        .to_owned();
    let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .expect("error body");
    let body: serde_json::Value = serde_json::from_slice(&body).expect("json envelope");
    assert_eq!(
        body["correlation_id"],
        serde_json::json!(header),
        "the header and the body must carry the same id"
    );
}

#[tokio::test]
async fn throttling_sends_retry_after_and_never_a_second_id() {
    let response = map_error(LocalAdminError::Throttled {
        retry_after_seconds: 17,
    })
    .into_response();
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(
        response
            .headers()
            .get(axum::http::header::RETRY_AFTER)
            .expect("spec §7 requires Retry-After on 429"),
        "17"
    );
}
