//! Principal resolution.
//!
//! Provides the request-scoped `AuthenticatedPrincipal` and the
//! parser/verifier pieces needed by the auth pipeline: the cache,
//! the account→tenant resolver, and the auth middleware that turns
//! a header into a principal.

pub mod api_keys;
pub mod auth;
pub mod cache;

use std::sync::Arc;

use crate::http::registry::models::Account;

/// Binds a long-lived operation to the verifier that authenticated it.
/// The verifier is never rendered in diagnostics.
#[derive(Clone)]
pub struct KeyVerifierBinding([u8; 32]);

impl From<&crate::http::registry::models::KeyedVerifier> for KeyVerifierBinding {
    fn from(verifier: &crate::http::registry::models::KeyedVerifier) -> Self {
        Self(verifier.0)
    }
}

impl KeyVerifierBinding {
    fn digest(&self, grants: &[String]) -> String {
        use sha2::Digest;
        let mut digest = sha2::Sha256::new();
        digest.update(self.0);
        for grant in grants {
            digest.update((grant.len() as u64).to_be_bytes());
            digest.update(grant.as_bytes());
        }
        hex::encode(digest.finalize())
    }
}

impl std::fmt::Debug for KeyVerifierBinding {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("[REDACTED]")
    }
}

#[cfg(feature = "control-plane")]
pub(crate) use crate::models::registry::{
    MEMORY_READ_SCOPE, MEMORY_RETRACT_SCOPE, MEMORY_SCOPES, MEMORY_WRITE_SCOPE,
};

/// The request-scoped authenticated identity. Every namespace
/// decision derives from this value — never from MCP arguments,
/// URL paths, or claims.
#[derive(Clone, Debug)]
pub enum AuthenticatedPrincipal {
    ApiKey {
        account: Arc<Account>,
        key_id: String,
        grants: Vec<String>,
        verifier_binding: KeyVerifierBinding,
    },
    #[cfg(feature = "control-plane")]
    Oidc {
        account: Arc<Account>,
        issuer: String,
        /// Verified raw claim retained only in transient request memory.
        subject: String,
        /// Space-delimited permissions from the validated access token.
        scope: String,
        /// Expiry of the validated bearer token, as Unix seconds.
        expires_at: u64,
    },
}

impl AuthenticatedPrincipal {
    /// Stable across replicas, distinct across keys and linked OIDC identities.
    /// No bearer material or raw subject is retained in tenant task records.
    pub(crate) fn memory_actor(
        &self,
        identity_index: &[u8; 32],
    ) -> Result<String, crate::MemoryError> {
        use sha2::{Digest, Sha256};
        let credential = match self {
            Self::ApiKey { key_id, .. } => key_id.clone(),
            #[cfg(feature = "control-plane")]
            Self::Oidc {
                issuer, subject, ..
            } => hex::encode(crate::control::oidc::identity_subject_verifier(
                identity_index,
                issuer,
                subject,
            )?),
        };
        let mut digest = Sha256::new();
        for field in [
            self.account().tenant_id.as_str(),
            self.account_id(),
            self.credential_kind(),
            &credential,
        ] {
            digest.update((field.len() as u64).to_be_bytes());
            digest.update(field.as_bytes());
        }
        Ok(hex::encode(digest.finalize()))
    }

    pub(crate) fn permits(&self, required: &str) -> bool {
        match self {
            #[cfg(feature = "control-plane")]
            Self::Oidc { scope, .. } => scope
                .split_ascii_whitespace()
                .any(|grant| grant == required),
            Self::ApiKey { grants, .. } => grants.iter().any(|grant| grant == required),
        }
    }

    pub fn account_id(&self) -> &str {
        match self {
            Self::ApiKey { account, .. } => &account.id,
            #[cfg(feature = "control-plane")]
            Self::Oidc { account, .. } => &account.id,
        }
    }

    pub fn account(&self) -> &Arc<Account> {
        match self {
            Self::ApiKey { account, .. } => account,
            #[cfg(feature = "control-plane")]
            Self::Oidc { account, .. } => account,
        }
    }

