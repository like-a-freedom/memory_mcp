//! Bearer-token authenticator.
//!
//! The cache and rate limiter live alongside the authenticator in
//! this module so a single file owns the request-path auth
//! behavior.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use lru::LruCache;

use super::api_keys::ApiKeyCredential;
use super::{AuthenticatedPrincipal, KeyVerifierBinding};
use crate::http::principal::cache::PrincipalCache;
use crate::http::registry::models::{AccountStatus, ApiKey, ApiKeyStatus};
use crate::http::registry::storage::{AccountStore, ApiKeyStore};
use crate::http::sync::recover_lock;

#[derive(Debug)]
pub enum AuthDecision {
    Allow(AuthenticatedPrincipal),
    Deny,
    NotApplicable,
}

/// Fixed-window per-`key_id` rate limiter, bounded to `capacity`
/// tracked keys. Evicted keys simply start a fresh window.
pub struct RateLimiter {
    window: Duration,
    max_per_window: u32,
    windows: Mutex<LruCache<String, (Instant, u32)>>,
}

impl RateLimiter {
    pub fn new(capacity: usize, window: Duration, max_per_window: u32) -> Self {
        let cap =
            std::num::NonZeroUsize::new(capacity.max(1)).unwrap_or(std::num::NonZeroUsize::MIN);
        Self {
            window,
            max_per_window,
            windows: Mutex::new(LruCache::new(cap)),
        }
    }

    pub fn allow(&self, key_id: &str) -> bool {
        let mut g = recover_lock(&self.windows);
        let now = Instant::now();
        match g.get_mut(key_id) {
            Some((start, count)) if now.duration_since(*start) < self.window => {
                if *count >= self.max_per_window {
                    return false;
                }
                *count += 1;
                true
            }
            _ => {
                g.put(key_id.to_string(), (now, 1));
                true
            }
        }
    }
}

/// Predicate: is the given `ApiKey` still valid for use? Used by
/// both the request-path verifier and the subscription revalidator
/// (`is_current`).
fn is_key_current(key: &ApiKey, now: DateTime<Utc>) -> bool {
    key.status == ApiKeyStatus::Active && key.expires_at.is_none_or(|expiry| expiry > now)
}

/// Verifies API-key credentials against the durable stores.
///
/// Two owner traits, and the pair is what verification actually needs: a key
/// is only valid while its account is active, so `is_current` revalidates both.
/// It used to hold the whole registry, which also let it mutate tenants,
/// sessions and browser policy.
pub struct Authenticator {
    accounts: Arc<dyn AccountStore>,
    api_keys: Arc<dyn ApiKeyStore>,
    cache: Arc<PrincipalCache>,
    pepper: Arc<Vec<u8>>,
    rate_limiter: Arc<RateLimiter>,
}

impl Authenticator {
    pub fn new(
        accounts: Arc<dyn AccountStore>,
        api_keys: Arc<dyn ApiKeyStore>,
        cache: Arc<PrincipalCache>,
        pepper: Vec<u8>,
        rate_limiter: Arc<RateLimiter>,
    ) -> Self {
        Self {
            accounts,
            api_keys,
            cache,
            pepper: Arc::new(pepper),
            rate_limiter,
        }
    }

