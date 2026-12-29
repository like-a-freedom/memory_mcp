//! Control-namespace storage trait.
//!
//! The trait surface ships the abstract API the control plane and
//! the provisioning worker depend on. Two implementations are
//! available:
//!
//! - `SurrealRegistryStore` is the production adapter; it issues
//!   SurrealQL against the privileged control namespace. The
//!   schema lives in `migrations.rs` and is applied through
//!   `SurrealTenantMigrations`.
//! - `InMemoryStore` is the test backend, gated on
//!   `test-fixtures`. Production startup never selects it; the
//!   `memory_mcp_http` composition root builds
//!   `SurrealRegistryStore` from validated environment
//!   configuration.
//!
//! Required methods (every capability) have no default body; the
//! four atomic operations (`create_account_bundle`,
//! `begin_account_deletion`, `begin_operator_deletion`,
//! `finalize_account_deletion`) remain single methods so the
//! application layer cannot reconstruct multi-row writes as
//! sequences.

use chrono::{DateTime, Utc};

#[cfg(feature = "control-plane")]
use super::models::BrowserPolicyFence;
use super::models::*;
use crate::error::MemoryError;
#[cfg(feature = "control-plane")]
use crate::http::config::BrowserAuthMethod;
#[cfg(feature = "control-plane")]
use crate::service::local_admin::contracts::LocalKeyFingerprints;

/// Compact view of the lease fields the registry uses for
/// fenced CAS predicates. The `&str` borrows let callers pass
/// `&ProvisioningLease` without copying; the struct stays
/// `Copy` so the trait method can take it by value.
#[derive(Debug, Clone, Copy)]
pub struct LeaseFence<'a> {
    pub owner_id: &'a str,
    pub lease_id: &'a str,
    pub fencing_generation: u64,
}

impl<'a> LeaseFence<'a> {
    pub fn from_lease(lease: &'a crate::http::leases::ProvisioningLease) -> Self {
        Self {
            owner_id: &lease.owner_id,
            lease_id: &lease.lease_id,
            fencing_generation: lease.fencing_generation,
        }
    }
}

// ─── ensure_namespace ─────────────────────────────────────

/// Idempotent DDL: create the namespace and database if they
/// do not exist. Operates on a privileged `Surreal<C>` handle
/// held by the provisioning worker; never callable from an
/// ordinary tenant-bound credential.
pub async fn ensure_namespace<C>(
    privileged: &surrealdb::Surreal<C>,
    namespace: &str,
    database: &str,
) -> Result<(), MemoryError>
where
    C: surrealdb::Connection,
{
    if !is_safe_identifier(namespace) || !is_safe_identifier(database) {
        return Err(MemoryError::Validation(
            "namespace/database name must be server-generated tns_/db identifier".into(),
        ));
    }
    privileged
        .query(format!("DEFINE NAMESPACE IF NOT EXISTS `{namespace}`;"))
        .await
        .map_err(|err| MemoryError::Storage(format!("define namespace failed: {err}")))?;
    let bound = privileged.clone();
    bound
        .use_ns(namespace)
        .use_db(database)
        .await
        .map_err(|err| MemoryError::Storage(format!("bind for define database failed: {err}")))?;
    bound
        .query(format!("DEFINE DATABASE IF NOT EXISTS `{database}`;"))
        .await
        .map_err(|err| MemoryError::Storage(format!("define database failed: {err}")))?;
    Ok(())
}

