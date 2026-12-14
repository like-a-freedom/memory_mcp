use super::*;

/// Architecture lint: every request construction must go through
/// `crate::base::url(...)`. A single unwrapped site (the `revoke_key`
/// DELETE was exactly that) sends the request to origin-root under a
/// mount base — on a shared host it leaves the prefix entirely, and at
/// the origin root every test stays green, so the gap hides. This checker
/// protects source policy; it is not functional UI behavior coverage.
#[test]
fn architecture_lint_requires_every_request_to_use_the_base_url() {
    let sources = [
        ("admin_api.rs", include_str!("../admin_api.rs")),
        ("browser.rs", include_str!("browser.rs")),
        ("dates.rs", include_str!("dates.rs")),
    ];
    let ctors = ["Request::get(", "Request::post(", "Request::delete("];
    let mut offenders = Vec::new();
    for (file, production) in sources {
        for (number, line) in production.lines().enumerate() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("//") {
                continue;
            }
            if ctors.iter().any(|ctor| line.contains(ctor)) && !line.contains("crate::base::url(") {
                offenders.push(format!("{}:{}: {}", file, number + 1, trimmed));
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "request construction must be wrapped in crate::base::url(...):\n{}",
        offenders.join("\n")
    );
}

/// A missing browser clock must degrade to the server-reported status, not to a
/// guess that a key has expired.
#[test]
fn an_unknown_clock_leaves_the_server_reported_status_alone() {
    let key: ApiKeyMeta = serde_json::from_str(
            r#"{"id":"key:4","name":"ci","status":"active","created_at":"2026-09-19T09:00:00+00:00","expires_at":"2026-09-19T10:00:00+00:00","last_used_at":null}"#,
        )
        .expect("key meta");

    let now = parse_rfc3339_millis("2026-09-20T10:00:00+00:00").expect("now");
    assert_eq!(key.display_status(Some(now)), KeyDisplayStatus::Expired);
    assert_eq!(key.display_status(None), KeyDisplayStatus::Active);
}

// ── Wire format ───────────────────────────────────────

#[test]
fn auth_config_deserializes_every_recognised_method() {
    let local: AuthConfig = serde_json::from_str(r#"{"methods":["local"]}"#).expect("auth config");
    assert_eq!(local.methods, vec![METHOD_LOCAL.to_owned()]);
    assert!(local.has_local());
    assert!(!local.has_oidc());

    let oidc: AuthConfig = serde_json::from_str(r#"{"methods":["oidc"]}"#).expect("auth config");
    assert!(oidc.has_oidc());
    assert!(!oidc.has_local());

    // Both at once is the additive case ADR-0057 exists for, and the two
    // answers are independent: enabling one never changes the other.
    let both: AuthConfig =
        serde_json::from_str(r#"{"methods":["local","oidc"]}"#).expect("auth config");
    assert!(both.has_local());
    assert!(both.has_oidc());
}

#[test]
fn unknown_methods_are_ignored_rather_than_fatal() {
    let other: AuthConfig = serde_json::from_str(r#"{"methods":["saml"]}"#).expect("auth config");
    assert!(!other.has_local());
    assert!(!other.has_oidc());

    // A missing list is an empty set, not a deserialization failure: the
    // page has to be able to say "no method I recognise" either way.
    let missing: AuthConfig = serde_json::from_str(r#"{}"#).expect("auth config");
    assert!(!missing.has_local());
    assert!(!missing.has_oidc());
}

#[test]
fn csrf_response_deserializes() {
    let csrf: CsrfResponse =
        serde_json::from_str(r#"{"csrf_token":"preauth.token"}"#).expect("csrf");
    assert_eq!(csrf.csrf_token, "preauth.token");
}

#[test]
fn challenge_response_deserializes() {
    let view: ChallengeResponse =
        serde_json::from_str(r#"{"username":"operator","expires_at":"2026-09-19T10:15:00+00:00"}"#)
            .expect("challenge");
    assert_eq!(view.username, "operator");
    assert_eq!(view.expires_at, "2026-09-19T10:15:00+00:00");
}

#[test]
fn session_response_deserializes_and_redacts_its_token() {
    let session: SessionResponse = serde_json::from_str(
            r#"{"admin_id":"admin-1","username":"operator","auth_time":"2026-09-19T09:00:00+00:00","absolute_expiry":"2026-09-19T17:00:00+00:00","csrf_token":"session.token"}"#,
        )
        .expect("session");
    assert_eq!(session.admin_id, "admin-1");
    assert_eq!(session.username, "operator");
    assert_eq!(session.auth_time, "2026-09-19T09:00:00+00:00");
    assert_eq!(session.absolute_expiry, "2026-09-19T17:00:00+00:00");
    assert_eq!(session.csrf_token, "session.token");
    assert!(format!("{session:?}").contains("<redacted>"));
    assert!(!format!("{session:?}").contains("session.token"));
}

#[test]
fn client_view_deserializes() {
    let client: ClientView = serde_json::from_str(
            r#"{"account_id":"account:1","tenant_id":"tenant:1","display_name":"Acme","account_status":"active","tenant_status":"ready","plan_version":3,"schema_version":7,"version":42,"provisioning_reason":null}"#,
        )
        .expect("client view");
    assert_eq!(client.account_id, "account:1");
    assert_eq!(client.tenant_id, "tenant:1");
    assert_eq!(client.display_name, "Acme");
    assert_eq!(client.account_status, "active");
    assert_eq!(client.tenant_status, "ready");
    assert_eq!(client.plan_version, 3);
    assert_eq!(client.schema_version, 7);
    assert_eq!(client.version, 42);
    assert_eq!(client.provisioning_reason, None);
    assert!(client.is_ready());
    assert!(client.can_suspend());
    assert!(client.can_issue_keys());
    assert!(!client.can_resume());
}

#[test]
fn client_view_without_reason_field_deserializes() {
    let client: ClientView = serde_json::from_str(
            r#"{"account_id":"account:2","tenant_id":"tenant:2","display_name":"Beta","account_status":"active","tenant_status":"migrating","plan_version":1,"schema_version":1,"version":1}"#,
        )
        .expect("client view");
    assert_eq!(client.provisioning_reason, None);
    assert!(client.is_provisioning());
    assert!(client.stays_visible_when_polling());
    assert!(!client.is_ready());
}

#[test]
fn client_view_classifies_failed_and_suspended_states() {
    let failed: ClientView = serde_json::from_str(
            r#"{"account_id":"account:3","tenant_id":"tenant:3","display_name":"Gamma","account_status":"active","tenant_status":"failed","plan_version":1,"schema_version":0,"version":9,"provisioning_reason":"migration failed: step 4\nretry exhausted"}"#,
        )
        .expect("client view");
    assert!(failed.is_failed());
    assert!(!failed.is_provisioning());
    assert_eq!(
        failed.safe_provisioning_reason().as_deref(),
        Some("migration failed: step 4 retry exhausted")
    );

    let suspended: ClientView = serde_json::from_str(
            r#"{"account_id":"account:4","tenant_id":"tenant:4","display_name":"Delta","account_status":"suspended","tenant_status":"suspended","plan_version":1,"schema_version":2,"version":10,"provisioning_reason":null}"#,
        )
        .expect("client view");
    assert!(suspended.is_suspended());
    assert!(suspended.can_resume());
    assert!(!suspended.can_suspend());
}

#[test]
fn create_client_response_is_the_client_view() {
    // `POST /api/v1/admin/clients` answers 202 with the same body shape.
    let created: CreateClientResponse = serde_json::from_str(
            r#"{"account_id":"account:5","tenant_id":"tenant:5","display_name":"Epsilon","account_status":"active","tenant_status":"reserved","plan_version":1,"schema_version":0,"version":0,"provisioning_reason":null}"#,
        )
        .expect("created client");
    assert_eq!(created.display_name, "Epsilon");
    assert!(created.is_provisioning());
}

#[test]
fn page_deserializes_with_and_without_cursor() {
    let page: Page<ClientView> = serde_json::from_str(
            r#"{"items":[{"account_id":"account:1","tenant_id":"tenant:1","display_name":"Acme","account_status":"active","tenant_status":"ready","plan_version":1,"schema_version":1,"version":1,"provisioning_reason":null}],"next_cursor":"account:1"}"#,
        )
        .expect("page");
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.next_cursor.as_deref(), Some("account:1"));

    let last: Page<ApiKeyMeta> =
        serde_json::from_str(r#"{"items":[],"next_cursor":null}"#).expect("page");
    assert!(last.items.is_empty());
    assert_eq!(last.next_cursor, None);

    let absent: Page<ApiKeyMeta> = serde_json::from_str(r#"{"items":[]}"#).expect("page");
    assert_eq!(absent.next_cursor, None);
}

#[test]
fn api_key_meta_deserializes() {
    let key: ApiKeyMeta = serde_json::from_str(
            r#"{"id":"key:1","name":"ci","status":"active","created_at":"2026-09-19T09:00:00+00:00","expires_at":"2026-10-19T09:00:00+00:00","last_used_at":null}"#,
        )
        .expect("key meta");
    assert_eq!(key.id, "key:1");
    assert_eq!(key.name, "ci");
    assert_eq!(key.status, "active");
    assert_eq!(key.created_at, "2026-09-19T09:00:00+00:00");
    assert_eq!(key.expires_at.as_deref(), Some("2026-10-19T09:00:00+00:00"));
    assert_eq!(key.last_used_at, None);
}

#[test]
fn key_display_status_derives_expiry() {
    let never: ApiKeyMeta = serde_json::from_str(
            r#"{"id":"key:1","name":"ci","status":"active","created_at":"2026-09-19T09:00:00+00:00","expires_at":null,"last_used_at":null}"#,
        )
        .expect("key");
    assert_eq!(
        never.display_status(Some(i64::MAX)),
        KeyDisplayStatus::Active
    );
    assert_eq!(never.display_status(None), KeyDisplayStatus::Active);

    let expiring: ApiKeyMeta = serde_json::from_str(
            r#"{"id":"key:2","name":"ci","status":"active","created_at":"2026-09-19T09:00:00+00:00","expires_at":"2026-09-19T10:00:00+00:00","last_used_at":null}"#,
        )
        .expect("key");
    let expiry = parse_rfc3339_millis("2026-09-19T10:00:00+00:00").expect("expiry");
    // One millisecond before expiry the key is still active; at the exact
    // instant it is already invalid.
    assert_eq!(
        expiring.display_status(Some(expiry - 1)),
        KeyDisplayStatus::Active
    );
    assert_eq!(
        expiring.display_status(Some(expiry)),
        KeyDisplayStatus::Expired
    );
    assert_eq!(
        expiring.display_status(Some(expiry + 1)),
        KeyDisplayStatus::Expired
    );
}

#[test]
fn revoked_wins_over_expired() {
    let revoked: ApiKeyMeta = serde_json::from_str(
            r#"{"id":"key:3","name":"ci","status":"revoked","created_at":"2026-01-01T00:00:00+00:00","expires_at":"2026-01-02T00:00:00+00:00","last_used_at":null}"#,
        )
        .expect("key");
    assert_eq!(
        revoked.display_status(Some(i64::MAX)),
        KeyDisplayStatus::Revoked
    );
}

#[test]
fn created_key_deserializes_and_redacts_the_secret() {
    let created: CreatedKey = serde_json::from_str(
            r#"{"id":"key:9","name":"ci","secret":"mem_sk_abcdef","expires_at":"2026-10-19T09:00:00+00:00"}"#,
        )
        .expect("created key");
    assert_eq!(created.id, "key:9");
    assert_eq!(created.name, "ci");
    assert_eq!(created.secret, "mem_sk_abcdef");
    assert_eq!(
        created.expires_at.as_deref(),
        Some("2026-10-19T09:00:00+00:00")
    );
    assert!(!format!("{created:?}").contains("mem_sk_abcdef"));
}

#[test]
fn key_expiry_deserializes() {
    let never: KeyExpiry = serde_json::from_str(r#"{"kind":"never"}"#).expect("never");
    assert_eq!(never, KeyExpiry::Never);
    let days: KeyExpiry = serde_json::from_str(r#"{"kind":"days","days":30}"#).expect("days");
    assert_eq!(days, KeyExpiry::Days { days: 30 });
}

#[test]
fn key_expiry_serializes_exactly_as_the_backend_expects() {
    assert_eq!(
        serde_json::to_string(&KeyExpiry::Never).expect("serialize"),
        r#"{"kind":"never"}"#
    );
    assert_eq!(
        serde_json::to_string(&KeyExpiry::Days { days: 30 }).expect("serialize"),
        r#"{"kind":"days","days":30}"#
    );
}

// ── Error envelope ────────────────────────────────────

#[test]
fn error_envelope_without_key_id_deserializes() {
    let envelope =
        r#"{"error":{"code":"conflict","message":"version conflict"},"correlation_id":"8a1b"}"#;
    let error = AdminApiError::from_response(409, envelope);
    assert_eq!(error.status, 409);
    assert_eq!(error.code, "conflict");
    assert_eq!(error.message, "version conflict");
    assert_eq!(error.key_id, None);
    assert!(!error.is_reauth_required());
    assert!(!error.is_unauthenticated());
}

#[test]
fn error_envelope_with_key_id_deserializes() {
    let envelope = r#"{"error":{"code":"secret_already_issued","message":"secret already issued for key key:7","key_id":"key:7"},"correlation_id":"8a1b"}"#;
    let error = AdminApiError::from_response(409, envelope);
    assert_eq!(error.status, 409);
    assert_eq!(error.code, "secret_already_issued");
    assert_eq!(error.key_id.as_deref(), Some("key:7"));
}

#[test]
fn error_body_that_is_not_the_envelope_degrades_safely() {
    for body in ["", "<html>502 Bad Gateway</html>", "{\"error\":"] {
        let error = AdminApiError::from_response(502, body);
        assert_eq!(error.status, 502);
        assert_eq!(error.code, "unknown_error");
        assert_eq!(error.key_id, None);
        assert!(!error.user_message().contains("html"));
    }
}

#[test]
fn admin_api_error_flat_shape_round_trips() {
    let error = AdminApiError {
        status: 403,
        code: "reauth_required".to_owned(),
        message: "recent authentication required".to_owned(),
        key_id: None,
        correlation_id: Some("8a1b".to_owned()),
    };
    let encoded = serde_json::to_string(&error).expect("serialize");
    let decoded: AdminApiError = serde_json::from_str(&encoded).expect("deserialize");
    assert_eq!(decoded, error);
}

#[test]
fn backend_correlation_id_is_retained_but_never_displayed() {
    let envelope =
        r#"{"error":{"code":"conflict","message":"version conflict"},"correlation_id":"8a1b"}"#;
    let error = AdminApiError::from_response(409, envelope);
    assert_eq!(error.correlation_id.as_deref(), Some("8a1b"));
    assert!(!error.user_message().contains("8a1b"));

    let without =
        AdminApiError::from_response(409, r#"{"error":{"code":"conflict","message":"x"}}"#);
    assert_eq!(without.correlation_id, None);
}

#[test]
fn reauth_and_session_classification() {
    let reauth = AdminApiError::from_response(
        403,
        r#"{"error":{"code":"reauth_required","message":"recent authentication required"}}"#,
    );
    assert!(reauth.is_reauth_required());
    assert!(reauth.ends_session() || !reauth.is_unauthenticated());
    assert_eq!(reauth.user_message(), "Confirm your password to continue.");

    let expired = AdminApiError::from_response(
        401,
        r#"{"error":{"code":"unauthenticated","message":"unauthenticated"}}"#,
    );
    assert!(expired.is_unauthenticated());
    assert!(expired.ends_session());
    assert_eq!(
        expired.user_message(),
        "You are signed out. Sign in again to continue."
    );

    let missing = AdminApiError::missing_session_csrf();
    assert!(missing.ends_session());
    assert_eq!(missing.user_message(), "Your session ended. Sign in again.");
}

#[test]
fn form_messages_never_interpolate_backend_text() {
    let secretish = AdminApiError::from_response(
        400,
        r#"{"error":{"code":"bad_request","message":"kdf: argon2 cannot hash 1234"}}"#,
    );
    for message in [
        secretish.user_message(),
        secretish.login_message(),
        secretish.challenge_message(),
    ] {
        assert!(!message.contains("argon2"));
        assert!(!message.contains("1234"));
    }
    assert!(secretish.challenge_message().contains("CLI"));
}

// ── Validation ────────────────────────────────────────

#[test]
fn expiry_rejects_blank() {
    assert_eq!(parse_expiry(false, ""), Err(ExpiryError::Blank));
    assert_eq!(parse_expiry(false, "   "), Err(ExpiryError::Blank));
}

#[test]
fn expiry_rejects_both_supplied() {
    assert_eq!(parse_expiry(true, "30"), Err(ExpiryError::BothSupplied));
    assert_eq!(parse_expiry(true, " 30 "), Err(ExpiryError::BothSupplied));
}

#[test]
fn expiry_accepts_never_and_the_documented_bounds() {
    assert_eq!(parse_expiry(true, ""), Ok(KeyExpiry::Never));
    assert_eq!(parse_expiry(true, "  "), Ok(KeyExpiry::Never));
    assert_eq!(parse_expiry(false, "1"), Ok(KeyExpiry::Days { days: 1 }));
    assert_eq!(
        parse_expiry(false, "3650"),
        Ok(KeyExpiry::Days { days: 3650 })
    );
    assert_eq!(
        parse_expiry(false, " 3650 "),
        Ok(KeyExpiry::Days { days: 3650 })
    );
}

#[test]
fn expiry_rejects_out_of_range() {
    assert_eq!(parse_expiry(false, "0"), Err(ExpiryError::OutOfRange));
    assert_eq!(parse_expiry(false, "3651"), Err(ExpiryError::OutOfRange));
    assert_eq!(parse_expiry(false, "-1"), Err(ExpiryError::NotADayCount));
    assert_eq!(
        parse_expiry(false, "99999999999"),
        Err(ExpiryError::NotADayCount)
    );
}

#[test]
fn expiry_rejects_non_day_counts() {
    assert_eq!(
        parse_expiry(false, "thirty"),
        Err(ExpiryError::NotADayCount)
    );
    assert_eq!(parse_expiry(false, "3.5"), Err(ExpiryError::NotADayCount));
    assert_eq!(parse_expiry(false, "1e2"), Err(ExpiryError::NotADayCount));
    assert_eq!(parse_expiry(false, "+30"), Err(ExpiryError::NotADayCount));
}

#[test]
fn name_trims_outer_whitespace() {
    assert_eq!(validate_name("  Acme  "), Ok("Acme".to_owned()));
    assert_eq!(validate_name("\tAcme\n"), Ok("Acme".to_owned()));
    // The limit applies to the trimmed value.
    let padded = format!("  {}  ", "a".repeat(MAX_NAME_SCALARS));
    assert_eq!(validate_name(&padded), Ok("a".repeat(MAX_NAME_SCALARS)));
}

#[test]
fn name_rejects_empty() {
    assert_eq!(validate_name(""), Err(NameError::Empty));
    assert_eq!(validate_name("    "), Err(NameError::Empty));
    assert_eq!(validate_name("\u{200b}"), Ok("\u{200b}".to_owned()));
}

#[test]
fn name_rejects_control_characters() {
    assert_eq!(
        validate_name("Acme\u{7}"),
        Err(NameError::ControlCharacters)
    );
    assert_eq!(
        validate_name("Ac\u{0}me"),
        Err(NameError::ControlCharacters)
    );
    assert_eq!(
        validate_name("Acme\u{9}Inc"),
        Err(NameError::ControlCharacters)
    );
}

#[test]
fn name_rejects_over_100_scalars() {
    assert_eq!(
        validate_name(&"a".repeat(101)),
        Err(NameError::TooManyScalars)
    );
    assert!(validate_name(&"a".repeat(100)).is_ok());
}

#[test]
fn name_rejects_over_400_bytes() {
    // Every scalar an operator types is at most four bytes, so breaching the
    // byte budget means the name is far past 100 characters too; the byte
    // limit is reported first because that is the backend's own message.
    let wide = "🦀".repeat(101);
    assert_eq!(wide.len(), 404);
    assert_eq!(validate_name(&wide), Err(NameError::TooManyBytes));
    // 100 three-byte scalars stay inside both budgets.
    assert!(validate_name(&"€".repeat(100)).is_ok());
    assert_eq!(
        validate_name(&"€".repeat(101)),
        Err(NameError::TooManyScalars)
    );
    assert_eq!(
        validate_name(&"€".repeat(134)),
        Err(NameError::TooManyBytes)
    );
}

// ── Response handling ─────────────────────────────────

#[test]
fn no_content_is_accepted_without_json_decoding() {
    // A 204 has no body at all, so a JSON decoder cannot succeed on it...
    assert!(parse_json_body::<SessionResponse>(204, "").is_err());
    assert_eq!(
        parse_json_body::<SessionResponse>(204, ""),
        Err(AdminApiError::empty_body(204))
    );
    // ...which is why bodyless endpoints accept the status instead.
    assert_eq!(accept_no_content(204), Ok(()));
    assert_eq!(accept_no_content(200), Ok(()));
    assert_eq!(accept_no_content(201), Ok(()));
    assert!(accept_no_content(400).is_err());
    assert_eq!(accept_no_content(404).unwrap_err().status, 404);
}

#[test]
fn the_key_secret_requires_an_exact_created_status() {
    assert_eq!(accept_status(201, 201), Ok(()));
    assert!(accept_status(200, 201).is_err());
    assert!(accept_status(204, 201).is_err());
    assert!(accept_status(202, 201).is_err());
    assert_eq!(
        accept_status(200, 201).unwrap_err().code,
        "unexpected_status"
    );
    assert_eq!(
        accept_status(200, 201).unwrap_err().user_message(),
        "The service answered in a way this page did not expect. Try again."
    );
}

#[test]
fn json_bodies_are_decoded_from_the_status_and_text() {
    let page: Page<ApiKeyMeta> =
        parse_json_body(200, r#"{"items":[],"next_cursor":null}"#).expect("page");
    assert!(page.items.is_empty());
    assert_eq!(
        parse_json_body::<Page<ApiKeyMeta>>(200, "<html/>"),
        Err(AdminApiError::malformed_body(200))
    );
}

#[test]
fn page_limit_is_clamped() {
    assert_eq!(page_limit(0), MIN_PAGE_LIMIT);
    assert_eq!(page_limit(1), 1);
    assert_eq!(page_limit(50), 50);
    assert_eq!(page_limit(100), MAX_PAGE_LIMIT);
    assert_eq!(page_limit(1000), MAX_PAGE_LIMIT);
}

#[test]
fn path_segments_are_encoded() {
    assert_eq!(encode_path_segment("account:1"), "account%3a1");
    assert_eq!(encode_path_segment("a-b_c.d~e"), "a-b_c.d~e");
    assert_eq!(encode_path_segment("../../x"), "..%2f..%2fx");
    assert_eq!(
        client_path("account:1"),
        "/api/v1/admin/clients/account%3a1"
    );
    assert_eq!(
        keys_path("account:1"),
        "/api/v1/admin/clients/account%3a1/keys"
    );
    assert_eq!(
        key_path("account:1", "key/2"),
        "/api/v1/admin/clients/account%3a1/keys/key%2f2"
    );
    assert_eq!(
        state_path("account:1", ClientStateAction::Suspend),
        "/api/v1/admin/clients/account%3a1/suspend"
    );
    assert_eq!(
        state_path("account:1", ClientStateAction::Resume),
        "/api/v1/admin/clients/account%3a1/resume"
    );
}

#[test]
fn sanitize_note_strips_control_characters_and_bounds_length() {
    assert_eq!(sanitize_note("failed\nstep 4"), "failed step 4");
    assert_eq!(sanitize_note("  spaced  "), "spaced");
    assert_eq!(sanitize_note("a\u{7}b"), "a b");
    assert_eq!(sanitize_note("a\u{0}b"), "a b");
    assert_eq!(
        sanitize_note(&"x".repeat(500)).chars().count(),
        MAX_NOTE_SCALARS
    );
}

#[test]
fn idempotency_ids_survive_only_unknown_outcomes() {
    // Unknown outcome: the retry must reuse the operation id.
    assert!(keeps_operation_id(
        &AdminApiError::transport_error_for_test()
    ));
    assert!(keeps_operation_id(&AdminApiError::from_response(
        503,
        r#"{"error":{"code":"temporarily_unavailable","message":"temporarily unavailable"}}"#
    )));
    assert!(keeps_operation_id(&AdminApiError::from_response(
        500,
        r#"{"error":{"code":"internal_error","message":"internal error"}}"#
    )));

    // Definite refusals: the next attempt is a fresh action.
    assert!(!keeps_operation_id(&AdminApiError::from_response(
        400,
        r#"{"error":{"code":"bad_request","message":"malformed JSON"}}"#
    )));
    assert!(!keeps_operation_id(&AdminApiError::from_response(
        409,
        r#"{"error":{"code":"conflict","message":"idempotency conflict"}}"#
    )));
    assert!(!keeps_operation_id(&AdminApiError::from_response(
        403,
        r#"{"error":{"code":"reauth_required","message":"recent authentication required"}}"#
    )));
    assert!(!keeps_operation_id(&AdminApiError::missing_session_csrf()));
}

// ── Operation ids ─────────────────────────────────────

#[test]
fn operation_id_accepts_v4_and_rejects_other_shapes() {
    let valid = "9f1b7c2e-4d3a-4b6f-9a1c-8e2d5f7a0b3c";
    assert_eq!(
        OperationId::parse(valid).map(|id| id.as_str().to_owned()),
        Some(valid.to_owned())
    );
    // Wrong version, wrong variant, uppercase, wrong length, non-hex.
    assert!(OperationId::parse("9f1b7c2e-4d3a-3b6f-9a1c-8e2d5f7a0b3c").is_none());
    assert!(OperationId::parse("9f1b7c2e-4d3a-4b6f-1a1c-8e2d5f7a0b3c").is_none());
    assert!(OperationId::parse("9F1B7C2E-4D3A-4B6F-9A1C-8E2D5F7A0B3C").is_none());
    assert!(OperationId::parse("9f1b7c2e4d3a4b6f9a1c8e2d5f7a0b3c").is_none());
    assert!(OperationId::parse("zf1b7c2e-4d3a-4b6f-9a1c-8e2d5f7a0b3c").is_none());
    assert!(OperationId::parse("").is_none());
}

// ── Client surface ────────────────────────────────────────

#[test]
fn client_without_a_session_refuses_session_mutations() {
    let api = AdminApi::new();
    assert_eq!(
        api.session_csrf().unwrap_err(),
        AdminApiError::missing_session_csrf()
    );

    let api = AdminApi::new().with_session_csrf(SessionCsrf::new("session.token"));
    assert_eq!(api.session_csrf().expect("token"), "session.token");
    assert!(!format!("{api:?}").contains("session.token"));
}

#[test]
fn session_csrf_is_redacted_and_forgettable() {
    let csrf = SessionCsrf::new("session.token");
    assert_eq!(format!("{csrf:?}"), "SessionCsrf(<redacted>)");
    let mut api = AdminApi::new().with_session_csrf(csrf);
    assert_eq!(api.session_csrf().expect("token"), "session.token");
    api.forget_session();
    assert_eq!(
        api.session_csrf().unwrap_err(),
        AdminApiError::missing_session_csrf()
    );
}
