//! Top-level axum router builder.

use std::sync::Arc;

use axum::Router;
use axum::routing::{get, post};
// `delete` is only used by the control-plane routes below.
#[cfg(feature = "control-plane")]
use axum::routing::delete;

use super::HttpState;
#[cfg(feature = "control-plane")]
use crate::http::config::BrowserAuthMethod;
use crate::platform::fault_injection::FaultInjector;

pub fn build_router(
    state: Arc<HttpState>,
    #[allow(unused_variables)] control_plane_injector: Option<Arc<dyn FaultInjector>>,
) -> Result<Router, crate::error::MemoryError> {
    // Route-scoped layers added EARLIER are INNER (run
    // later). `acquire_runtime` runs after `authenticate`
    // because the principal must be in the request
    // extensions before the resolver runs.
    let mcp_route = post(super::transport::mcp_handler)
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            super::middleware::acquire_runtime,
        ))
        .layer(axum::middleware::from_fn(
            super::middleware::validate_task_subscription,
        ))
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            super::middleware::authorize_scope,
        ))
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            super::middleware::authenticate,
        ))
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            super::middleware::prevalidate_mcp,
        ));
    // These two are scoped to the routes mounted right here: the deadline is
    // the MCP/health one (the local surface carries its own, which has to keep
    // returning its documented `Retry-After` body), and the method check is
    // guarded on `/mcp` by path. The deployment-boundary layers are NOT here:
    // `Router::layer` only wraps what exists at the moment it is called, so
    // they are applied at the end of this function, after the mode-specific
    // routes and the fallback exist.
    let router = Router::new()
        .route("/health/live", get(super::health::live))
        .route("/health/ready", get(super::health::ready))
        .route("/mcp", mcp_route)
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            super::middleware::request_deadline,
        ))
        .layer(axum::middleware::from_fn(
            super::middleware::reject_non_post_mcp,
        ));
    #[cfg(feature = "prometheus")]
    let router = router.route("/metrics", get(super::metrics::prometheus));

    // Mode disclosure is mounted in *both* browser-auth modes (spec §8:
    // public `{mode:"local"|"oidc"}` **while the control plane is enabled**), so
    // an OIDC deployment can tell the UI which flow to run. It is mounted on the
    // base router here, so only the boundary layers applied at the end of this
    // function cover it, not the route-scoped ones above.
    //
    // An off deployment mounts no browser-auth route at all (plan §6 feature
    // matrix: "control off | ... no browser keys/plan/discovery/routes"), so
    // this is a runtime condition and not merely the `control-plane` feature:
    // otherwise off mode would both expose a browser-auth route and answer
    // `{"mode":"oidc"}` for a surface it does not serve.
    #[cfg(feature = "control-plane")]
    let router = router.route(
        "/api/v1/auth/config",
        get(crate::control::local_admin::handlers::auth_config),
    );

    // RFC 9728 Protected Resource Metadata. Public (mounted on the base
    // router, so only the boundary layers cover it) and present only when an
    // OIDC authorization server is configured — its whole content is that
    // server plus the resource it authorizes. MCP clients read it to discover
    // how to obtain the access token `authenticate` accepts.
    #[cfg(feature = "control-plane")]
    let router = if state.config.has_method(BrowserAuthMethod::Oidc) {
        router.route(
            "/.well-known/oauth-protected-resource",
            get(crate::http::oauth::protected_resource_metadata),
        )
    } else {
        router
    };

    // The fault injector is installed unconditionally, never conditionally.
    //
    // `confirm_account_deletion` takes it as an `Extension`, and axum rejects
    // an extension nothing inserted *before the handler body runs* — so making
    // this layer conditional silently turned the deletion route into a 500 for
    // every caller the moment a caller passed `None`. The route and the wiring
    // that satisfies it are one thing; they are not allowed to disagree.
    //
    // `None` is not an error state to represent but the absence of a
    // substitution, and the documented behaviour without one is that every
    // fault point passes through. So `None` installs exactly that, and no
    // handler can observe whether a test substituted an injector.
    #[cfg(feature = "control-plane")]
    let control_extension: axum::Extension<Arc<dyn FaultInjector>> = control_plane_injector
        .map(axum::Extension)
        .unwrap_or_else(|| axum::Extension(Arc::new(crate::platform::fault_injection::NoFaults)));
    // Each enabled browser authentication method mounts its own surface, and a
    // method that is not enabled mounts nothing at all — not even an
    // unauthenticated route (ADR-0057). A deployment with no identity provider
    // must not answer `/auth/oidc/*`, `/api/v1/account/*` or
    // `/api/v1/operator/*`; one with no local administrator must not answer
    // `/api/v1/auth/local/*` or `/api/v1/admin/*`. Both are mounted only by
    // explicit configuration, and a disabled control plane mounts neither.
    #[cfg(feature = "control-plane")]
    let router = if state.config.has_method(BrowserAuthMethod::Oidc) {
        let account = Router::new()
            .route(
                "/api/v1/account",
                get(crate::control::account_api::get_account),
            )
            .route(
                "/api/v1/account/csrf",
                get(crate::control::account_api::csrf_token),
            )
            .route(
                "/api/v1/account/api_keys",
                get(crate::control::account_api::list_api_keys)
                    .post(crate::control::account_api::create_api_key),
            )
            .route(
                "/api/v1/account/api_keys/{id}",
                delete(crate::control::account_api::revoke_api_key)
                    .patch(crate::control::account_api::update_grants),
            )
            .route(
                "/api/v1/account/identity_links",
                get(crate::control::account_api::list_identity_links)
                    .post(crate::control::account_api::start_identity_link),
            )
            .route(
                "/api/v1/account/identity_links/{id}",
                delete(crate::control::account_api::unlink_identity),
            )
            .route(
                "/api/v1/account/delete",
                post(crate::control::account_api::start_account_deletion),
            )
            .route(
                "/api/v1/account/delete/confirm",
                post(crate::control::account_api::confirm_account_deletion),
            )
            .layer(axum::middleware::from_fn_with_state(
                state.clone(),
                super::middleware::require_control_plane_csrf,
            ))
            .layer(axum::middleware::from_fn_with_state(
                state.clone(),
                super::middleware::authenticate_control_plane_session,
            ));
        let account = account.layer(control_extension);
        let operator = Router::new()
            .route(
                "/api/v1/operator/tenants/{id}",
                get(crate::control::operator::get_tenant),
            )
            .route(
                "/api/v1/operator/tenants/{id}/retry",
                post(crate::control::operator::retry_tenant),
            )
            .route(
                "/api/v1/operator/tenants/{id}/suspend",
                post(crate::control::operator::suspend_tenant),
            )
            .route(
                "/api/v1/operator/tenants/{id}/resume",
                post(crate::control::operator::resume_tenant),
            )
            .route(
                "/api/v1/operator/tenants/{id}/purge",
                post(crate::control::operator::purge_tenant),
            )
            // Reembed is a Class B maintenance operation and is registered
            // inside this block rather than at the top level so it inherits the
            // stack verbatim: session → operator allowlist → CSRF. Hoisting it
            // would drop the allowlist check and expose an irreversible
            // whole-namespace rewrite to any authenticated account.
            .route(
                "/api/v1/operator/tenants/{id}/reembed",
                post(crate::control::operator::reembed_tenant),
            )
            .route(
                "/api/v1/operator/recovery/status",
                get(crate::control::operator::recovery_status),
            )
            .layer(axum::middleware::from_fn_with_state(
                state.clone(),
                super::middleware::require_control_plane_csrf,
            ))
            .layer(axum::middleware::from_fn_with_state(
                state.clone(),
                super::middleware::authenticate_control_plane_operator,
            ))
            .layer(axum::middleware::from_fn_with_state(
                state.clone(),
                super::middleware::authenticate_control_plane_session,
            ));
        let oidc = Router::new()
            .route("/auth/oidc/authorize", get(crate::control::oidc::authorize))
            .route("/auth/oidc/callback", get(crate::control::oidc::callback));
        let logout = Router::new()
            .route("/auth/oidc/logout", post(crate::control::oidc::logout))
            .layer(axum::middleware::from_fn_with_state(
                state.clone(),
                super::middleware::require_control_plane_csrf,
            ))
            .layer(axum::middleware::from_fn_with_state(
                state.clone(),
                super::middleware::authenticate_control_plane_session,
            ));
        router
            .merge(account)
            .merge(operator)
            .merge(oidc)
            .merge(logout)
    } else {
        router
    };

    #[cfg(feature = "control-plane")]
    let router = if state.config.has_method(BrowserAuthMethod::Local) {
        use crate::control::local_admin::handlers;
        use axum::routing::{delete, get, post};
        // The local surface mounts none of the OIDC control-plane routes: the
        // OIDC branch above is skipped when that method is disabled, so
        // `/auth/oidc/*`, `/api/v1/account/*` and `/api/v1/operator/*` are
        // absent rather than merely unauthenticated.
        let local_admin = Router::new()
            .route("/api/v1/auth/local/csrf", get(handlers::preauth_csrf))
            .route(
                "/api/v1/auth/local/challenge",
                post(handlers::inspect_challenge),
            )
            .route("/api/v1/auth/local/activate", post(handlers::activate))
            .route("/api/v1/auth/local/reset", post(handlers::reset))
            .route("/api/v1/auth/local/login", post(handlers::login))
            .route("/api/v1/admin/session", get(handlers::session))
            .route("/api/v1/admin/reauth", post(handlers::reauth))
            .route("/api/v1/admin/logout", post(handlers::logout))
            .route(
                "/api/v1/admin/clients",
                get(handlers::list_clients).post(handlers::create_client),
            )
            .route(
                "/api/v1/admin/clients/{account_id}",
                get(handlers::get_client),
            )
            .route(
                "/api/v1/admin/clients/{account_id}/keys",
                get(handlers::list_keys).post(handlers::issue_key),
            )
            .route(
                "/api/v1/admin/clients/{account_id}/keys/{key_id}",
                delete(handlers::revoke_key),
            )
            .route(
                "/api/v1/admin/clients/{account_id}/suspend",
                post(handlers::suspend_client),
            )
            .route(
                "/api/v1/admin/clients/{account_id}/resume",
                post(handlers::resume_client),
            )
            .route(
                "/api/v1/admin/clients/{account_id}/identity_invitation",
                post(handlers::invite_client_identity),
            );
        // The heap dump is operator-gated at runtime, not by the profile: a
        // deployment that sets `MEMORY_MCP_HTTP_HEAP_DUMP_ENABLED` gets it, and
        // one that does not serves a 404 from the reserved-surface fallback. It
        // is a route, not a flag inside a handler, so an unenabled deployment
        // has nothing to reach and nothing to authenticate against.
        let local_admin = if state.config.heap_dump_enabled {
            local_admin.route(
                "/api/v1/admin/heap",
                get(crate::control::local_admin::heap::heap_dump),
            )
        } else {
            local_admin
        };
        let local_admin = local_admin
            // Local routes are merged after the base router's route-scoped
            // layers were applied, so they carry their own copy of the local
            // deadline. Host/Origin is not repeated here: it is a property of
            // the deployment boundary, applied once at the end of this
            // function, and that single copy wraps merged routes too. Origin
            // is enforced per-handler because only local routes require its
            // *presence*.
            .layer(axum::middleware::from_fn_with_state(
                state.clone(),
                super::middleware::local_admin_deadline,
            ))
            // Outermost: mint the one request id before any rejection can be
            // rendered, so the error envelope, the response header and the
            // audit trail share it.
            .layer(axum::middleware::from_fn(
                crate::control::local_admin::attach_request_id,
            ));
        // The reserved-surface 404 is installed as the single outer
        // fallback below so the static-asset router cannot shadow it.
        router.merge(local_admin)
    } else {
        router
    };

    // ─── Reserved-surface 404 and the SPA fallback ────────
    //
    // `/api/` and `/auth/` are reserved for the API and the
    // authentication surface. An unmatched path under either prefix must
    // answer `404`, never the SPA shell: serving HTML with `200` for a
    // route the deployment deliberately does not mount is exactly the
    // mode-bypass failure spec §8 rules out, and it also disguises a
    // typo'd API call as success.
    //
    // This is installed as the single outer fallback, after any mode
    // specific fallback, so it cannot be shadowed by the static-asset
    // router.
    // The SPA shell is stamped with the mount base once, here: the fallback
    // below serves these bytes for every SPA route so a prefixed deployment
    // never ships the build-time sentinel to a client. The compiled UI
    // feature determines whether an embedded catalog exists; an empty catalog
    // still deliberately serves the no-UI fallback.
    let stamped_assets = crate::ui::assets::build_stamped_assets(&state.config.base_path)?;

    let router = router.fallback(
        move |uri: axum::http::Uri, headers: axum::http::HeaderMap| {
            let stamped_assets = stamped_assets.clone();
            async move {
                let path = uri.path();
                if path.starts_with("/api/") || path == "/api" {
                    return axum::response::IntoResponse::into_response((
                        axum::http::StatusCode::NOT_FOUND,
                        [(axum::http::header::CONTENT_TYPE, "application/json")],
                        "{\"error\":{\"code\":\"not_found\",\"message\":\"not found\"}}",
                    ));
                }
                if path.starts_with("/auth/") || path == "/auth" {
                    return axum::response::IntoResponse::into_response((
                        axum::http::StatusCode::NOT_FOUND,
                        [(axum::http::header::CONTENT_TYPE, "application/json")],
                        "{\"error\":{\"code\":\"not_found\",\"message\":\"not found\"}}",
                    ));
                }
                // The console's WebAssembly module is ~1 MB of compressible bytes,
                // so the request's own `Accept-Encoding` decides which
                // representation it gets. Read from the real request rather than
                // assumed, or every client would be served the identity body.
                //
                // Every instance is joined: a request may legally carry several
                // `Accept-Encoding` lines, and taking only the first would read a
                // client's consent while ignoring a refusal in the next line.
                let accepted = headers
                    .get_all(axum::http::header::ACCEPT_ENCODING)
                    .iter()
                    .filter_map(|value| value.to_str().ok())
                    .collect::<Vec<_>>()
                    .join(", ");
                let accepted_encoding = (!accepted.is_empty()).then_some(accepted.as_str());
                crate::ui::assets::serve_asset(path, stamped_assets.as_deref(), accepted_encoding)
            }
        },
    );

    // The deployment boundary goes on last, and last is what makes it a
    // boundary: `Router::layer` wraps only the routes *and the fallback* that
    // exist at the moment it is called, so a check installed before this point
    // is silently escaped by everything mounted after it. The relative order of
    // these three is unchanged from the block that used to sit at the top of
    // this function, so no route that was already covered changes behaviour:
    // `request_log` stays outermost, which is why a request the allowlist refuses
    // is still logged.
    let base_path = state.config.base_path.clone();
    #[cfg(feature = "prometheus")]
    super::metrics::register_counters(&base_path);
    let app = router.with_state(state.clone());
    // Under a mount base the whole router is nested: axum registers every
    // route *and the fallback* under the prefix and strips it from the
    // request URI (`StripPrefix`) before anything below inspects
    // `uri().path()`, so `reject_non_post_mcp`, the reserved-surface
    // checks and `serve_asset` keep seeing canonical paths. Requests
    // outside the prefix match nothing. The boundary layers below wrap
    // this whole shape, gap fallback included.
    let app = if base_path.is_empty() {
        app
    } else {
        let base_for_fallback = base_path.clone();
        axum::Router::new()
            .nest(&base_path, app)
            .fallback(move |uri: axum::http::Uri| {
                let base = base_for_fallback.clone();
                async move {
                    // matchit does not match an empty catch-all tail, so
                    // `{base}/` lands here while `{base}` is the nested SPA
                    // root. Canonicalize the one URL humans and proxies
                    // produce routinely instead of 404-ing it; everything
                    // else outside the nested surface is a plain 404.
                    if uri.path() == format!("{base}/") {
                        return axum::response::IntoResponse::into_response(
                            axum::response::Redirect::permanent(&base),
                        );
                    }
                    axum::response::IntoResponse::into_response((
                        axum::http::StatusCode::NOT_FOUND,
                        [(axum::http::header::CONTENT_TYPE, "application/json")],
                        "{\"error\":{\"code\":\"not_found\",\"message\":\"not found\"}}",
                    ))
                }
            })
    };
    // RFC 9728 inserts the well-known component before the resource path,
    // so a prefixed deployment must also serve metadata outside its mount.
    #[cfg(feature = "control-plane")]
    let app = if !base_path.is_empty() && state.config.has_method(BrowserAuthMethod::Oidc) {
        let trailing_slash = if state.config.public_base_url.ends_with('/') {
            "/"
        } else {
            ""
        };
        let path = format!("/.well-known/oauth-protected-resource{base_path}{trailing_slash}");
        app.route(
            &path,
            get(crate::http::oauth::protected_resource_metadata).with_state(state.clone()),
        )
    } else {
        app
    };
    Ok(app
        // A `route_layer`, not a `layer`: only it runs after the router has
        // matched, which is the only place `MatchedPath` exists. The order
        // relative to the `layer` calls below does not matter — both orders
        // were run, and the attribution is identical — so it is written first
        // to keep it next to the comment explaining what it is for.
        .route_layer(axum::middleware::from_fn(super::logging::capture_route))
        .layer(axum::middleware::from_fn_with_state(
            state,
            super::middleware::host_origin,
        ))
        .layer(axum::middleware::from_fn(
            super::middleware::inject_sse_headers,
        ))
        .layer(axum::middleware::from_fn(super::logging::request_log)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::test_state::HttpStateTestBuilder;
    use axum::body::Body;
    use axum::http::{Method, Request, StatusCode};
    use tower_service::Service;

    fn request_with_host(method: Method, uri: &str, host: &str) -> Request<Body> {
        Request::builder()
            .method(method)
            .uri(uri)
            .header(axum::http::header::HOST, host)
            .body(Body::empty())
            .expect("request")
    }

    fn request(method: Method, uri: &str) -> Request<Body> {
        request_with_host(method, uri, "localhost")
    }

    /// The production router must attribute a request to the route that served
    /// it.
    ///
    /// The unit test in `logging` builds its own two-route router, so it can
    /// only see that the mechanism works. It cannot see whether the production
    /// wiring calls it at all: with `capture_route` removed from this function,
    /// every request would be reported as `unmatched` and that test would still
    /// pass. This one goes through `build_router`.
    #[cfg(all(feature = "prometheus", feature = "control-plane"))]
    #[tokio::test]
    async fn the_production_router_attributes_requests_to_their_route() {
        use crate::observability::tests::{exposed, render};

        let (builder, _store) = HttpStateTestBuilder::local_admin().await;
        let state = builder.build().await.expect("local admin HTTP state");

        let exposition = exposed(|| async {
            let mut router = build_router(state, None).expect("router builds in tests");
            for uri in ["/health/live", "/health/ready", "/no-such-route"] {
                let resp = router
                    .call(request(Method::GET, uri))
                    .await
                    .expect("router answers");
                assert_eq!(
                    resp.status(),
                    if uri == "/no-such-route" {
                        StatusCode::NOT_FOUND
                    } else {
                        StatusCode::OK
                    },
                    "{uri} answered as expected"
                );
            }
            render()
        })
        .await;

        assert!(
            exposition.contains(r#"route="/health/live""#),
            "the production router must attribute a request to its route, and \
             only the wiring in this function can do that: {exposition}"
        );
        assert!(
            exposition.contains(r#"route="unmatched""#),
            "and a request matching nothing is still counted, under its own \
             name: {exposition}"
        );
    }

    /// The RFC 9728 Protected Resource Metadata route is mounted exactly when
    /// an OIDC authorization server is configured: a client can only discover a
    /// resource the deployment actually serves, and the metadata's whole
    /// content is that server plus this resource.
    #[cfg(feature = "control-plane")]
    #[tokio::test]
    async fn protected_resource_metadata_is_mounted_only_with_an_oidc_method() {
        let oidc_state = HttpStateTestBuilder::new()
            .await
            .build()
            .await
            .expect("oidc-shaped state");
        let mut router = build_router(oidc_state, None).expect("router builds in tests");
        let resp = router
            .call(request(
                Method::GET,
                "/.well-known/oauth-protected-resource",
            ))
            .await
            .expect("dispatch");
        assert_eq!(
            resp.status(),
            StatusCode::OK,
            "an OIDC deployment must publish protected-resource metadata"
        );

        let (builder, _store) = HttpStateTestBuilder::local_admin().await;
        let local_state = builder.build().await.expect("local-admin state");
        let mut router = build_router(local_state, None).expect("router builds in tests");
        let resp = router
            .call(request(
                Method::GET,
                "/.well-known/oauth-protected-resource",
            ))
            .await
            .expect("dispatch");
        assert_eq!(
            resp.status(),
            StatusCode::NOT_FOUND,
            "a deployment with no OIDC authorization server publishes nothing to discover"
        );
    }

    #[cfg(feature = "control-plane")]
    #[tokio::test]
    async fn prefixed_resource_metadata_uses_the_standard_well_known_path() {
        let mut config = crate::http::config::HttpConfig::default_for_test();
        config.public_base_url = "http://localhost/memory".into();
        config.base_path = "/memory".into();
        let state = HttpStateTestBuilder::new()
            .await
            .with_config(config)
            .build()
            .await
            .unwrap();
        let mut router = build_router(state, None).unwrap();
        let response = router
            .call(request(
                Method::GET,
                "/.well-known/oauth-protected-resource/memory",
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body: serde_json::Value = serde_json::from_str(&body_text(response).await).unwrap();
        assert_eq!(body["resource"], "http://localhost/memory");
    }

    #[cfg(feature = "control-plane")]
    #[tokio::test]
    async fn prefixed_resource_metadata_preserves_a_trailing_slash() {
        let mut config = crate::http::config::HttpConfig::default_for_test();
        config.public_base_url = "http://localhost/memory/".into();
        config.base_path = "/memory".into();
        let state = HttpStateTestBuilder::new()
            .await
            .with_config(config)
            .build()
            .await
            .unwrap();
        let mut router = build_router(state, None).unwrap();
        let response = router
            .call(request(
                Method::GET,
                "/.well-known/oauth-protected-resource/memory/",
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body: serde_json::Value = serde_json::from_str(&body_text(response).await).unwrap();
        assert_eq!(body["resource"], "http://localhost/memory/");
    }

    /// The mode disclosure is mounted in the supported control-plane profile
    /// without a runtime product switch.
    #[cfg(feature = "control-plane")]
    #[tokio::test]
    async fn the_mode_disclosure_is_mounted_without_a_runtime_switch() {
        let (builder, _store) = HttpStateTestBuilder::local_admin().await;
        let state = builder.build().await.expect("local admin HTTP state");

        let mut router = build_router(state, None).expect("router builds in tests");
        let response = router
            .call(request(Method::GET, "/api/v1/auth/config"))
            .await
            .expect("dispatch");
        assert_eq!(response.status(), StatusCode::OK);
    }

    /// The identity-invitation route exists and is guarded: an unauthenticated
    /// request is refused with an auth rejection rather than a 404.
    #[cfg(feature = "control-plane")]
    #[tokio::test]
    async fn the_identity_invitation_route_is_mounted_behind_the_admin_guards() {
        let (builder, _store) = HttpStateTestBuilder::local_admin().await;
        let state = builder.build().await.expect("local admin HTTP state");

        let mut router = build_router(state, None).expect("router builds in tests");
        let response = router
            .call(request(
                Method::POST,
                "/api/v1/admin/clients/acct_x/identity_invitation",
            ))
            .await
            .expect("dispatch");
        assert_ne!(
            response.status(),
            StatusCode::NOT_FOUND,
            "the route must be mounted"
        );
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    /// `Router::layer` wraps only the routes that exist at the moment it is
    /// called, so a layer installed at the top of `build_router` is escaped by
    /// every route mounted below it. The Host allowlist is a property of the
    /// deployment boundary (spec §3.3), not of a route, so it is applied last
    /// and has to hold on all of them. The mode disclosure is the regression
    /// case: it is mounted after the route-scoped layers and answered an
    /// arbitrary `Host` before this.
    #[cfg(feature = "control-plane")]
    #[tokio::test]
    async fn the_host_allowlist_covers_routes_mounted_after_the_route_layers() {
        let (builder, _store) = HttpStateTestBuilder::local_admin().await;
        let state = builder.build().await.expect("local admin HTTP state");

        let mut refused = build_router(state.clone(), None).expect("router builds in tests");
        let response = refused
            .call(request_with_host(
                Method::GET,
                "/api/v1/auth/config",
                "evil.example",
            ))
            .await
            .expect("dispatch");
        assert_eq!(response.status(), StatusCode::FORBIDDEN);

        // The local surface used to carry its own copy of this check. It does
        // not any more, so a merged route has to be covered by the boundary
        // layer as well.
        let mut merged = build_router(state.clone(), None).expect("router builds in tests");
        let response = merged
            .call(request_with_host(
                Method::GET,
                "/api/v1/admin/session",
                "evil.example",
            ))
            .await
            .expect("dispatch");
        assert_eq!(response.status(), StatusCode::FORBIDDEN);

        // The same route under an allowlisted host, so the assertions above
        // cannot pass for an unrelated reason.
        let mut allowed = build_router(state, None).expect("router builds in tests");
        let response = allowed
            .call(request(Method::GET, "/api/v1/auth/config"))
            .await
            .expect("dispatch");
        assert_eq!(response.status(), StatusCode::OK);
    }

    /// The fallback is what an operator's browser reaches for the embedded UI
    /// shell and every asset under `/assets/`. No route is registered for those
    /// paths, so the only thing that can enforce the boundary there is a layer
    /// applied after the fallback itself exists.
    #[tokio::test]
    async fn the_host_allowlist_covers_the_fallback() {
        let state = HttpStateTestBuilder::new()
            .await
            .build()
            .await
            .expect("off-mode HTTP state");

        let mut refused = build_router(state.clone(), None).expect("router builds in tests");
        let response = refused
            .call(request_with_host(
                Method::GET,
                "/assets/no-such-file.css",
                "evil.example",
            ))
            .await
            .expect("dispatch");
        assert_eq!(response.status(), StatusCode::FORBIDDEN);

        let mut allowed = build_router(state, None).expect("router builds in tests");
        let response = allowed
            .call(request(Method::GET, "/assets/no-such-file.css"))
            .await
            .expect("dispatch");
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    async fn prefixed_state(base: &str) -> std::sync::Arc<crate::http::HttpState> {
        let mut config = crate::http::config::HttpConfig::default_for_test();
        config.base_path = base.to_owned();
        HttpStateTestBuilder::new()
            .await
            .with_config(config)
            .build()
            .await
            .expect("prefixed HTTP state")
    }

    async fn body_text(response: axum::response::Response) -> String {
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("body");
        String::from_utf8_lossy(&bytes).into_owned()
    }

    /// The point of the whole feature: `memory_mcp` must not answer at the
    /// origin root of a shared host. Without the base, `GET /mcp` is a 405
    /// and `GET /health/live` is a 200 — both must become the 404 envelope.
    #[tokio::test]
    async fn with_a_base_path_root_paths_answer_the_404_envelope() {
        let mut router =
            build_router(prefixed_state("/memory").await, None).expect("router builds in tests");
        for (method, uri) in [
            (Method::GET, "/health/live"),
            (Method::GET, "/mcp"),
            (Method::POST, "/mcp"),
        ] {
            let response = router.call(request(method, uri)).await.expect("dispatch");
            assert_eq!(response.status(), StatusCode::NOT_FOUND, "{uri}");
            assert!(body_text(response).await.contains("\"not_found\""), "{uri}");
        }
    }

    #[tokio::test]
    async fn with_a_base_path_routes_reach_their_handlers() {
        let mut router =
            build_router(prefixed_state("/memory").await, None).expect("router builds in tests");

        let response = router
            .call(request(Method::GET, "/memory/health/live"))
            .await
            .expect("dispatch");
        assert_eq!(response.status(), StatusCode::OK);

        // 405 proves `reject_non_post_mcp` saw the *stripped* path: it
        // guards on `path == "/mcp"`, and `/memory/mcp` carried in the URI
        // would fall through to the fallback instead.
        let response = router
            .call(request(Method::GET, "/memory/mcp"))
            .await
            .expect("dispatch");
        assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);

        // POST passes the method guard and dies at MCP prevalidation with
        // the 400 JSON-RPC envelope — the whole route stack ran. The
        // mirrored MCP headers must be present (content-type + accept), or
        // prevalidation rejects the media type (415/406) before parsing
        // the (absent) envelope.
        let response = Request::builder()
            .method(Method::POST)
            .uri("/memory/mcp")
            .header(axum::http::header::HOST, "localhost")
            .header(axum::http::header::CONTENT_TYPE, "application/json")
            .header(
                axum::http::header::ACCEPT,
                "application/json, text/event-stream",
            )
            .body(Body::empty())
            .expect("request");
        let response = router.call(response).await.expect("dispatch");
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn a_query_string_survives_the_mount() {
        let mut router =
            build_router(prefixed_state("/memory").await, None).expect("router builds in tests");
        let response = router
            .call(request(Method::GET, "/memory/health/live?probe=1"))
            .await
            .expect("dispatch");
        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn the_trailing_slash_form_canonicalizes_to_the_bare_prefix() {
        let mut router =
            build_router(prefixed_state("/memory").await, None).expect("router builds in tests");
        let response = router
            .call(request(Method::GET, "/memory/"))
            .await
            .expect("dispatch");
        assert_eq!(response.status(), StatusCode::PERMANENT_REDIRECT);
        assert_eq!(
            response
                .headers()
                .get("location")
                .and_then(|value| value.to_str().ok()),
            Some("/memory")
        );
    }

    /// `serve_asset`'s not-found is plain `not found` with security headers;
    /// the gap fallback's is the JSON envelope. The body proves the bare
    /// prefix routed to the *inner* SPA fallback (the bundle is absent in
    /// tests, so the SPA route itself 404s — through `serve_asset`).
    #[cfg(feature = "ui")]
    #[tokio::test]
    async fn the_bare_prefix_reaches_the_inner_spa_fallback() {
        let mut router =
            build_router(prefixed_state("/memory").await, None).expect("router builds in tests");
        let response = router
            .call(request(Method::GET, "/memory"))
            .await
            .expect("dispatch");
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        assert!(response.headers().contains_key("content-security-policy"));
        assert_eq!(body_text(response).await, "not found");
    }

    #[cfg(feature = "ui")]
    #[tokio::test]
    async fn deep_spa_paths_reach_the_inner_spa_fallback() {
        let mut router =
            build_router(prefixed_state("/memory").await, None).expect("router builds in tests");
        let response = router
            .call(request(Method::GET, "/memory/admin/login"))
            .await
            .expect("dispatch");
        assert_eq!(body_text(response).await, "not found");
    }

    /// The deployment boundary must cover the gap fallback too — it is the
    /// one surface that does not sit inside the nested router.
    #[tokio::test]
    async fn the_host_allowlist_covers_the_gap_fallback() {
        let mut router =
            build_router(prefixed_state("/memory").await, None).expect("router builds in tests");
        let response = router
            .call(request_with_host(Method::GET, "/memory/", "evil.example"))
            .await
            .expect("dispatch");
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }

    /// An empty base must keep the exact pre-feature surface.
    #[tokio::test]
    async fn an_empty_base_path_keeps_root_serving() {
        let mut router =
            build_router(prefixed_state("").await, None).expect("router builds in tests");
        let response = router
            .call(request(Method::GET, "/health/live"))
            .await
            .expect("dispatch");
        assert_eq!(response.status(), StatusCode::OK);
        let response = router
            .call(request(Method::GET, "/mcp"))
            .await
            .expect("dispatch");
        assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
    }

    /// Every route a deployment mounts must be answerable by the wiring it is
    /// mounted with. An extractor that asks for a request extension nothing
    /// inserts is rejected by axum *before the handler body runs*, so the route
    /// answers 500 whatever the request says. The OIDC callback hit exactly
    /// this: `Extension<Option<RequestId>>` instead of `Extension<RequestId>`,
    /// and sign-in was dead while every other route kept answering.
    ///
    /// The check is "no mounted route answers an internal error", not a list of
    /// statuses. An unauthenticated request is refused (401), a malformed one is
    /// rejected (400) — both are correct answers; only 5xx is this bug.
    ///
    /// This one is deliberately scoped to the routes that have no
    /// authentication in front of them. A route behind
    /// `authenticate_control_plane_session` is refused before its handler's
    /// extractors are ever consulted, so sweeping it here would pass on the
    /// middleware rather than on the handler and would protect nothing.
    /// `tests/http_control_plane.rs` drives the authenticated surface against a
    /// live server with a real session; that is the sweep that reaches those
    /// handlers.
    #[cfg(feature = "control-plane")]
    #[tokio::test]
    async fn no_unauthenticated_control_plane_route_answers_an_internal_error() {
        let (builder, _store) = HttpStateTestBuilder::local_admin().await;
        let state = builder.build().await.expect("local admin HTTP state");

        let routes = [
            (Method::GET, "/api/v1/auth/config"),
            (Method::GET, "/api/v1/admin/session"),
        ];

        for (method, uri) in routes {
            let mut router = build_router(state.clone(), None).expect("router builds in tests");
            let response = router
                .call(request(method.clone(), uri))
                .await
                .expect("dispatch");
            let status = response.status();
            let body = body_text(response).await;
            assert!(
                !status.is_server_error(),
                "{method} {uri} answered {status}, which is an internal error rather than \
                 the refusal or rejection the route is mounted to answer: {body}"
            );
        }
    }

    /// The scrape path a deployment at `base_path` must configure.
    fn metrics_path_for_base(base_path: &str) -> String {
        if base_path.is_empty() {
            "/metrics".to_string()
        } else {
            format!("{base_path}/metrics")
        }
    }

    /// The mount base a shipped scrape config says it is written for.
    fn declared_base_path(source: &str) -> Option<String> {
        source.lines().find_map(|line| {
            let rest = line.trim().strip_prefix("# assumed_base_path:")?;
            let value = rest.trim().strip_prefix('\"')?;
            value.split('\"').next().map(str::to_owned)
        })
    }

    /// The `metrics_path` a shipped scrape config sets.
    fn configured_metrics_path(source: &str) -> Option<String> {
        source.lines().find_map(|line| {
            line.trim()
                .strip_prefix("metrics_path:")
                .map(|rest| rest.trim().to_owned())
        })
    }

    /// A deployment under a mount base serves the exposition under that base.
    ///
    /// The path of `MEMORY_MCP_HTTP_PUBLIC_BASE_URL` *is* the mount base — there
    /// is no separate knob — and the router nests the whole app under it, so a
    /// prefixed deployment reaches `/metrics` only as `<base>/metrics`. A scrape
    /// config that keeps `/metrics` there gets a 404 on every scrape, which is a
    /// blank dashboard and a `ScrapeTargetDown` firing, not an error anyone
    /// reads as a configuration mistake.
    ///
    /// The shipped configs are written for the root-mounted bundled stack, where
    /// `/metrics` is correct. Each states the base path it assumes, and this
    /// check holds the two together: changing one without the other fails.
    #[test]
    fn scrape_path_matches_base_path() {
        assert_eq!(metrics_path_for_base(""), "/metrics");
        assert_eq!(metrics_path_for_base("/memory"), "/memory/metrics");

        for (name, source) in [
            (
                "observability/vmagent/vmagent.yml",
                include_str!("../../../../observability/vmagent/vmagent.yml"),
            ),
            (
                "observability/prometheus.yml",
                include_str!("../../../../observability/prometheus.yml"),
            ),
        ] {
            let assumed = declared_base_path(source).unwrap_or_else(|| {
                panic!(
                    "{name} must state the mount base it is written for, as a \
                     `# assumed_base_path: \"…\"` line, or a prefixed deployment \
                     inherits a path that 404s"
                )
            });
            let configured = configured_metrics_path(source)
                .unwrap_or_else(|| panic!("{name} must set `metrics_path:`"));
            assert_eq!(
                configured,
                metrics_path_for_base(&assumed),
                "{name}: `metrics_path` must be `<assumed_base_path>/metrics` — the \
                 path of MEMORY_MCP_HTTP_PUBLIC_BASE_URL is the mount base, and the \
                 router nests `/metrics` under it"
            );
        }
    }
}