/// Server-generated identifiers only: ascii alphanumerics and
/// underscore. Backtick-quoting alone prevents SQL injection,
/// but rejecting non-conforming names here is a defense in
/// depth.
pub fn is_safe_identifier(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Abstract control store. Backed by a privileged SurrealDB
/// credential in production; the `InMemoryStore` test backend is
/// the only non-test impl.
///
/// Methods are named after the records they touch; the SQL
/// implementation does not use the `DbClient` trait because the
/// `DbClient` trait is per-namespace and the registry is
/// multi-record across many tables.
/// Account rows, plus the cross-owner bundle writes that must commit the account, its tenant and its first identity in one transaction (`create_account_bundle`, `create_oidc_account_bundle`), and the account-side half of an account deletion.
#[async_trait::async_trait]
pub trait AccountStore: Send + Sync + 'static {
    async fn find_account_by_id(&self, account_id: &str) -> Result<Option<Account>, MemoryError>;

    /// `subject_verifier` is a keyed blind index; raw OIDC `sub`
    /// is never persisted.
    async fn find_account_by_identity(
        &self,
        issuer: &str,
        subject_verifier: &SubjectVerifier,
    ) -> Result<Option<Account>, MemoryError>;

    async fn write_account(&self, account: &Account) -> Result<(), MemoryError>;

    /// Transition an Account's status from `from` to `to`. The
    /// transition is conditional on the current status; a
    /// stale read returns `Conflict`.
    async fn transition_account_state(
        &self,
        account_id: &str,
        from: AccountStatus,
        to: AccountStatus,
    ) -> Result<(), MemoryError>;

    /// Atomically insert the Account, Tenant, and (optional)
    /// ExternalIdentity records that constitute a new tenant
    /// bundle. The implementation must enforce that the
    /// Account is unique, that the Tenant belongs to the
    /// Account, and that the identity tuple is unique when
    /// provided. `identity = None` is only valid for an
    /// operator-created invite account that will be linked
    /// through the authenticated linking flow.
    async fn create_account_bundle(
        &self,
        account: &Account,
        tenant: &Tenant,
        identity: Option<&ExternalIdentity>,
    ) -> Result<(), MemoryError>;

    /// Atomically create the account, tenant, and external identity under a
    /// matching browser auth policy fence. The policy mode/epoch are checked
    /// before any record is written.
    #[cfg(feature = "control-plane")]
    async fn create_oidc_account_bundle(
        &self,
        policy: &BrowserPolicyFence,
        account: &Account,
        tenant: &Tenant,
        identity: &ExternalIdentity,
    ) -> Result<(), MemoryError>;

    /// Atomically consume a valid deletion challenge, fence the account and
    /// tenant into their deleting states, revoke all API keys, and append the
    /// immutable deletion-start audit event. Control-plane sessions are
    /// deliberately retained; their account-status check denies them.
    #[cfg(feature = "control-plane")]
    async fn begin_account_deletion(
        &self,
        verifier: &str,
        account_id: &str,
        session_id: &str,
        now: DateTime<Utc>,
    ) -> Result<(), MemoryError>;
}

/// `external_identity` rows and their paired audit rows. The three mutations take an `IdentityAudit` so the audit cannot commit separately from the change it records.
#[async_trait::async_trait]
pub trait IdentityStore: Send + Sync + 'static {
    /// List all external identities linked to `account_id`.
    /// Returns an empty Vec when the account has no linked
    /// identities (an invite account created without an
    /// identity has zero rows).
    async fn find_external_identities(
        &self,
        account_id: &str,
    ) -> Result<Vec<ExternalIdentity>, MemoryError>;

    /// Add an external identity to an account. Implementations
    /// must enforce that the (issuer, subject_verifier) tuple
    /// is unique and that the account exists, and must append the
    /// `identity_linked` audit row in the same transaction (ADR-0057),
    /// which is why `audit` is required rather than optional.
    async fn link_external_identity(
        &self,
        identity: &ExternalIdentity,
        audit: &IdentityAudit,
    ) -> Result<(), MemoryError>;

    /// Remove a linked identity by id, appending the `identity_unlinked`
    /// audit row in the same transaction.
    ///
    /// Refuses to remove an Account's last remaining identity (ADR-0057). The
    /// rule is enforced by the store rather than by the caller so that two
    /// concurrent removals cannot both observe two identities and both delete
    /// one.
    async fn unlink_external_identity(
        &self,
        account_id: &str,
        identity_id: &str,
        audit: &IdentityAudit,
    ) -> Result<(), MemoryError>;

    /// Replace an Account's single linked identity with a newly attested one
    /// (identity-invitation remediation, ADR-0057). The removal and the
    /// addition share one guarded change with both audit rows, so the Account
    /// never has zero identities. Refuses unless the Account holds exactly one
    /// identity; a replay of the same `(issuer, subject_verifier)` tuple is a
    /// no-op; a tuple held by another Account is a `Conflict`.
    async fn replace_external_identity(
        &self,
        new_identity: &ExternalIdentity,
        audit: &IdentityAudit,
    ) -> Result<(), MemoryError>;
}