    pub async fn authenticate_bearer(&self, header: &str) -> AuthDecision {
        let Ok(cred) = ApiKeyCredential::parse(header) else {
            return AuthDecision::NotApplicable;
        };
        if self.cache.get_negative(cred.key_id()) {
            crate::http::logging::log_auth_rejection(
                crate::http::logging::AuthRejection::CachedRejection,
                None,
            );
            return AuthDecision::Deny;
        }
        if !self.rate_limiter.allow(cred.key_id()) {
            crate::http::logging::log_auth_rejection(
                crate::http::logging::AuthRejection::RateLimited,
                None,
            );
            return AuthDecision::Deny;
        }
        let now = Utc::now();
        let mut verified = false;
        let mut principal: Option<AuthenticatedPrincipal> = None;

        if let Some(cached) = self.cache.get_positive(cred.key_id()) {
            // Re-validate the ApiKey status/expiry on every cache hit so
            // a revoked or expired key is rejected within one request
            // round-trip rather than waiting for the 60 s positive TTL.
            let current_key = self
                .api_keys
                .find_api_key(cred.key_id())
                .await
                .ok()
                .flatten();
            // Ownership is re-read alongside status/expiry: a key that no
            // longer belongs to the cached account must not keep acting as
            // that account just because its verifier still matches.
            // A positive cache hit still re-reads the account status. This
            // closes the deletion revocation window without requiring the
            // cache to become a second source of account lifecycle truth.
            let current_account = self
                .accounts
                .find_account_by_id(&cached.account.id)
                .await
                .ok()
                .flatten();
            if let Some(key) = current_key
                && is_key_current(&key, now)
                && key.account_id == cached.account.id
                && key.verifier.verify(&self.pepper, cred.secret())
                && let Some(account) = current_account
                && account.status == AccountStatus::Active
            {
                verified = true;
                principal = Some(AuthenticatedPrincipal::ApiKey {
                    account: Arc::new(account),
                    key_id: cred.key_id().to_owned(),
                    verifier_binding: KeyVerifierBinding::from(&key.verifier),
                    grants: key.grants,
                });
            } else {
                // Stale entry: key revoked/expired, secret mismatch, or
                // account suspended/deleted. Evict from both caches so the
                // next request performs a fresh store lookup.
                self.cache.invalidate(cred.key_id());
            }
        } else {
            // Store lookup. The verifier check happens against
            // the registry-stored verifier; we re-fetch the
            // verifier field from the store (not from the
            // credential) so a rotated key still works.
            let key = self
                .api_keys
                .find_api_key(cred.key_id())
                .await
                .ok()
                .flatten();
            if let Some(k) = key.as_ref()
                && is_key_current(k, now)
                && k.verifier.verify(&self.pepper, cred.secret())
            {
                let account = self
                    .accounts
                    .find_account_by_id(&k.account_id)
                    .await
                    .ok()
                    .flatten();
                if let Some(account) = account
                    && account.status == AccountStatus::Active
                {
                    let account = Arc::new(account);
                    self.cache
                        .put_positive(cred.key_id().to_string(), account.clone());
                    principal = Some(AuthenticatedPrincipal::ApiKey {
                        account,
                        key_id: cred.key_id().to_owned(),
                        verifier_binding: KeyVerifierBinding::from(&k.verifier),
                        grants: k.grants.clone(),
                    });
                    verified = true;
                }
            } else if key.is_some() {
                // Key exists in the store but is expired, revoked, or the
                // secret does not match. Clear any stale cache entries so
                // a negative cache entry is recorded below.
                self.cache.invalidate(cred.key_id());
            }
        }

        if !verified {
            self.cache.put_negative(cred.key_id().to_string());
            crate::http::logging::log_auth_rejection(
                crate::http::logging::AuthRejection::VerifyFailed,
                None,
            );
            return AuthDecision::Deny;
        }

        // Update last_used_at with a monotonic/CAS registry write.
        // A transient telemetry timestamp failure must not turn an
        // already valid request into an authentication failure, and
        // the raw secret is never written. The failure is still recorded —
        // at `DEBUG`, because this write is pure telemetry — so a wedge in
        // the key store is visible without turning it into a login outage.
        if let Err(error) = self.api_keys.touch_api_key(cred.key_id(), now).await {
            crate::logging::emit(
                std::collections::HashMap::from([
                    (
                        "op".to_string(),
                        serde_json::json!("http.auth.touch_failed"),
                    ),
                    ("error".to_string(), serde_json::json!(error.to_string())),
                ]),
                crate::logging::LogLevel::Debug,
            );
        }
        principal
            .map(AuthDecision::Allow)
            .unwrap_or(AuthDecision::Deny)
    }

