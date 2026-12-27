//! [`OidcClient`] — discovery, authorization URL, code exchange,
//! and ID-token validation.

use crate::error::MemoryError;

use super::flow_material::{
    AccessClaims, AuthError, OidcNonce, OidcState, OidcTokens, PkceCode,
    SUPPORTED_ID_TOKEN_ALGORITHMS,
};
use super::jwks::JwksCache;

#[derive(Clone)]
pub struct OidcClient {
    /// The issuer exactly as the provider publishes it in discovery — not the
    /// configured spelling. `jsonwebtoken` compares the `iss` claim exactly,
    /// so the published form is authoritative (see `resolve_published_issuer`).
    issuer: String,
    client_id: String,
    audience: String,
    redirect_uri: String,
    /// The algorithms accepted for ID tokens: an explicit
    /// `MEMORY_MCP_HTTP_OIDC_ALLOWED_ALG` is a single pin; `auto` is the safe
    /// set intersected with the provider's advertisement at discovery.
    allowed_algorithms: Vec<&'static str>,
    authorization_endpoint: String,
    token_endpoint: String,
    jwks: JwksCache,
    http: reqwest::Client,
    diagnostics: std::sync::Arc<super::diagnostics::ProviderDiagnostics>,
}

impl OidcClient {
    /// Perform OIDC discovery and initialize the JWKS cache.
    pub async fn new(
        issuer: &str,
        client_id: &str,
        audience: &str,
        redirect_uri: &str,
        allowed_algorithm: &str,
    ) -> Result<Self, MemoryError> {
        let settings = super::provider::ProviderSettings::new(
            issuer,
            client_id,
            audience,
            redirect_uri,
            allowed_algorithm,
        )?;
        let http = super::provider::http_client()?;
        Self::discover(&settings, &http)
            .await
            .map_err(|failure| MemoryError::Unavailable(failure.to_string()))
    }

    pub(crate) async fn discover(
        settings: &super::provider::ProviderSettings,
        http: &reqwest::Client,
    ) -> Result<Self, super::provider::ProviderFailure> {
        let diagnostics = super::diagnostics::ProviderDiagnostics::default();
        let mut observation = super::diagnostics::RequestObservation::new(
            &diagnostics,
            super::diagnostics::ProviderStage::Discovery,
        );
        let result = async {
            use super::provider;
            let discovery = provider::json(http.get(format!(
                "{}/.well-known/openid-configuration",
                normalize_issuer(&settings.issuer)
            )))
            .await?;
            Self::from_metadata(settings, http, &discovery)
        }
        .await;
        observation.finish(match &result {
            Ok(_) => super::diagnostics::ProviderOutcome::Success,
            Err(failure) => failure.outcome(),
        });
        result
    }

    pub(crate) fn from_metadata(
        settings: &super::provider::ProviderSettings,
        http: &reqwest::Client,
        discovery: &serde_json::Value,
    ) -> Result<Self, super::provider::ProviderFailure> {
        use super::provider::{self, ProviderFailure};
        let issuer = resolve_published_issuer(&settings.issuer, discovery)
            .map_err(|_| ProviderFailure::invalid())?;
        let allowed_algorithms = resolve_allowed_algorithms(&settings.allowed_algorithm, discovery)
            .map_err(|_| ProviderFailure::invalid())?;
        let endpoint = |field: &str| -> Result<String, ProviderFailure> {
            let value = discovery
                .get(field)
                .and_then(serde_json::Value::as_str)
                .ok_or_else(ProviderFailure::invalid)?;
            provider::validate_url(value)?;
            Ok(value.to_owned())
        };
        Ok(Self {
            issuer,
            client_id: settings.client_id.clone(),
            audience: settings.audience.clone(),
            redirect_uri: settings.redirect_uri.clone(),
            allowed_algorithms,
            authorization_endpoint: endpoint("authorization_endpoint")?,
            token_endpoint: endpoint("token_endpoint")?,
            jwks: JwksCache::from_parts(
                http.clone(),
                endpoint("jwks_uri")?,
                std::time::Duration::from_mins(5),
            ),
            http: http.clone(),
            diagnostics: std::sync::Arc::new(super::diagnostics::ProviderDiagnostics::default()),
        })
    }