/// `tenant` rows, the fenced state transitions, and the tenant-side half of a deletion pass.
#[async_trait::async_trait]
pub trait TenantStore: Send + Sync + 'static {
    async fn find_tenant_by_account(&self, account_id: &str)
    -> Result<Option<Tenant>, MemoryError>;

    async fn find_tenant_by_id(&self, tenant_id: &str) -> Result<Option<Tenant>, MemoryError>;

    async fn write_tenant(&self, tenant: &Tenant) -> Result<(), MemoryError>;

    /// CAS-update the tenant's status. The predicate is
    /// `version = $expected_version AND status = $from`. Returns
    /// the new version on success, `MemoryError::Conflict` on
    /// stale read.
    async fn update_tenant_state(
        &self,
        tenant_id: &str,
        expected_version: u64,
        from: TenantStatus,
        to: TenantStatus,
    ) -> Result<u64, MemoryError>;

    /// Fenced CAS-update the tenant's status. The predicate
    /// adds `provisioning_lease.owner_id = $owner_id AND
    /// provisioning_lease.lease_id = $lease_id AND
    /// provisioning_lease.fencing_generation = $generation`
    /// to the unfenced CAS, so a stale worker cannot advance
    /// a tenant whose lease has been reassigned.
    async fn update_tenant_state_fenced(
        &self,
        tenant_id: &str,
        expected_version: u64,
        from: TenantStatus,
        to: TenantStatus,
        lease: &LeaseFence<'_>,
    ) -> Result<u64, MemoryError>;

    /// Fenced CAS-update of the schema version. Predicate is
    /// `(version, status, owner, lease, generation)`. Returns
    /// the new version on success.
    async fn update_tenant_schema_version_fenced(
        &self,
        tenant_id: &str,
        expected_version: u64,
        new_schema_version: u32,
        lease_owner_id: &str,
        lease_id: &str,
        fencing_generation: u64,
    ) -> Result<u64, MemoryError>;

    /// Compare-and-set the schema version for a tenant that remains ready.
    /// A lifecycle transition increments `version`, so an upgrade racing with
    /// deletion cannot advance a tombstoned tenant after its schema work ends.
    async fn update_ready_tenant_schema_version(
        &self,
        tenant_id: &str,
        expected_version: u64,
        expected_schema_version: u32,
        new_schema_version: u32,
    ) -> Result<u64, MemoryError>;

    /// Return a bounded page of every durable Tenant binding for reconciliation.
    async fn list_tenants(
        &self,
        limit: usize,
    ) -> Result<Vec<crate::http::registry::models::Tenant>, MemoryError>;

    /// List tenants currently in `Ready` state, paginated by
    /// an opaque cursor (the tenant id of the last item in the
    /// previous page, or `None` for the first page).
    async fn list_ready_tenants(
        &self,
        cursor: Option<&str>,
        limit: usize,
    ) -> Result<Vec<crate::http::registry::models::Tenant>, MemoryError>;

    /// Whether any deletion is unfinished, including work with a live lease.
    #[cfg(feature = "control-plane")]
    async fn has_pending_deletions(&self) -> Result<bool, MemoryError>;

    /// Whether an unfinished deletion has exceeded the recovery window without a live lease.
    #[cfg(feature = "control-plane")]
    async fn has_stalled_deletions(
        &self,
        now: chrono::DateTime<chrono::Utc>,
        cutoff: chrono::DateTime<chrono::Utc>,
    ) -> Result<bool, MemoryError>;

    /// List tenants currently in `Deleting` state that are
    /// eligible for the deletion worker.
    async fn list_deleting_tenants(
        &self,
        limit: usize,
        now: chrono::DateTime<chrono::Utc>,
    ) -> Result<Vec<crate::http::registry::models::Tenant>, MemoryError>;

    /// Start operator-initiated deletion without a user confirmation token.
    /// The same control-plane revocation and tombstone invariants apply.
    #[cfg(feature = "control-plane")]
    async fn begin_operator_deletion(
        &self,
        tenant_id: &str,
        actor: &str,
        now: DateTime<Utc>,
    ) -> Result<(), MemoryError>;

    /// Fenced, idempotent completion of a deletion pass. The account and
    /// tenant tombstones remain durable; only the tenant-local worker removes
    /// expired ephemeral rows before this method is called.
    #[cfg(feature = "control-plane")]
    async fn finalize_account_deletion(
        &self,
        tenant_id: &str,
        lease_owner_id: &str,
        lease_id: &str,
        fencing_generation: u64,
        completed_at: DateTime<Utc>,
    ) -> Result<(), MemoryError>;
}