    pub async fn is_current(&self, principal: &AuthenticatedPrincipal) -> bool {
        GrantBinding::from(principal)
            .current(
                self.accounts.as_ref(),
                self.api_keys.as_ref(),
                &principal.account().tenant_id,
                None,
            )
            .await
    }
}

/// A queued operation retains neither a bearer, its verifier nor an OIDC subject.
#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct GrantBinding {
    account_id: String,
    credential: Credential,
}

#[derive(serde::Serialize, serde::Deserialize)]
enum Credential {
    Key {
        id: String,
        digest: String,
    },
    Oidc {
        expires_at: u64,
        write: bool,
        references: bool,
    },
}

impl From<&AuthenticatedPrincipal> for GrantBinding {
    fn from(principal: &AuthenticatedPrincipal) -> Self {
        let credential = match principal {
            AuthenticatedPrincipal::ApiKey {
                key_id,
                grants,
                verifier_binding,
                ..
            } => Credential::Key {
                id: key_id.clone(),
                digest: verifier_binding.digest(grants),
            },
            #[cfg(feature = "control-plane")]
            AuthenticatedPrincipal::Oidc { expires_at, .. } => Credential::Oidc {
                expires_at: *expires_at,
                write: principal.permits(super::MEMORY_WRITE_SCOPE),
                references: principal.permits(super::MEMORY_READ_SCOPE),
            },
        };
        Self {
            account_id: principal.account_id().into(),
            credential,
        }
    }
}

impl GrantBinding {
    /// Scope retained receipts independently of the stable actor used by
    /// the item ledger. Renewing a token with equivalent rights is safe.
    pub(crate) fn task_scope(&self) -> &str {
        match &self.credential {
            Credential::Key { digest, .. } => digest,
            Credential::Oidc {
                write: true,
                references: true,
                ..
            } => "oidc-rw",
            Credential::Oidc { write: true, .. } => "oidc-w",
            Credential::Oidc { .. } => "oidc-denied",
        }
    }

    pub(crate) fn matches_task(&self, stored: &serde_json::Value) -> bool {
        use subtle::ConstantTimeEq;
        let Ok(original) = <Self as serde::Deserialize>::deserialize(stored) else {
            return false;
        };
        original.account_id == self.account_id
            && bool::from(
                self.task_scope()
                    .as_bytes()
                    .ct_eq(original.task_scope().as_bytes()),
            )
    }