    /// Build the authorization URL with PKCE and nonce.
    pub fn authorize_url(
        &self,
        state: &OidcState,
        pkce: &PkceCode,
        nonce: &OidcNonce,
    ) -> Result<String, MemoryError> {
        use oauth2::basic::BasicClient;
        use oauth2::{
            AuthUrl, ClientId, CsrfToken, PkceCodeChallenge, PkceCodeVerifier, RedirectUrl, Scope,
        };

        let auth_url = AuthUrl::new(self.authorization_endpoint.clone()).map_err(|error| {
            MemoryError::ConfigInvalid(format!("invalid OIDC authorization URL: {error}"))
        })?;
        let redirect_url = RedirectUrl::new(self.redirect_uri.clone()).map_err(|error| {
            MemoryError::ConfigInvalid(format!("invalid OIDC redirect URL: {error}"))
        })?;
        let client = BasicClient::new(ClientId::new(self.client_id.clone()))
            .set_auth_uri(auth_url)
            .set_redirect_uri(redirect_url);

        let pkce_challenge = PkceCodeChallenge::from_code_verifier_sha256(&PkceCodeVerifier::new(
            pkce.verifier.clone(),
        ));

        let (mut url, _csrf) = client
            .authorize_url(|| CsrfToken::new(state.as_str().to_string()))
            .add_scope(Scope::new("openid".to_string()))
            // `profile` carries the optional `name` / `preferred_username`
            // claims an Account's display name comes from. Both are optional:
            // a provider that issues neither still authenticates.
            .add_scope(Scope::new("profile".to_string()))
            .set_pkce_challenge(pkce_challenge)
            .url();

        url.query_pairs_mut().append_pair("nonce", nonce.as_str());
        url.query_pairs_mut().append_pair(
            "max_age",
            &super::super::recent_auth::DEFAULT_REAUTH_MAX_AGE
                .as_secs()
                .to_string(),
        );

        Ok(url.to_string())
    }

    /// Exchange an authorization code for tokens using raw reqwest.
    pub async fn exchange_code(
        &self,
        code: String,
        pkce: PkceCode,
    ) -> Result<OidcTokens, AuthError> {
        use super::diagnostics::{
            ProviderComponent, ProviderOutcome, ProviderStage, ProviderState, RequestObservation,
        };
        let mut observation = RequestObservation::new(&self.diagnostics, ProviderStage::Token);
        let result = async {
            let params = [
                ("grant_type", "authorization_code".to_string()),
                ("code", code),
                ("redirect_uri", self.redirect_uri.clone()),
                ("client_id", self.client_id.clone()),
                ("code_verifier", pkce.verifier),
            ];

            let form_body = params
                .iter()
                .map(|(key, value)| {
                    format!(
                        "{}={}",
                        form_urlencode_component(key),
                        form_urlencode_component(value),
                    )
                })
                .collect::<Vec<_>>()
                .join("&");
            let request = self
                .http
                .post(&self.token_endpoint)
                .header(
                    reqwest::header::CONTENT_TYPE,
                    "application/x-www-form-urlencoded",
                )
                .body(form_body);
            let (status, bytes, retry_after) = super::provider::response(request)
                .await
                .map_err(|failure| failure.auth())?;
            if !status.is_success() {
                let invalid_grant = serde_json::from_slice::<serde_json::Value>(&bytes)
                    .ok()
                    .is_some_and(|body| {
                        body.get("error").and_then(serde_json::Value::as_str)
                            == Some("invalid_grant")
                    });
                log_exchange_rejection(status.as_u16(), None);
                if invalid_grant {
                    return Err(AuthError::InvalidGrant);
                }
                return Err(super::provider::ProviderFailure {
                    kind: super::provider::ProviderFailureKind::Http,
                    status: Some(status.as_u16()),
                    retry_after,
                }
                .auth());
            }
            let body: serde_json::Value = serde_json::from_slice(&bytes)
                .map_err(|_| super::provider::ProviderFailure::invalid().auth())?;

            let id_token = body
                .get("id_token")
                .and_then(|v| v.as_str())
                .ok_or_else(|| {
                    log_exchange_rejection(status.as_u16(), Some("no_id_token"));
                    AuthError::MalformedToken
                })?
                .to_string();

            Ok(OidcTokens { id_token })
        }
        .await;
        let outcome = match &result {
            Ok(_) => ProviderOutcome::Success,
            Err(AuthError::InvalidGrant) => ProviderOutcome::Refused,
            Err(AuthError::MalformedToken) => ProviderOutcome::InvalidResponse,
            Err(_) => ProviderOutcome::Unavailable,
        };
        observation.finish(outcome);
        self.diagnostics.transition(
            ProviderComponent::Token,
            if matches!(outcome, ProviderOutcome::Success | ProviderOutcome::Refused) {
                ProviderState::Ready
            } else {
                ProviderState::Backoff
            },
            outcome.label(),
            None,
            std::time::Duration::ZERO,
        );
        result
    }