/// `api_key` rows and the limit-enforcing issuance write.
#[async_trait::async_trait]
pub trait ApiKeyStore: Send + Sync + 'static {
    async fn find_api_key(&self, key_id: &str) -> Result<Option<ApiKey>, MemoryError>;

    #[cfg(any(test, feature = "test-fixtures"))]
    async fn write_api_key(&self, key: &ApiKey) -> Result<(), MemoryError>;

    async fn list_api_keys(&self, account_id: &str) -> Result<Vec<ApiKeyMeta>, MemoryError>;

    async fn update_grants(
        &self,
        account_id: &str,
        key_id: &str,
        version: u64,
        grants: &[String],
    ) -> Result<(), MemoryError>;

    async fn revoke_api_key(&self, account_id: &str, key_id: &str) -> Result<(), MemoryError>;

    async fn touch_api_key(&self, key_id: &str, used_at: DateTime<Utc>) -> Result<(), MemoryError>;

    /// Create an API key only when the account has fewer than
    /// `max_active` currently-active keys. Atomic.
    async fn create_api_key_if_below_limit(
        &self,
        key: &ApiKey,
        max_active: u32,
    ) -> Result<(), MemoryError>;

    /// Revoke every active key for an account; returns the
    /// number of keys revoked.
    async fn revoke_all_api_keys(&self, account_id: &str) -> Result<u64, MemoryError>;
}

/// `tenant_task` provisioning work: leases, heartbeats, the due queue and the event log.
#[async_trait::async_trait]
pub trait ProvisioningStore: Send + Sync + 'static {
    /// Claim a provisioning lease for `tenant_id`. The
    /// implementation is responsible for fencing: if a prior
    /// lease is still active under a different owner the
    /// scheduler extends the generation and returns the new
    /// lease. Returns `None` if the tenant is already in a
    /// terminal state.
    async fn claim_provisioning(
        &self,
        tenant_id: &str,
        owner_id: &str,
        lease_id: &str,
        lease_ttl_secs: i64,
    ) -> Result<Option<crate::http::leases::ProvisioningLease>, MemoryError>;

    /// Release a previously-claimed lease. CAS-clears the
    /// `provisioning_lease` field; only succeeds when the
    /// stored owner/lease/gen match the caller's.
    async fn release_provisioning_lease(
        &self,
        tenant_id: &str,
        lease_owner_id: &str,
        lease_id: &str,
        fencing_generation: u64,
    ) -> Result<(), MemoryError>;

    /// Heartbeat an active lease: extend `expires_at` and
    /// bump `heartbeat_at` if `(owner_id, lease_id,
    /// fencing_generation)` matches the stored row. Returns
    /// `Err(Conflict)` on a stale or missing lease.
    async fn heartbeat_provisioning(
        &self,
        tenant_id: &str,
        owner_id: &str,
        lease_id: &str,
        fencing_generation: u64,
        heartbeat_at: chrono::DateTime<chrono::Utc>,
        expires_at: chrono::DateTime<chrono::Utc>,
    ) -> Result<(), MemoryError>;

    /// List tenants that are due for (re)provisioning. A
    /// tenant is due when it is in `Reserved`, `Migrating`,
    /// or `Suspended` AND its stored lease (if any) is
    /// expired. Limit caps the page size; the scheduler
    /// walks pages until the result is empty.
    async fn list_due_provisioning(
        &self,
        limit: usize,
        now: chrono::DateTime<chrono::Utc>,
    ) -> Result<Vec<crate::http::registry::models::Tenant>, MemoryError>;

    /// Append a provisioning event (durable seam consumed by the
    /// scheduler; written by `enqueue_provisioning`).
    async fn append_provisioning_event(
        &self,
        tenant_id: &str,
        stage: &str,
    ) -> Result<(), MemoryError>;
}

/// Plan and usage rows for the local profile.
#[async_trait::async_trait]
pub trait UsageStore: Send + Sync + 'static {
    /// Load the named Plan version. The durable default is the
    /// `Plan::default()` if no rows exist.
    async fn load_plan(&self, version: u32) -> Result<Plan, MemoryError>;

    /// Create the version-1 signup plan when it is absent. Existing durable
    /// plan rows are authoritative and must not be overwritten at startup.
    async fn ensure_plan(&self, plan: &Plan) -> Result<(), MemoryError>;

    /// Load the durable usage snapshot for a tenant. Returns
    /// an empty `UsageSnapshot` when no row exists.
    async fn load_usage(
        &self,
        tenant_id: &str,
    ) -> Result<crate::operations::quota::UsageCounter, MemoryError>;

    /// Reserve ingest usage against the tenant's plan. Returns
    /// `Allow`/`Deny` and atomically increments the counter
    /// when allowed.
    async fn reserve_ingest_usage(
        &self,
        tenant_id: &str,
        source_bytes: u64,
        episodes: u64,
        plan: &crate::operations::quota::QuotaPlan,
        now: chrono::DateTime<chrono::Utc>,
    ) -> Result<crate::operations::quota::QuotaDecision, MemoryError>;

    /// Repair cumulative counters only if the observed admission window and count still match.
    async fn reconcile_usage(
        &self,
        tenant_id: &str,
        expected: crate::operations::quota::UsageCounter,
    ) -> Result<(), MemoryError>;

    /// Create the named local plan when absent; if present, verify every
    /// limit field matches and fail with `'plan_limit_mismatch'` otherwise.
    /// Returns the durable plan.
    async fn ensure_local_plan(&self, plan: &Plan) -> Result<Plan, MemoryError>;
}