    pub(crate) async fn current(
        &self,
        accounts: &dyn AccountStore,
        keys: &dyn ApiKeyStore,
        tenant_id: &str,
        required: Option<&str>,
    ) -> bool {
        use subtle::ConstantTimeEq;
        let Ok(Some(account)) = accounts.find_account_by_id(&self.account_id).await else {
            return false;
        };
        if account.status != AccountStatus::Active || account.tenant_id != tenant_id {
            return false;
        }
        match &self.credential {
            Credential::Key { id, digest } => {
                let Ok(Some(key)) = keys.find_api_key(id).await else {
                    return false;
                };
                key.account_id == self.account_id
                    && is_key_current(&key, Utc::now())
                    && required.is_none_or(|scope| key.grants.iter().any(|grant| grant == scope))
                    && bool::from(
                        digest.as_bytes().ct_eq(
                            KeyVerifierBinding::from(&key.verifier)
                                .digest(&key.grants)
                                .as_bytes(),
                        ),
                    )
            }
            Credential::Oidc {
                expires_at,
                write,
                references,
            } => {
                let allowed = match required {
                    None => true,
                    Some(super::MEMORY_WRITE_SCOPE) => *write,
                    Some(super::MEMORY_READ_SCOPE) => *references,
                    _ => false,
                };
                allowed
                    && u64::try_from(Utc::now().timestamp())
                        .is_ok_and(|seconds| seconds < *expires_at)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::MemoryError;
    use crate::http::registry::models::{
        Account, AccountStatus, ApiKey, ApiKeyStatus, KeyedVerifier,
    };
    use crate::http::registry::storage::InMemoryStore;

    fn active_account(id: &str, tenant_id: &str) -> Account {
        Account {
            id: id.to_string(),
            status: AccountStatus::Active,
            tenant_id: tenant_id.to_string(),
            created_at: Utc::now(),
            display_name: None,
        }
    }

    #[cfg(feature = "control-plane")]
    #[tokio::test]
    async fn expired_oauth_token_is_not_current_for_a_live_subscription() {
        let stores =
            crate::http::registry::RegistryStores::from_backend(Arc::new(InMemoryStore::default()));
        let account = active_account("acct_expired", "tenant");
        stores.accounts().write_account(&account).await.unwrap();
        let auth = Authenticator::new(
            stores.accounts(),
            stores.api_keys(),
            Arc::new(PrincipalCache::new(8)),
            b"pepper".to_vec(),
            Arc::new(RateLimiter::new(4, Duration::from_mins(1), 100)),
        );
        let principal = AuthenticatedPrincipal::Oidc {
            account: Arc::new(account),
            issuer: "issuer".into(),
            subject: "subject".into(),
            scope: "memory:read".into(),
            expires_at: 1,
        };
        assert!(!auth.is_current(&principal).await);
    }

    /// An API-key store that returns one active key and whose telemetry touch
    /// always fails — the discarded failure `authenticate_bearer` must record
    /// without turning a valid request into a refusal.
    struct TouchFails {
        key: ApiKey,
    }

    #[async_trait::async_trait]
    impl ApiKeyStore for TouchFails {
        async fn find_api_key(&self, key_id: &str) -> Result<Option<ApiKey>, MemoryError> {
            Ok((key_id == self.key.id).then(|| self.key.clone()))
        }

        async fn write_api_key(&self, _key: &ApiKey) -> Result<(), MemoryError> {
            Ok(())
        }

        async fn list_api_keys(
            &self,
            _account_id: &str,
        ) -> Result<Vec<crate::http::registry::models::ApiKeyMeta>, MemoryError> {
            Ok(Vec::new())
        }

        async fn update_grants(
            &self,
            _account_id: &str,
            _key_id: &str,
            _version: u64,
            _grants: &[String],
        ) -> Result<(), MemoryError> {
            unreachable!()
        }

        async fn revoke_api_key(
            &self,
            _account_id: &str,
            _key_id: &str,
        ) -> Result<(), MemoryError> {
            Ok(())
        }

        async fn touch_api_key(
            &self,
            _key_id: &str,
            _used_at: DateTime<Utc>,
        ) -> Result<(), MemoryError> {
            Err(MemoryError::Storage("key store unavailable".to_string()))
        }

        async fn create_api_key_if_below_limit(
            &self,
            _key: &ApiKey,
            _max_active: u32,
        ) -> Result<(), MemoryError> {
            Ok(())
        }

        async fn revoke_all_api_keys(&self, _account_id: &str) -> Result<u64, MemoryError> {
            Ok(0)
        }
    }

    /// A telemetry write that fails is recorded at `DEBUG` and the request is
    /// still allowed: `touch_api_key` timestamps a key, and a wedge in that
    /// write must not become a login outage. Before this, the failure was
    /// discarded with no trace at all.
    #[tokio::test]
    async fn a_failed_telemetry_touch_is_logged_at_debug_and_still_allows() {
        let pepper = b"pepper";
        let secret = b"Ab3defghij0123456789Ab3defghij0123456789";
        let key = ApiKey {
            id: "ak_01234567-89ab-4cde-8f01-23456789abcd".into(),
            account_id: "acct_1".into(),
            name: "k1".into(),
            verifier: KeyedVerifier::compute(pepper, secret),
            status: ApiKeyStatus::Active,
            created_at: Utc::now(),
            expires_at: None,
            last_used_at: None,
            version: 1,
            grants: vec!["memory:read".into(), "memory:write".into()],
        };
        let stores =
            crate::http::registry::RegistryStores::from_backend(Arc::new(InMemoryStore::default()));
        stores
            .accounts()
            .write_account(&active_account("acct_1", "ten_1"))
            .await
            .unwrap();
        let auth = Authenticator::new(
            stores.accounts(),
            Arc::new(TouchFails { key }),
            Arc::new(PrincipalCache::new(8)),
            pepper.to_vec(),
            Arc::new(RateLimiter::new(4, Duration::from_mins(1), 100)),
        );
        let sink = crate::logging::capture::install();
        let raw = format!(
            "mem_sk_ak_01234567-89ab-4cde-8f01-23456789abcd_{}",
            str::from_utf8(secret).unwrap()
        );

        let decision = crate::logging::capture::with_level("debug", || async {
            auth.authenticate_bearer(&raw).await
        })
        .await;

        std::assert_matches!(
            decision,
            AuthDecision::Allow(_),
            "a telemetry failure must not refuse a valid key"
        );
        let recorded = sink.lines();
        assert!(
            recorded
                .iter()
                .any(|line| line.contains("op=http.auth.touch_failed") && line.contains("DEBUG")),
            "the discarded telemetry failure must be recorded at DEBUG: {recorded:?}"
        );
    }

    /// A rate-limited key is refused at `WARN` with a bounded reason, so an
    /// operator can see refusals as a rate rather than reading the raw header.
    #[tokio::test]
    async fn a_rate_limited_key_is_logged_with_reason_rate_limited() {
        // A well-formed credential: `ApiKeyCredential::parse` must accept it so
        // the refusal reaches the rate limiter rather than the parse branch.
        let credential = "mem_sk_ak_01234567-89ab-4cde-8f01-23456789abcd_Ab3defghij0123456789Ab3defghij0123456789";
        // The limiter allows an unseen key once, so prime it — the second
        // attempt within the window is the one refused.
        let limiter = Arc::new(RateLimiter::new(4, Duration::from_mins(1), 1));
        assert!(limiter.allow("ak_01234567-89ab-4cde-8f01-23456789abcd"));
        let auth = Authenticator::new(
            Arc::new(InMemoryStore::default()),
            Arc::new(InMemoryStore::default()),
            Arc::new(PrincipalCache::new(8)),
            b"pepper".to_vec(),
            limiter,
        );
        let sink = crate::logging::capture::install();

        let decision = auth.authenticate_bearer(credential).await;

        std::assert_matches!(decision, AuthDecision::Deny);
        let recorded = sink.lines();
        assert!(
            recorded
                .iter()
                .any(|line| line.contains("op=http.auth.rejected")
                    && line.contains("reason=rate_limited")),
            "the refusal must name its bounded reason: {recorded:?}"
        );
    }

    /// The raw credential is never written, whatever the refusal.
    #[tokio::test]
    async fn a_refusal_line_never_contains_the_credential() {
        const SECRET: &str = "Ab3defghij0123456789Ab3defghij0123456789";
        let credential = format!("mem_sk_ak_01234567-89ab-4cde-8f01-23456789abcd_{SECRET}");
        let auth = Authenticator::new(
            Arc::new(InMemoryStore::default()),
            Arc::new(InMemoryStore::default()),
            Arc::new(PrincipalCache::new(8)),
            b"pepper".to_vec(),
            Arc::new(RateLimiter::new(4, Duration::from_mins(1), 100)),
        );
        let sink = crate::logging::capture::install();

        let decision = auth.authenticate_bearer(&credential).await;

        std::assert_matches!(decision, AuthDecision::Deny);
        let recorded = sink.lines();
        assert!(
            recorded
                .iter()
                .any(|line| line.contains("op=http.auth.rejected")),
            "the refusal must be recorded: {recorded:?}"
        );
        assert!(
            !recorded.iter().any(|line| line.contains(SECRET)),
            "the raw credential must never be logged: {recorded:?}"
        );
    }

    #[tokio::test]
    async fn rate_limiter_caps_then_allows_after_window() {
        let limiter = RateLimiter::new(4, Duration::from_millis(50), 2);
        assert!(limiter.allow("ak_1"));
        assert!(limiter.allow("ak_1"));
        assert!(!limiter.allow("ak_1"));
        tokio::time::sleep(Duration::from_millis(60)).await;
        assert!(limiter.allow("ak_1"));
    }

    #[tokio::test]
    async fn rate_limiter_keys_are_independent() {
        let limiter = RateLimiter::new(4, Duration::from_mins(1), 1);
        assert!(limiter.allow("ak_1"));
        assert!(!limiter.allow("ak_1"));
        assert!(limiter.allow("ak_2"));
    }

    /// A credential that is not shaped like an API key is `NotApplicable`, not
    /// `Deny`: the caller may still accept it as an OAuth access token, and
    /// logging it here would count every successful OAuth request as a refusal.
    #[tokio::test]
    async fn unparseable_header_is_not_an_api_key() {
        let stores =
            crate::http::registry::RegistryStores::from_backend(Arc::new(InMemoryStore::default()));
        let auth = Authenticator::new(
            stores.accounts(),
            stores.api_keys(),
            Arc::new(PrincipalCache::new(8)),
            b"p".to_vec(),
            Arc::new(RateLimiter::new(4, Duration::from_mins(1), 100)),
        );
        let d = auth.authenticate_bearer("not-a-key").await;
        std::assert_matches!(d, AuthDecision::NotApplicable);
    }

    #[tokio::test]
    async fn valid_bearer_returns_allow() {
        // Build a credential whose key_id matches a key the store
        // knows about, and whose secret verifies against the
        // stored verifier.
        let store = Arc::new(InMemoryStore::default());
        let pepper = b"pepper";
        let secret = b"Ab3defghij0123456789Ab3defghij0123456789";
        let k = ApiKey {
            id: "ak_01234567-89ab-4cde-8f01-23456789abcd".into(),
            account_id: "acct_1".into(),
            name: "k1".into(),
            verifier: KeyedVerifier::compute(pepper, secret),
            status: ApiKeyStatus::Active,
            created_at: Utc::now(),
            expires_at: None,
            last_used_at: None,
            version: 1,
            grants: vec!["memory:read".into(), "memory:write".into()],
        };
        let stores = crate::http::registry::RegistryStores::from_backend(store.clone());
        stores
            .accounts()
            .write_account(&active_account("acct_1", "ten_1"))
            .await
            .unwrap();
        stores.api_keys().write_api_key(&k).await.unwrap();
        let auth = Authenticator::new(
            stores.accounts(),
            stores.api_keys(),
            Arc::new(PrincipalCache::new(8)),
            pepper.to_vec(),
            Arc::new(RateLimiter::new(4, Duration::from_mins(1), 100)),
        );
        let raw = format!(
            "mem_sk_ak_01234567-89ab-4cde-8f01-23456789abcd_{}",
            str::from_utf8(secret).unwrap()
        );
        let d = auth.authenticate_bearer(&raw).await;
        match d {
            AuthDecision::Allow(AuthenticatedPrincipal::ApiKey { account, .. }) => {
                assert_eq!(account.id, "acct_1");
            }
            other => panic!("expected Allow(ApiKey), got {other:?}"),
            #[allow(unreachable_patterns)]
            _ => panic!("unreachable"),
        }
    }

    #[tokio::test]
    async fn wrong_secret_returns_deny() {
        let store = Arc::new(InMemoryStore::default());
        let pepper = b"pepper";
        let real_secret = b"Ab3defghij0123456789Ab3defghij0123456789";
        let wrong_secret = b"Bb3defghij0123456789Ab3defghij0123456789";
        let k = ApiKey {
            id: "ak_01234567-89ab-4cde-8f01-23456789abcd".into(),
            account_id: "acct_1".into(),
            name: "k1".into(),
            verifier: KeyedVerifier::compute(pepper, real_secret),
            status: ApiKeyStatus::Active,
            created_at: Utc::now(),
            expires_at: None,
            last_used_at: None,
            version: 1,
            grants: vec!["memory:read".into(), "memory:write".into()],
        };
        let stores = crate::http::registry::RegistryStores::from_backend(store.clone());
        stores
            .accounts()
            .write_account(&active_account("acct_1", "ten_1"))
            .await
            .unwrap();
        stores.api_keys().write_api_key(&k).await.unwrap();
        let auth = Authenticator::new(
            stores.accounts(),
            stores.api_keys(),
            Arc::new(PrincipalCache::new(8)),
            pepper.to_vec(),
            Arc::new(RateLimiter::new(4, Duration::from_mins(1), 100)),
        );
        let raw = format!(
            "mem_sk_ak_01234567-89ab-4cde-8f01-23456789abcd_{}",
            str::from_utf8(wrong_secret).unwrap()
        );
        let d = auth.authenticate_bearer(&raw).await;
        std::assert_matches!(d, AuthDecision::Deny);
    }

    /// A warm cache entry is only a hint: the key row's owner is re-read on
    /// every hit, so an entry that names a different Account than the key
    /// now belongs to cannot authorize that Account.
    #[tokio::test]
    async fn cache_hit_with_a_mismatched_owner_is_denied() {
        let store = Arc::new(InMemoryStore::default());
        let stores = crate::http::registry::RegistryStores::from_backend(store.clone());
        let pepper = b"pepper";
        let secret = b"Ab3defghij0123456789Ab3defghij0123456789";
        let verifier = KeyedVerifier::compute(pepper, secret);
        let key_id = "ak_01234567-89ab-4cde-8f01-23456789abcd";
        stores
            .api_keys()
            .write_api_key(&ApiKey {
                id: key_id.into(),
                account_id: "acct_owner".into(),
                name: "k1".into(),
                verifier: verifier.clone(),
                status: ApiKeyStatus::Active,
                created_at: Utc::now(),
                expires_at: None,
                last_used_at: None,
                version: 1,
                grants: vec!["memory:read".into(), "memory:write".into()],
            })
            .await
            .unwrap();
        stores
            .accounts()
            .write_account(&active_account("acct_owner", "ten_1"))
            .await
            .unwrap();
        stores
            .accounts()
            .write_account(&active_account("acct_other", "ten_2"))
            .await
            .unwrap();
        let cache = Arc::new(PrincipalCache::new(8));
        let auth = Authenticator::new(
            stores.accounts(),
            stores.api_keys(),
            cache.clone(),
            pepper.to_vec(),
            Arc::new(RateLimiter::new(4, Duration::from_mins(1), 100)),
        );
        let raw = format!("mem_sk_{key_id}_{}", str::from_utf8(secret).unwrap());

        // Seed the cache with the wrong Account for this key id so only the
        // ownership rule can reject the otherwise valid credential.
        cache.put_positive(
            key_id.to_string(),
            Arc::new(active_account("acct_other", "ten_2")),
        );
        std::assert_matches!(
            auth.authenticate_bearer(&raw).await,
            AuthDecision::Deny,
            "a cache entry naming the wrong owner must not authorize"
        );

        // The same warm cache with the correct owner still authorizes.
        cache.invalidate(key_id);
        cache.put_positive(
            key_id.to_string(),
            Arc::new(active_account("acct_owner", "ten_1")),
        );
        match auth.authenticate_bearer(&raw).await {
            AuthDecision::Allow(AuthenticatedPrincipal::ApiKey { account, .. }) => {
                assert_eq!(account.id, "acct_owner");
            }
            other => panic!("expected Allow(ApiKey), got {other:?}"),
        }
    }
}