    /// Validate an ID token: issuer, audience, algorithm, expiry, JWKS signature.
    pub async fn validate_id_token(&self, token: &str) -> Result<AccessClaims, AuthError> {
        use jsonwebtoken::{Algorithm, DecodingKey, decode};

        let header = jsonwebtoken::decode_header(token).map_err(AuthError::Jwt)?;

        let kid = header.kid.ok_or(AuthError::MissingKeyId)?;

        let alg = match header.alg {
            Algorithm::RS256 => "RS256",
            Algorithm::RS384 => "RS384",
            Algorithm::RS512 => "RS512",
            Algorithm::ES256 => "ES256",
            Algorithm::EdDSA => "EdDSA",
            // Named even on the way out: an algorithm this build does not know
            // is exactly the case where the operator needs to see which one
            // the provider used.
            other => {
                return Err(AuthError::DisallowedAlgorithm {
                    alg: format!("{other:?}"),
                    kid: kid.clone(),
                });
            }
        };

        if !self.allowed_algorithms.contains(&alg) {
            return Err(AuthError::DisallowedAlgorithm {
                alg: alg.to_owned(),
                kid,
            });
        }

        let key: DecodingKey = self.jwks.key_for(&kid).await?;

        let validation = self.jwt_validation(header.alg)?;

        let token_data =
            decode::<AccessClaims>(token, &key, &validation).map_err(AuthError::Jwt)?;

        Ok(token_data.claims)
    }

    /// Shared issuer, audience and resolved algorithm policy for signed tokens.
    pub fn jwt_validation(
        &self,
        algorithm: jsonwebtoken::Algorithm,
    ) -> Result<jsonwebtoken::Validation, AuthError> {
        let name = format!("{algorithm:?}");
        if !self.allowed_algorithms.contains(&name.as_str()) {
            return Err(AuthError::DisallowedAlgorithm {
                alg: name,
                kid: String::new(),
            });
        }
        let mut validation = jsonwebtoken::Validation::new(algorithm);
        validation.set_audience(&[&self.audience]);
        validation.set_issuer(&[&self.issuer]);
        validation.validate_exp = true;
        Ok(validation)
    }

    /// The JWKS cache the MCP OAuth resource-server path validates access
    /// tokens against. Shared with the login flow so both trust one key set,
    /// and so an unknown key triggers the same bounded single-flight refresh.
    pub fn jwks(&self) -> &JwksCache {
        &self.jwks
    }
}

/// Normalize an issuer identifier for comparison.
///
/// Providers disagree about a trailing slash on the issuer path — Rauthy >=
/// 0.35, for example, always publishes `https://host/auth/v1/` and cannot be
/// configured otherwise — so every config-vs-provider issuer comparison
/// normalizes both sides. Validation of tokens uses the provider's published
/// form verbatim instead.
pub(super) fn normalize_issuer(issuer: &str) -> &str {
    issuer.trim_end_matches('/')
}

/// Compare two issuer identifiers modulo a trailing slash.
pub(super) fn issuers_match(left: &str, right: &str) -> bool {
    normalize_issuer(left) == normalize_issuer(right)
}

/// Check a discovery document's `issuer` against the configured one and
/// return the *published* form. The published form is authoritative for
/// ID-token `iss` validation (`validate_id_token`) and for identity keying,
/// because `jsonwebtoken` compares `iss` exactly as published.
fn resolve_published_issuer(
    configured_issuer: &str,
    discovery: &serde_json::Value,
) -> Result<String, MemoryError> {
    let published = discovery
        .get("issuer")
        .and_then(|value| value.as_str())
        .ok_or_else(|| MemoryError::ConfigInvalid("OIDC discovery missing issuer".into()))?;
    if !issuers_match(published, configured_issuer) {
        return Err(MemoryError::ConfigInvalid(
            "OIDC discovery issuer does not match configured issuer".into(),
        ));
    }
    Ok(published.to_string())
}