/// `control_plane_session`, `oidc_request` and deletion-challenge rows.
#[async_trait::async_trait]
pub trait SessionStore: Send + Sync + 'static {
    /// Store a control-plane session under the current OIDC policy epoch.
    #[cfg(feature = "control-plane")]
    async fn store_session(
        &self,
        policy: &BrowserPolicyFence,
        session: &crate::control::session::ControlPlaneSession,
    ) -> Result<(), MemoryError>;

    /// Find a session by keyed cookie hash. Excludes expired
    /// (idle/absolute) sessions and sessions from a different policy
    /// epoch (a missing or stale `browser_policy_epoch` never resolves).
    #[cfg(feature = "control-plane")]
    async fn find_session(
        &self,
        policy: &BrowserPolicyFence,
        cookie_hash: &str,
    ) -> Result<Option<crate::control::session::ControlPlaneSession>, MemoryError>;

    /// Refresh a session's idle deadline. The cookie hash binds the
    /// presented session and the idle expiry is computed from database
    /// time; the row is never recreated when missing or expired.
    #[cfg(feature = "control-plane")]
    async fn touch_session(
        &self,
        policy: &BrowserPolicyFence,
        session_id: &str,
        cookie_hash: &str,
    ) -> Result<(), MemoryError>;

    /// Delete one browser session by its keyed cookie hash under the
    /// current OIDC policy epoch.
    #[cfg(feature = "control-plane")]
    async fn delete_session(
        &self,
        policy: &BrowserPolicyFence,
        cookie_hash: &str,
    ) -> Result<(), MemoryError>;

    /// Store OIDC request sealed payload with explicit expiry
    /// and AEAD nonce. `policy` is the durable OIDC fence; the write is
    /// rejected unless the singleton mode is OIDC and the epoch matches.
    #[cfg(feature = "control-plane")]
    async fn store_oidc_request(
        &self,
        policy: &BrowserPolicyFence,
        state_hash: &str,
        sealed_payload: &[u8],
        aead_nonce: &[u8; 12],
    ) -> Result<(), MemoryError>;

    /// Atomically consume an OIDC request by state hash.
    /// Returns `None` if the state was already consumed or expired.
    /// Guarded by the OIDC policy mode/epoch.
    #[cfg(feature = "control-plane")]
    async fn take_oidc_request(
        &self,
        policy: &BrowserPolicyFence,
        state_hash: &str,
    ) -> Result<Option<(Vec<u8>, [u8; 12])>, MemoryError>;

    /// Persist a one-use deletion challenge keyed by a
    /// verifier; the raw token is never stored.
    #[cfg(feature = "control-plane")]
    async fn create_deletion_challenge(
        &self,
        challenge: &crate::http::registry::models::DeletionChallengeRecord,
    ) -> Result<(), MemoryError>;

    /// Atomically consume a deletion challenge by verifier,
    /// ensuring the same Account + session tuple match.
    /// Returns `Conflict` when the challenge is missing,
    /// expired, or already consumed.
    #[cfg(feature = "control-plane")]
    async fn consume_deletion_challenge(
        &self,
        verifier: &str,
        account_id: &str,
        session_id: &str,
        now: chrono::DateTime<chrono::Utc>,
    ) -> Result<(), MemoryError>;
}