    pub fn credential_kind(&self) -> &'static str {
        match self {
            Self::ApiKey { .. } => "api_key",
            #[cfg(feature = "control-plane")]
            Self::Oidc { .. } => "oidc",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::registry::models::{Account, AccountStatus};

    /// An account with a fixed id, so principal projections are comparable.
    fn account(id: &str) -> Arc<Account> {
        Arc::new(Account {
            id: id.to_string(),
            status: AccountStatus::Active,
            tenant_id: "ten-1".to_string(),
            created_at: chrono::Utc::now(),
            display_name: None,
        })
    }

    /// An API-key principal over `id`.
    fn api_key_principal(id: &str) -> AuthenticatedPrincipal {
        AuthenticatedPrincipal::ApiKey {
            account: account(id),
            key_id: "key-1".to_string(),
            verifier_binding: KeyVerifierBinding::from(&crate::models::registry::KeyedVerifier(
                [0; 32],
            )),
            grants: Vec::new(),
        }
    }

    #[test]
    fn principal_debug_does_not_expose_the_verifier() {
        let principal = api_key_principal("acc-1");
        let debug = format!("{principal:?}");
        assert!(debug.contains("[REDACTED]"));
        assert!(!debug.contains("[0, 0, 0, 0"));
    }

    #[test]
    fn an_api_key_principal_reports_its_account_id() {
        let principal = api_key_principal("acc-1");

        assert_eq!(principal.account_id(), "acc-1");
    }

    #[test]
    fn an_api_key_principal_reports_the_api_key_credential_kind() {
        let observed = api_key_principal("acc-1").credential_kind();

        assert_eq!(observed, "api_key");
    }

    #[test]
    fn an_api_key_principal_exposes_its_account() {
        let observed = api_key_principal("acc-1").account().id.clone();

        assert_eq!(observed, "acc-1");
    }

    #[test]
    fn a_cloned_principal_keeps_the_same_account_id() {
        let cloned = api_key_principal("acc-1").clone();

        assert_eq!(cloned.account_id(), "acc-1");
    }

    #[cfg(feature = "control-plane")]
    #[test]
    fn an_oidc_principal_reports_its_account_id() {
        let principal = AuthenticatedPrincipal::Oidc {
            account: account("acc-2"),
            issuer: "https://issuer.example".to_string(),
            subject: "sub-1".to_string(),
            scope: "memory:read".to_string(),
            expires_at: 4_102_444_800,
        };

        assert_eq!(principal.account_id(), "acc-2");
    }

    #[cfg(feature = "control-plane")]
    #[test]
    fn an_oidc_principal_reports_the_oidc_credential_kind() {
        let principal = AuthenticatedPrincipal::Oidc {
            account: account("acc-2"),
            issuer: "https://issuer.example".to_string(),
            subject: "sub-1".to_string(),
            scope: "memory:read".to_string(),
            expires_at: 4_102_444_800,
        };

        assert_eq!(principal.credential_kind(), "oidc");
    }

    #[cfg(feature = "control-plane")]
    #[test]
    fn the_two_credential_kinds_are_distinguishable() {
        let api_key = api_key_principal("acc-1").credential_kind();
        let oidc = AuthenticatedPrincipal::Oidc {
            account: account("acc-2"),
            issuer: "https://issuer.example".to_string(),
            subject: "sub-1".to_string(),
            scope: "memory:read".to_string(),
            expires_at: 4_102_444_800,
        }
        .credential_kind();

        assert_ne!(api_key, oidc, "log context must tell the two apart");
    }

    #[cfg(feature = "control-plane")]
    #[test]
    fn an_oidc_principal_exposes_its_account() {
        let principal = AuthenticatedPrincipal::Oidc {
            account: account("acc-2"),
            issuer: "https://issuer.example".to_string(),
            subject: "sub-1".to_string(),
            scope: "memory:read".to_string(),
            expires_at: 4_102_444_800,
        };

        assert_eq!(principal.account().id.clone(), "acc-2");
    }
}