/// Resolve the accepted ID-token algorithms. An explicit
/// `MEMORY_MCP_HTTP_OIDC_ALLOWED_ALG` stays a single pin; `auto` (the
/// default) intersects the provider's advertised set (discovery
/// `id_token_signing_alg_values_supported`) with the safe set below, and a
/// provider that advertises nothing usable is a startup error rather than a
/// silent widening.
fn resolve_allowed_algorithms(
    configured: &str,
    discovery: &serde_json::Value,
) -> Result<Vec<&'static str>, MemoryError> {
    if configured != crate::http::config::AUTO_OIDC_ALG {
        let pinned = SUPPORTED_ID_TOKEN_ALGORITHMS
            .iter()
            .copied()
            .find(|name| *name == configured)
            .ok_or_else(|| {
                MemoryError::ConfigInvalid(format!("OIDC allowed algorithm: {configured}"))
            })?;
        return Ok(vec![pinned]);
    }
    let Some(advertised) = discovery
        .get("id_token_signing_alg_values_supported")
        .and_then(serde_json::Value::as_array)
    else {
        return Ok(SUPPORTED_ID_TOKEN_ALGORITHMS.to_vec());
    };
    let resolved: Vec<&'static str> = SUPPORTED_ID_TOKEN_ALGORITHMS
        .iter()
        .copied()
        .filter(|name| advertised.iter().any(|value| value.as_str() == Some(name)))
        .collect();
    if resolved.is_empty() {
        return Err(MemoryError::ConfigInvalid(
            "OIDC provider advertises no supported ID-token signing algorithm".into(),
        ));
    }
    Ok(resolved)
}

fn form_urlencode_component(value: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                encoded.push(byte as char);
            }
            b' ' => encoded.push('+'),
            other => {
                encoded.push('%');
                encoded.push(HEX[(other >> 4) as usize] as char);
                encoded.push(HEX[(other & 0x0F) as usize] as char);
            }
        }
    }
    encoded
}