/// The durable browser-auth policy fence (ADR-0057).
#[async_trait::async_trait]
pub trait BrowserPolicyStore: Send + Sync + 'static {
    /// Reconcile the durable browser-auth policy with the configured method
    /// set and return the resulting fence (ADR-0057).
    ///
    /// This is the single writer of `browser_auth_policy`. Creating the
    /// singleton is the only write an empty registry needs; reconciling an
    /// existing row is the *union* of what it holds and `desired`, because a
    /// row holding a method that `desired` omits is refused with
    /// [`MemoryError::Conflict`] rather than narrowed. Narrowing is the
    /// guarded removal operation, not a startup reconciliation.
    ///
    /// `local` carries the `local` method's key fingerprints and is `Some`
    /// exactly when `desired` enables `local`: a row that already enables it
    /// has its fingerprints verified, and adding it writes them.
    ///
    /// The stored set is written in canonical order
    /// ([`BrowserAuthMethod::canonical_set`]) so the row is one value however
    /// the caller enumerated the methods.
    #[cfg(feature = "control-plane")]
    async fn reconcile_browser_policy(
        &self,
        desired: &[BrowserAuthMethod],
        local: Option<LocalKeyFingerprints>,
    ) -> Result<BrowserPolicyFence, MemoryError>;

    /// Remove one method from the durable browser-auth policy and return the
    /// resulting fence (ADR-0057).
    ///
    /// This is the guarded removal operation, and the only path that can narrow
    /// the durable set: [`BrowserPolicyStore::reconcile_browser_policy`] adds methods
    /// and refuses to drop one, so a deployment reaches "SSO only" by calling
    /// this explicitly, never by editing the environment.
    ///
    /// The set left behind is the stored set minus `method`, computed here so a
    /// caller cannot name a result that disagrees with the row. It is refused
    /// when `method` is not enabled, and when removing it would leave no browser
    /// method at all — a control plane that authenticates nobody is not a
    /// deployment anyone can administer.
    ///
    /// The epoch advances, so every browser session of either method stops
    /// resolving: a change to the deployment's authentication surface is not
    /// something a session is kept across. An operator-action audit row naming
    /// the method is written in the same transaction.
    #[cfg(feature = "control-plane")]
    async fn remove_browser_auth_method(
        &self,
        method: BrowserAuthMethod,
    ) -> Result<BrowserPolicyFence, MemoryError>;
}

/// Liveness of the registry's backing store.
///
/// Deliberately not one of the table-owner traits above: a readiness probe
/// asks whether the connection answers, not whether any particular table can
/// be read. It was once `ping` on an omnibus registry trait, which forced
/// every consumer of that bundle to be handed a liveness method it had no use
/// for, and made the bundle impossible to retire while the probe remained.
#[async_trait::async_trait]
pub trait StoreHealth: Send + Sync + 'static {
    /// Whether the backing store is reachable. A `false` here is a readiness
    /// failure, not an error to propagate: the caller is a health endpoint
    /// deciding a status code, not a use case that can recover.
    async fn ping(&self) -> bool;
}

/// Canonical durable implementation. Kept available through this
/// module path for callers that imported the original storage seam.
pub use super::surreal_store::SurrealRegistryStore;

#[cfg(any(test, feature = "test-fixtures"))]
mod in_memory;
#[cfg(any(test, feature = "test-fixtures"))]
pub use in_memory::InMemoryStore;

#[cfg(test)]
mod tests;

// ─── ensure_namespace tests ───────────────────────────────

#[cfg(test)]
mod ensure_namespace_tests {
    use super::*;
    use surrealdb::Surreal;
    use surrealdb::engine::local::Mem;

    #[tokio::test]
    async fn ensure_namespace_is_idempotent() {
        let db = Surreal::new::<Mem>(()).await.unwrap();
        db.use_ns("control").use_db("control").await.unwrap();
        ensure_namespace(&db, "ns_a", "db_a").await.unwrap();
        ensure_namespace(&db, "ns_a", "db_a").await.unwrap();
    }

    #[tokio::test]
    async fn ensure_namespace_rejects_non_server_generated_names() {
        let db = Surreal::new::<Mem>(()).await.unwrap();
        db.use_ns("control").use_db("control").await.unwrap();
        let r = ensure_namespace(&db, "ns;drop", "db_a").await;
        std::assert_matches!(r, Err(MemoryError::Validation(_)));
    }

    #[test]
    fn is_safe_identifier_accepts_tns_prefix() {
        assert!(is_safe_identifier("tns_abc123"));
        assert!(is_safe_identifier("memory"));
    }

    #[test]
    fn is_safe_identifier_rejects_injection_chars() {
        assert!(!is_safe_identifier("ns;drop"));
        assert!(!is_safe_identifier(""));
        assert!(!is_safe_identifier("with space"));
        assert!(!is_safe_identifier("with`backtick"));
    }
}