/// Record that the provider refused a code exchange, through the deployment's
/// logger.
///
/// The status is the whole signal — a refused exchange answers 503,
/// indistinguishable from a JWKS or transport failure without it — and the
/// response body is deliberately not read, because a provider's
/// `error_description` can echo request content back.
fn log_exchange_rejection(status: u16, reason: Option<&str>) {
    let mut event = std::collections::HashMap::new();
    event.insert("op".into(), "oidc.code_exchange_rejected".into());
    event.insert("provider_status".into(), status.to_string().into());
    if let Some(reason) = reason {
        event.insert("reason".into(), reason.to_string().into());
    }
    crate::logging::emit(event, crate::logging::LogLevel::Warn);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn authorization_client() -> OidcClient {
        OidcClient {
            issuer: "https://idp.example.com".into(),
            client_id: "memory-mcp".into(),
            audience: "memory-mcp".into(),
            redirect_uri: "https://memory.example.com/auth/callback".into(),
            allowed_algorithms: vec!["RS256"],
            authorization_endpoint: "https://idp.example.com/authorize?tenant=one".into(),
            token_endpoint: "https://idp.example.com/token".into(),
            http: super::super::provider::http_client().expect("fixture HTTP client"),
            diagnostics: std::sync::Arc::new(
                super::super::diagnostics::ProviderDiagnostics::default(),
            ),
            jwks: JwksCache::from_parts(
                reqwest::Client::new(),
                "https://idp.example.com/jwks".into(),
                std::time::Duration::from_mins(5),
            ),
        }
    }

    #[test]
    fn authorization_url_encodes_fixed_flow_values_and_the_rfc_pkce_challenge() {
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        let pkce = PkceCode {
            verifier: verifier.into(),
            challenge: "must-be-derived-from-the-verifier".into(),
        };
        let url = authorization_client()
            .authorize_url(
                &OidcState("state /?&".into()),
                &pkce,
                &OidcNonce("nonce +/=".into()),
            )
            .expect("authorization URL");
        let query = reqwest::Url::parse(&url)
            .expect("absolute authorization URL")
            .query_pairs()
            .into_owned()
            .collect::<std::collections::HashMap<_, _>>();

        assert_eq!(query.get("response_type").map(String::as_str), Some("code"));
        assert_eq!(
            query.get("client_id").map(String::as_str),
            Some("memory-mcp")
        );
        assert_eq!(
            query.get("redirect_uri").map(String::as_str),
            Some("https://memory.example.com/auth/callback")
        );
        assert_eq!(
            query.get("scope").map(String::as_str),
            Some("openid profile")
        );
        assert_eq!(query.get("state").map(String::as_str), Some("state /?&"));
        assert_eq!(query.get("max_age").map(String::as_str), Some("600"));
        assert_eq!(query.get("nonce").map(String::as_str), Some("nonce +/="));
        assert_eq!(
            query.get("code_challenge").map(String::as_str),
            Some("E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM")
        );
        assert_eq!(
            query.get("code_challenge_method").map(String::as_str),
            Some("S256")
        );
        assert_eq!(query.get("tenant").map(String::as_str), Some("one"));
    }

    fn discovery_with_issuer(issuer: &str) -> serde_json::Value {
        serde_json::json!({ "issuer": issuer })
    }

    /// Rauthy >= 0.35 publishes its issuer with a trailing slash and refuses
    /// to drop it, so a bare configuration must still pass — and the published
    /// slashed form is what later `iss` validation compares against.
    #[test]
    fn a_published_trailing_slash_matches_a_bare_configuration() {
        let published = resolve_published_issuer(
            "https://idp.example.com/auth/v1",
            &discovery_with_issuer("https://idp.example.com/auth/v1/"),
        )
        .expect("slash-insensitive comparison");
        assert_eq!(published, "https://idp.example.com/auth/v1/");
    }

    /// The reverse spelling (the operator copies the published form including
    /// the slash) must pass too, and the published form stays authoritative.
    #[test]
    fn a_configured_trailing_slash_matches_a_bare_published_issuer() {
        let published = resolve_published_issuer(
            "https://idp.example.com/auth/v1/",
            &discovery_with_issuer("https://idp.example.com/auth/v1"),
        )
        .expect("slash-insensitive comparison");
        assert_eq!(published, "https://idp.example.com/auth/v1");
    }

    #[test]
    fn a_different_issuer_is_rejected() {
        let result = resolve_published_issuer(
            "https://idp.example.com/auth/v1",
            &discovery_with_issuer("https://other.example.com/auth/v1"),
        );
        std::assert_matches!(result, Err(MemoryError::ConfigInvalid(_)));
    }

    #[test]
    fn a_discovery_document_without_an_issuer_is_rejected() {
        let result = resolve_published_issuer("https://idp.example.com", &serde_json::json!({}));
        std::assert_matches!(result, Err(MemoryError::ConfigInvalid(_)));
    }

    /// The RFC 9207 authorization-response `iss` is compared against the
    /// configured issuer with the same normalization.
    #[test]
    fn issuer_comparison_normalizes_trailing_slashes() {
        assert!(issuers_match(
            "https://idp.example.com/",
            "https://idp.example.com"
        ));
        assert!(issuers_match(
            "https://idp.example.com",
            "https://idp.example.com/"
        ));
        assert!(!issuers_match(
            "https://idp.example.com/",
            "https://other.example.com/"
        ));
    }

    /// `auto` intersects the provider's advertised algorithms with the safe
    /// set — the shape Rauthy publishes (`RS256, RS384, RS512, EdDSA`) is
    /// accepted whole, anything outside the safe set is dropped.
    #[test]
    fn auto_algorithms_intersect_the_advertisement_with_the_safe_set() {
        let advertised = serde_json::json!({"id_token_signing_alg_values_supported": ["RS256", "RS384", "RS512", "EdDSA"]});
        assert_eq!(
            resolve_allowed_algorithms("auto", &advertised).expect("advertised"),
            vec!["RS256", "RS384", "RS512", "EdDSA"]
        );
        let mixed =
            serde_json::json!({"id_token_signing_alg_values_supported": ["HS256", "RS256"]});
        assert_eq!(
            resolve_allowed_algorithms("auto", &mixed).expect("mixed"),
            vec!["RS256"]
        );
    }

    /// A provider that does not advertise its algorithms gets the safe set.
    #[test]
    fn auto_algorithms_fall_back_to_the_safe_set_when_the_provider_is_silent() {
        assert_eq!(
            resolve_allowed_algorithms("auto", &serde_json::json!({})).expect("silent"),
            vec!["RS256", "RS384", "RS512", "ES256", "EdDSA"]
        );
    }

    #[test]
    fn auto_algorithms_fail_startup_when_nothing_safe_is_advertised() {
        let unsafe_only =
            serde_json::json!({"id_token_signing_alg_values_supported": ["HS256", "PS256"]});
        std::assert_matches!(
            resolve_allowed_algorithms("auto", &unsafe_only),
            Err(MemoryError::ConfigInvalid(_))
        );
    }

    /// `jsonwebtoken` 11 verifies signatures only when the build enables
    /// exactly one crypto-provider feature (`rust_crypto` or `aws_lc_rs`);
    /// with neither, `decode` panics instead of returning — under the release
    /// profile's `panic = "abort"` that killed the whole process on the first
    /// OIDC callback. This pins the wiring: a valid RS256 token fed through
    /// the production JWKS path (`from_rsa_components`) must verify.
    #[test]
    fn signature_verification_decodes_a_valid_rs256_token() {
        use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode};

        const N: &str = "jFDolAoizo_h2RyMsAYYCP0yJsg_oEZNlRDkY41tS23Ns0KH9xo0S2x26YSOzro5PjByxjuxPUczAKfjT5a8fCnqzGWZzetcpunRTD1GNqa0yoojJlWpIMSQsPBwkpPdZxlzokcKpWZT_zuSSQPitxW1JQeLs6mXdkEduHv5xnxuSs6YA4usiWjqCAprMf7QGl_y_NIjmZ3fOzqRfo8sZmV-5C9lrKtVnk28DtuFS6tjuZgNULCRWSQtek0JVfKs0D2_yrfyBoUKTDGggMAN3ytVokl3xwA2U9CCiIP2iNQoR-6lU0c78IPWksBWTWMt0LMtNZtu412Ur1c4EaS71w";
        const E: &str = "AQAB";
        const TOKEN: &str = "eyJhbGciOiJSUzI1NiIsImtpZCI6ImZpeHR1cmUta2V5IiwidHlwIjoiSldUIn0.eyJpc3MiOiJodHRwczovL2lkcC5leGFtcGxlLmNvbSIsInN1YiI6ImZpeHR1cmUtdXNlciIsImF1ZCI6Im1lbW9yeS1tY3AiLCJleHAiOjQxMDI0NDQ4MDB9.RQUb1jTpNpHx5geL9PYGUwTtWwsRHWC4SggqOgWB43_vCL8w2Br9qdnjm-icqzvUWXAl6nW-AgXbnjC89682M3wMGlHxggShZeX_rwg-QXu_ZmCkAALFXZKXbvssvqHiP4K4UbuKSbx93RZ2Tzm-I2-64H5EfwMf8o2UaI_hXuH50oH3eKVmEUcLwRqajN7SsYn0d6IKQsYQGNa8MmZvRBGloFdxwLidTh-eQXrsvNZo4Odbr7UhkEWwA0RP1SsVLDmAO9Exk4ptGnJ75j6GlvY1F7ONipYO5EW13n_fYMvfJ0ypkiaK4TWFoZ6Zu7z8rTHqTbY9oJHP8GyMdIIqjw";

        let key = DecodingKey::from_rsa_components(N, E).expect("fixture JWKS key");
        let mut validation = Validation::new(Algorithm::RS256);
        validation.set_issuer(&["https://idp.example.com"]);
        validation.set_audience(&["memory-mcp"]);

        let token = decode::<serde_json::Value>(TOKEN, &key, &validation)
            .expect("RS256 signature verification must work");
        assert_eq!(token.claims["sub"], serde_json::json!("fixture-user"));
    }

    /// An explicit `MEMORY_MCP_HTTP_OIDC_ALLOWED_ALG` stays a single pin, no
    /// matter what the provider advertises.
    #[test]
    fn an_explicit_algorithm_stays_a_single_pin() {
        assert_eq!(
            resolve_allowed_algorithms(
                "EdDSA",
                &serde_json::json!({"id_token_signing_alg_values_supported": ["RS256"]})
            )
            .expect("pinned"),
            vec!["EdDSA"]
        );
        std::assert_matches!(
            resolve_allowed_algorithms("PS256", &serde_json::json!({})),
            Err(MemoryError::ConfigInvalid(_))
        );
    }

    // --- discovery, code exchange and ID-token validation -----------------

    use crate::control::oidc::test_provider::{
        KEY_ID as PROVIDER_KEY_ID, MockProvider, MockProviderConfig, RSA_PRIVATE_PEM, TokenAnswer,
        sign_id_token,
    };

    /// A far-future expiry, so the assertions never race the wall clock.
    const FAR_FUTURE: u64 = 4_102_444_800; // 2100-01-01T00:00:00Z
    /// The audience and redirect URI the clients below are configured with.
    const CLIENT_AUDIENCE: &str = "memory-mcp";
    const CLIENT_REDIRECT: &str = "https://app.example/callback";

    /// A client that has completed discovery against `provider`.
    async fn discovered_client(provider: &MockProvider) -> OidcClient {
        OidcClient::new(
            provider.base_url(),
            "memory-mcp",
            CLIENT_AUDIENCE,
            CLIENT_REDIRECT,
            "auto",
        )
        .await
        .expect("discovery succeeds against the mock provider")
    }

    /// The ID-token claims a provider issues for `sub`, naming `issuer`.
    fn id_token_claims(issuer: &str, sub: &str) -> serde_json::Value {
        serde_json::json!({
            "sub": sub,
            "iss": issuer,
            "aud": CLIENT_AUDIENCE,
            "exp": FAR_FUTURE,
        })
    }

    #[tokio::test]
    async fn discovery_builds_a_client_that_authorizes_at_the_discovered_endpoint() {
        let provider = MockProvider::spawn(MockProviderConfig::default()).await;
        let client = discovered_client(&provider).await;

        let url = client
            .authorize_url(&OidcState::new(), &PkceCode::new(), &OidcNonce::new())
            .expect("authorization URL");

        assert!(
            url.starts_with(&format!("{}/auth", provider.base_url())),
            "the authorization endpoint must come from discovery, got {url}"
        );
    }

    /// The freshly minted PKCE pair must be self-consistent — the challenge is
    /// `S256(verifier)`. A mismatch is invisible until the provider refuses the
    /// code exchange, so pin it where it is cheap.
    #[test]
    fn pkce_new_derives_the_challenge_from_its_own_verifier() {
        use oauth2::{PkceCodeChallenge, PkceCodeVerifier};

        let pkce = PkceCode::new();

        assert_eq!(
            pkce.challenge,
            PkceCodeChallenge::from_code_verifier_sha256(&PkceCodeVerifier::new(
                pkce.verifier.clone()
            ))
            .as_str(),
            "the challenge must be S256(verifier) or every code exchange fails"
        );
    }

    #[tokio::test]
    async fn discovery_rejects_a_document_for_another_issuer() {
        let provider = MockProvider::spawn(MockProviderConfig {
            published_issuer: Some("https://evil.example".to_string()),
            ..Default::default()
        })
        .await;

        let result = OidcClient::new(
            provider.base_url(),
            "memory-mcp",
            CLIENT_AUDIENCE,
            CLIENT_REDIRECT,
            "auto",
        )
        .await;

        std::assert_matches!(result.err(), Some(MemoryError::Unavailable(_)));
    }

    #[tokio::test]
    async fn discovery_fails_when_the_provider_advertises_no_supported_algorithm() {
        // `auto` intersects the advertisement with the safe set, so a provider
        // offering only a symmetric algorithm leaves it empty — a startup error
        // rather than a silent widening.
        let provider = MockProvider::spawn(MockProviderConfig {
            algorithms: vec!["HS256".to_string()],
            ..Default::default()
        })
        .await;

        let result = OidcClient::new(
            provider.base_url(),
            "memory-mcp",
            CLIENT_AUDIENCE,
            CLIENT_REDIRECT,
            "auto",
        )
        .await;

        std::assert_matches!(result.err(), Some(MemoryError::Unavailable(_)));
    }

    #[tokio::test]
    async fn discovery_reports_an_unreachable_provider() {
        // A port nothing listens on: discovery must fail, not hang or panic.
        let result = OidcClient::new(
            "http://127.0.0.1:1",
            "memory-mcp",
            CLIENT_AUDIENCE,
            CLIENT_REDIRECT,
            "auto",
        )
        .await;

        std::assert_matches!(result.err(), Some(MemoryError::Unavailable(_)));
    }

    #[tokio::test]
    async fn exchange_code_returns_the_provider_id_token() {
        // `exchange_code` only extracts the `id_token` from the token response,
        // so the fixture's issuer need not name this provider.
        let id_token = sign_id_token(&id_token_claims("https://idp.example", "user-1"));
        let provider = MockProvider::spawn(MockProviderConfig {
            token: TokenAnswer::IdToken(id_token.clone()),
            ..Default::default()
        })
        .await;
        let client = discovered_client(&provider).await;

        let tokens = client
            .exchange_code("auth-code".to_string(), PkceCode::new())
            .await
            .expect("the provider answers with an id_token");

        assert_eq!(tokens.id_token, id_token);
    }

    #[tokio::test]
    async fn exchange_code_reports_a_provider_refusal() {
        let provider = MockProvider::spawn(MockProviderConfig {
            token: TokenAnswer::Refused,
            ..Default::default()
        })
        .await;
        let client = discovered_client(&provider).await;

        let result = client
            .exchange_code("auth-code".to_string(), PkceCode::new())
            .await;

        std::assert_matches!(result, Err(AuthError::Unavailable { .. }));
    }

    #[tokio::test]
    async fn exchange_code_requires_an_id_token() {
        let provider = MockProvider::spawn(MockProviderConfig {
            token: TokenAnswer::NoIdToken,
            ..Default::default()
        })
        .await;
        let client = discovered_client(&provider).await;

        let result = client
            .exchange_code("auth-code".to_string(), PkceCode::new())
            .await;

        std::assert_matches!(result, Err(AuthError::MalformedToken));
    }

    #[tokio::test]
    async fn validate_id_token_accepts_a_token_signed_by_the_published_key() {
        let provider = MockProvider::spawn(MockProviderConfig::default()).await;
        let client = discovered_client(&provider).await;
        let token = sign_id_token(&id_token_claims(provider.base_url(), "user-1"));

        let claims = client
            .validate_id_token(&token)
            .await
            .expect("token validates");

        assert_eq!(claims.sub, "user-1");
    }

    #[tokio::test]
    async fn validate_id_token_rejects_a_token_with_no_key_id() {
        let provider = MockProvider::spawn(MockProviderConfig::default()).await;
        let client = discovered_client(&provider).await;
        let mut header = jsonwebtoken::Header::new(jsonwebtoken::Algorithm::RS256);
        header.kid = None;
        let token = jsonwebtoken::encode(
            &header,
            &id_token_claims(provider.base_url(), "user-1"),
            &jsonwebtoken::EncodingKey::from_rsa_pem(RSA_PRIVATE_PEM.as_bytes())
                .expect("fixture key"),
        )
        .expect("token signs");

        let result = client.validate_id_token(&token).await;

        std::assert_matches!(result, Err(AuthError::MissingKeyId));
    }

    #[tokio::test]
    async fn validate_id_token_rejects_an_algorithm_the_provider_never_advertised() {
        let provider = MockProvider::spawn(MockProviderConfig::default()).await;
        let client = discovered_client(&provider).await;
        // A symmetric header for a provider that only advertises RS256: the
        // token must be refused before any signature check.
        let mut header = jsonwebtoken::Header::new(jsonwebtoken::Algorithm::HS256);
        header.kid = Some(PROVIDER_KEY_ID.to_string());
        let token = jsonwebtoken::encode(
            &header,
            &id_token_claims(provider.base_url(), "user-1"),
            &jsonwebtoken::EncodingKey::from_secret(b"secret").expect("fixture secret key"),
        )
        .expect("token signs");

        let result = client.validate_id_token(&token).await;

        std::assert_matches!(result, Err(AuthError::DisallowedAlgorithm { .. }));
    }

    #[tokio::test]
    async fn validate_id_token_rejects_an_expired_token() {
        let provider = MockProvider::spawn(MockProviderConfig::default()).await;
        let client = discovered_client(&provider).await;
        let mut claims = id_token_claims(provider.base_url(), "user-1");
        claims["exp"] = serde_json::json!(1);
        let token = sign_id_token(&claims);

        let result = client.validate_id_token(&token).await;

        assert!(result.is_err(), "an expired ID token must not validate");
    }

    #[tokio::test]
    async fn validate_id_token_rejects_a_token_for_another_audience() {
        let provider = MockProvider::spawn(MockProviderConfig::default()).await;
        let client = discovered_client(&provider).await;
        let mut claims = id_token_claims(provider.base_url(), "user-1");
        claims["aud"] = serde_json::json!("some-other-service");
        let token = sign_id_token(&claims);

        let result = client.validate_id_token(&token).await;

        assert!(
            result.is_err(),
            "an ID token for another audience must not validate"
        );
    }

    #[tokio::test]
    async fn validate_id_token_rejects_a_token_from_another_issuer() {
        let provider = MockProvider::spawn(MockProviderConfig::default()).await;
        let client = discovered_client(&provider).await;
        let token = sign_id_token(&id_token_claims("https://evil.example", "user-1"));

        let result = client.validate_id_token(&token).await;

        assert!(
            result.is_err(),
            "an ID token from another issuer must not validate"
        );
    }
}
