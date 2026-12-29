use super::*;
use std::sync::Mutex;

/// In-memory registry for isolated tests. Each collection has its own mutex.
pub struct InMemoryStore {
    #[cfg(test)]
    recovery_unreadable: bool,
    accounts: std::sync::Mutex<Vec<Account>>,
    tenants: std::sync::Mutex<Vec<Tenant>>,
    api_keys: std::sync::Mutex<Vec<ApiKey>>,
    identities: std::sync::Mutex<Vec<ExternalIdentity>>,
    events: std::sync::Mutex<Vec<(String, String)>>,
    audit_events: std::sync::Mutex<Vec<ControlAuditEvent>>,
    usage:
        std::sync::Mutex<std::collections::HashMap<String, crate::operations::quota::UsageCounter>>,
    plans: std::sync::Mutex<std::collections::HashMap<u32, Plan>>,
    #[cfg(feature = "control-plane")]
    oidc_requests: std::sync::Mutex<std::collections::HashMap<String, SealedOidcPayload>>,
    #[cfg(feature = "control-plane")]
    sessions: std::sync::Mutex<
        std::collections::HashMap<String, crate::control::session::ControlPlaneSession>,
    >,
    #[cfg(feature = "control-plane")]
    deletion_challenges: std::sync::Mutex<Vec<DeletionChallengeRecord>>,
    #[cfg(feature = "control-plane")]
    oidc_conflict: std::sync::Mutex<Option<AccountBundleConflict>>,
    #[cfg(feature = "control-plane")]
    browser_auth_policy: std::sync::Mutex<Option<BrowserPolicyFence>>,
}

/// Sealed OIDC payload: ciphertext + AEAD nonce.
#[cfg(feature = "control-plane")]
type SealedOidcPayload = (Vec<u8>, [u8; 12]);

#[cfg(feature = "control-plane")]
enum AccountBundleConflict {
    WithWinner(Box<(Account, Tenant, ExternalIdentity)>),
    WithoutWinner,
}

impl Default for InMemoryStore {
    fn default() -> Self {
        Self {
            #[cfg(test)]
            recovery_unreadable: false,
            accounts: Mutex::new(Vec::new()),
            tenants: Mutex::new(Vec::new()),
            api_keys: Mutex::new(Vec::new()),
            identities: Mutex::new(Vec::new()),
            events: Mutex::new(Vec::new()),
            audit_events: Mutex::new(Vec::new()),
            usage: Mutex::new(std::collections::HashMap::new()),
            plans: Mutex::new(std::collections::HashMap::new()),
            #[cfg(feature = "control-plane")]
            oidc_requests: Mutex::new(std::collections::HashMap::new()),
            #[cfg(feature = "control-plane")]
            sessions: Mutex::new(std::collections::HashMap::new()),
            #[cfg(feature = "control-plane")]
            deletion_challenges: Mutex::new(Vec::new()),
            #[cfg(feature = "control-plane")]
            oidc_conflict: Mutex::new(None),
            #[cfg(feature = "control-plane")]
            browser_auth_policy: Mutex::new(None),
        }
    }
}

impl InMemoryStore {
    #[cfg(test)]
    pub(crate) fn with_unreadable_recovery() -> Self {
        Self {
            recovery_unreadable: true,
            ..Self::default()
        }
    }

    /// Inherent lockers. They centralize the "poisoned" recovery so
    /// the test backend can never silently panic on a stuck lock; the
    /// single `expect` text is also what the support tooling searches
    /// for when triaging a regression.
    fn lock_accounts(&self) -> std::sync::MutexGuard<'_, Vec<Account>> {
        self.accounts.lock().expect("poisoned")
    }
    fn lock_tenants(&self) -> std::sync::MutexGuard<'_, Vec<Tenant>> {
        self.tenants.lock().expect("poisoned")
    }
    fn lock_api_keys(&self) -> std::sync::MutexGuard<'_, Vec<ApiKey>> {
        self.api_keys.lock().expect("poisoned")
    }
    fn lock_identities(&self) -> std::sync::MutexGuard<'_, Vec<ExternalIdentity>> {
        self.identities.lock().expect("poisoned")
    }
    fn lock_audit_events(&self) -> std::sync::MutexGuard<'_, Vec<ControlAuditEvent>> {
        self.audit_events.lock().expect("poisoned")
    }
    fn lock_usage(
        &self,
    ) -> std::sync::MutexGuard<
        '_,
        std::collections::HashMap<String, crate::operations::quota::UsageCounter>,
    > {
        self.usage.lock().expect("poisoned")
    }
    #[cfg(feature = "control-plane")]
    fn lock_oidc_requests(
        &self,
    ) -> std::sync::MutexGuard<'_, std::collections::HashMap<String, SealedOidcPayload>> {
        self.oidc_requests.lock().expect("poisoned")
    }
    #[cfg(feature = "control-plane")]
    fn lock_sessions(
        &self,
    ) -> std::sync::MutexGuard<
        '_,
        std::collections::HashMap<String, crate::control::session::ControlPlaneSession>,
    > {
        self.sessions.lock().expect("poisoned")
    }
    #[cfg(feature = "control-plane")]
    fn lock_deletion_challenges(&self) -> std::sync::MutexGuard<'_, Vec<DeletionChallengeRecord>> {
        self.deletion_challenges.lock().expect("poisoned")
    }
    #[cfg(feature = "control-plane")]
    fn lock_oidc_conflict(&self) -> std::sync::MutexGuard<'_, Option<AccountBundleConflict>> {
        self.oidc_conflict.lock().expect("poisoned")
    }

    #[cfg(feature = "control-plane")]
    fn lock_browser_policy(&self) -> std::sync::MutexGuard<'_, Option<BrowserPolicyFence>> {
        self.browser_auth_policy.lock().expect("poisoned")
    }

    /// Require the durable policy singleton to be OIDC and to match the
    /// caller's fence before an OIDC write or consumption proceeds.
    #[cfg(feature = "control-plane")]
    fn require_oidc_policy(&self, policy: &BrowserPolicyFence) -> Result<(), MemoryError> {
        let stored = self.lock_browser_policy();
        match stored.as_ref() {
            Some(existing)
                if existing.methods == policy.methods && existing.epoch == policy.epoch =>
            {
                Ok(())
            }
            _ => Err(MemoryError::Conflict("policy method/epoch mismatch".into())),
        }
    }

    #[cfg(feature = "control-plane")]
    pub fn inject_oidc_conflict(&self, winner: Option<(Account, Tenant, ExternalIdentity)>) {
        *self.lock_oidc_conflict() = Some(match winner {
            Some(bundle) => AccountBundleConflict::WithWinner(Box::new(bundle)),
            None => AccountBundleConflict::WithoutWinner,
        });
    }
}

#[async_trait::async_trait]
impl AccountStore for InMemoryStore {
    async fn find_account_by_id(&self, id: &str) -> Result<Option<Account>, MemoryError> {
        Ok(self
            .accounts
            .lock()
            .expect("in-memory store poisoned")
            .iter()
            .find(|a| a.id == id)
            .cloned())
    }

    async fn find_account_by_identity(
        &self,
        issuer: &str,
        subject_verifier: &SubjectVerifier,
    ) -> Result<Option<Account>, MemoryError> {
        let account_id = {
            let identities = self.lock_identities();
            identities
                .iter()
                .find(|i| i.issuer == issuer && i.subject_verifier.0 == subject_verifier.0)
                .map(|i| i.account_id.clone())
        };
        let Some(account_id) = account_id else {
            return Ok(None);
        };
        self.find_account_by_id(&account_id).await
    }

    async fn write_account(&self, account: &Account) -> Result<(), MemoryError> {
        let mut accounts = self.lock_accounts();
        if let Some(slot) = accounts.iter_mut().find(|a| a.id == account.id) {
            if slot.status == AccountStatus::Deleting && account.status != AccountStatus::Deleting {
                return Err(MemoryError::Conflict(
                    "account deletion tombstone is immutable".into(),
                ));
            }
            *slot = account.clone();
        } else {
            accounts.push(account.clone());
        }
        Ok(())
    }

    async fn transition_account_state(
        &self,
        account_id: &str,
        from: AccountStatus,
        to: AccountStatus,
    ) -> Result<(), MemoryError> {
        let mut accounts = self.lock_accounts();
        let a = accounts
            .iter_mut()
            .find(|a| a.id == account_id)
            .ok_or_else(|| MemoryError::NotFound(format!("account {account_id}")))?;
        if a.status != from {
            return Err(MemoryError::Conflict(format!(
                "account {account_id} state transition failed: {:?} (expected {:?})",
                a.status, from
            )));
        }
        if a.status == AccountStatus::Deleting && to != AccountStatus::Deleting {
            return Err(MemoryError::Conflict(format!(
                "account {account_id} deletion tombstone is immutable"
            )));
        }
        a.status = to;
        Ok(())
    }

    async fn create_account_bundle(
        &self,
        account: &Account,
        tenant: &Tenant,
        identity: Option<&ExternalIdentity>,
    ) -> Result<(), MemoryError> {
        if account.tenant_id != tenant.id {
            return Err(MemoryError::Validation(
                "account.tenant_id must equal tenant.id".into(),
            ));
        }
        if let Some(identity) = identity
            && identity.account_id != account.id
        {
            return Err(MemoryError::Validation(
                "identity.account_id must equal account.id".into(),
            ));
        }
        #[cfg(feature = "control-plane")]
        if let Some(conflict) = self.lock_oidc_conflict().take() {
            if let AccountBundleConflict::WithWinner(bundle) = conflict {
                let (account, tenant, identity) = *bundle;
                self.lock_accounts().push(account);
                self.lock_tenants().push(tenant);
                self.lock_identities().push(identity);
            }
            return Err(MemoryError::Conflict("injected OIDC create race".into()));
        }
        let mut accounts = self.lock_accounts();
        let mut tenants = self.lock_tenants();
        let mut identities = self.lock_identities();
        if accounts.iter().any(|a| a.id == account.id) {
            return Err(MemoryError::Conflict(format!(
                "account {} already exists",
                account.id
            )));
        }
        if tenants.iter().any(|t| t.id == tenant.id) {
            return Err(MemoryError::Conflict(format!(
                "tenant {} already exists",
                tenant.id
            )));
        }
        if tenants
            .iter()
            .any(|t| t.namespace_binding.namespace == tenant.namespace_binding.namespace)
        {
            return Err(MemoryError::Conflict(format!(
                "namespace {} is already bound",
                tenant.namespace_binding.namespace
            )));
        }
        if let Some(identity) = identity {
            if identities.iter().any(|item| item.id == identity.id)
                || identities.iter().any(|item| {
                    item.issuer == identity.issuer
                        && item.subject_verifier.0 == identity.subject_verifier.0
                })
            {
                return Err(MemoryError::Conflict("identity is already linked".into()));
            }
            identities.push(identity.clone());
        }
        accounts.push(account.clone());
        tenants.push(tenant.clone());
        Ok(())
    }

    #[cfg(feature = "control-plane")]
    async fn create_oidc_account_bundle(
        &self,
        policy: &BrowserPolicyFence,
        account: &Account,
        tenant: &Tenant,
        identity: &ExternalIdentity,
    ) -> Result<(), MemoryError> {
        {
            let stored = self.lock_browser_policy();
            match stored.as_ref() {
                Some(existing)
                    if existing.methods == policy.methods && existing.epoch == policy.epoch => {}
                _ => return Err(MemoryError::Conflict("policy method/epoch mismatch".into())),
            }
        }
        self.create_account_bundle(account, tenant, Some(identity))
            .await
    }

    #[cfg(feature = "control-plane")]
    async fn begin_account_deletion(
        &self,
        verifier: &str,
        account_id: &str,
        session_id: &str,
        now: DateTime<Utc>,
    ) -> Result<(), MemoryError> {
        let mut challenges = self.lock_deletion_challenges();
        let challenge_index = challenges
            .iter()
            .position(|challenge| challenge.verifier == verifier)
            .ok_or_else(|| MemoryError::Conflict("deletion challenge is invalid".into()))?;
        let challenge = &challenges[challenge_index];
        if challenge.account_id != account_id || challenge.session_id != session_id {
            return Err(MemoryError::Conflict(
                "deletion challenge tuple mismatch".into(),
            ));
        }
        if challenge.consumed_at.is_some() || challenge.expires_at <= now {
            return Err(MemoryError::Conflict(
                "deletion challenge is invalid or expired".into(),
            ));
        }

        let mut accounts = self.lock_accounts();
        let account_index = accounts
            .iter()
            .position(|account| account.id == account_id)
            .ok_or_else(|| MemoryError::NotFound(format!("account {account_id}")))?;
        if accounts[account_index].status != AccountStatus::Active {
            return Err(MemoryError::Conflict("account is not active".into()));
        }
        let tenant_id = accounts[account_index].tenant_id.clone();

        let mut tenants = self.lock_tenants();
        let tenant_index = tenants
            .iter()
            .position(|tenant| tenant.id == tenant_id)
            .ok_or_else(|| MemoryError::NotFound(format!("tenant {tenant_id}")))?;
        if tenants[tenant_index].status == TenantStatus::Purged {
            return Err(MemoryError::Conflict(
                "tenant deletion tombstone is purged".into(),
            ));
        }

        let mut keys = self.lock_api_keys();
        let mut audit_events = self.lock_audit_events();
        let next_tenant_version = tenants[tenant_index]
            .version
            .checked_add(1)
            .ok_or_else(|| MemoryError::Conflict("tenant version overflow".into()))?;
        accounts[account_index].status = AccountStatus::Deleting;
        tenants[tenant_index].status = TenantStatus::Deleting;
        tenants[tenant_index].provisioning_lease = None;
        tenants[tenant_index].version = next_tenant_version;
        for key in keys.iter_mut() {
            if key.account_id == account_id && key.status == ApiKeyStatus::Active {
                key.status = ApiKeyStatus::Revoked;
            }
        }
        self.sessions
            .lock()
            .expect("poisoned")
            .retain(|_, session| session.account_id != account_id);
        challenges[challenge_index].consumed_at = Some(now);
        audit_events.push(ControlAuditEvent::for_account(
            account_id,
            AuditActorKind::Account,
            account_id,
            "account_deletion_started",
            now,
        ));
        Ok(())
    }
}

#[async_trait::async_trait]
impl IdentityStore for InMemoryStore {
    async fn find_external_identities(
        &self,
        account_id: &str,
    ) -> Result<Vec<ExternalIdentity>, MemoryError> {
        Ok(self
            .identities
            .lock()
            .expect("poisoned")
            .iter()
            .filter(|i| i.account_id == account_id)
            .cloned()
            .collect())
    }

    async fn link_external_identity(
        &self,
        identity: &ExternalIdentity,
        audit: &IdentityAudit,
    ) -> Result<(), MemoryError> {
        let account_exists = self
            .accounts
            .lock()
            .expect("poisoned")
            .iter()
            .any(|account| account.id == identity.account_id);
        if !account_exists {
            return Err(MemoryError::NotFound(format!(
                "account {}",
                identity.account_id
            )));
        }
        let mut identities = self.lock_identities();
        if identities.iter().any(|i| i.id == identity.id) {
            return Err(MemoryError::Conflict(format!(
                "identity {} already exists",
                identity.id
            )));
        }
        if identities.iter().any(|i| {
            i.issuer == identity.issuer && i.subject_verifier.0 == identity.subject_verifier.0
        }) {
            return Err(MemoryError::Conflict(format!(
                "identity tuple ({}, *) already linked",
                identity.issuer
            )));
        }
        identities.push(identity.clone());
        drop(identities);
        self.lock_audit_events()
            .push(ControlAuditEvent::identity_change(
                IdentityAuditAction::Linked,
                &identity.id,
                &identity.account_id,
                audit,
            ));
        Ok(())
    }

    async fn unlink_external_identity(
        &self,
        account_id: &str,
        identity_id: &str,
        audit: &IdentityAudit,
    ) -> Result<(), MemoryError> {
        let mut identities = self.lock_identities();
        let held = identities
            .iter()
            .filter(|i| i.account_id == account_id)
            .count();
        if held < 2 {
            return Err(MemoryError::Conflict(
                "the account's last identity cannot be unlinked".into(),
            ));
        }
        let before = identities.len();
        identities.retain(|i| !(i.account_id == account_id && i.id == identity_id));
        if identities.len() == before {
            return Err(MemoryError::NotFound(format!("identity {identity_id}")));
        }
        drop(identities);
        self.lock_audit_events()
            .push(ControlAuditEvent::identity_change(
                IdentityAuditAction::Unlinked,
                identity_id,
                account_id,
                audit,
            ));
        Ok(())
    }

    async fn replace_external_identity(
        &self,
        new_identity: &ExternalIdentity,
        audit: &IdentityAudit,
    ) -> Result<(), MemoryError> {
        let account_exists = self
            .accounts
            .lock()
            .expect("poisoned")
            .iter()
            .any(|account| account.id == new_identity.account_id);
        if !account_exists {
            return Err(MemoryError::NotFound(format!(
                "account {}",
                new_identity.account_id
            )));
        }
        let mut identities = self.lock_identities();
        if identities.iter().any(|i| {
            i.issuer == new_identity.issuer
                && i.subject_verifier.0 == new_identity.subject_verifier.0
                && i.account_id != new_identity.account_id
        }) {
            return Err(MemoryError::Conflict(format!(
                "identity tuple ({}, *) already linked",
                new_identity.issuer
            )));
        }
        let old_id = {
            let mut held = identities
                .iter()
                .filter(|i| i.account_id == new_identity.account_id);
            match (held.next(), held.next()) {
                (Some(existing), None)
                    if existing.issuer == new_identity.issuer
                        && existing.subject_verifier.0 == new_identity.subject_verifier.0 =>
                {
                    // Idempotent replay of the same attested tuple.
                    return Ok(());
                }
                (Some(existing), None) => existing.id.clone(),
                _ => {
                    return Err(MemoryError::Conflict(
                        "replace requires exactly one existing identity".into(),
                    ));
                }
            }
        };
        if identities.iter().any(|i| i.id == new_identity.id) {
            return Err(MemoryError::Conflict(format!(
                "identity {} already exists",
                new_identity.id
            )));
        }
        identities.retain(|i| i.id != old_id);
        identities.push(new_identity.clone());
        drop(identities);
        // Both rows land with the swap: the removal and the addition describe
        // one change (ADR-0057).
        let mut audit_events = self.lock_audit_events();
        audit_events.push(ControlAuditEvent::identity_change(
            IdentityAuditAction::Unlinked,
            &old_id,
            &new_identity.account_id,
            audit,
        ));
        audit_events.push(ControlAuditEvent::identity_change(
            IdentityAuditAction::Linked,
            &new_identity.id,
            &new_identity.account_id,
            audit,
        ));
        Ok(())
    }
}

#[async_trait::async_trait]
impl TenantStore for InMemoryStore {
    async fn find_tenant_by_account(
        &self,
        account_id: &str,
    ) -> Result<Option<Tenant>, MemoryError> {
        let account = self.find_account_by_id(account_id).await?;
        let Some(account) = account else {
            return Ok(None);
        };
        Ok(self
            .tenants
            .lock()
            .expect("in-memory store poisoned")
            .iter()
            .find(|t| t.id == account.tenant_id)
            .cloned())
    }

    async fn find_tenant_by_id(&self, id: &str) -> Result<Option<Tenant>, MemoryError> {
        Ok(self
            .tenants
            .lock()
            .expect("in-memory store poisoned")
            .iter()
            .find(|t| t.id == id)
            .cloned())
    }

    async fn write_tenant(&self, tenant: &Tenant) -> Result<(), MemoryError> {
        let mut tenants = self.lock_tenants();
        if let Some(slot) = tenants.iter_mut().find(|t| t.id == tenant.id) {
            if slot.namespace_binding.namespace != tenant.namespace_binding.namespace
                || slot.namespace_binding.database != tenant.namespace_binding.database
            {
                return Err(MemoryError::Conflict(
                    "tenant namespace binding is immutable".into(),
                ));
            }
            if slot.status == TenantStatus::Purged && tenant.status != TenantStatus::Purged {
                return Err(MemoryError::Conflict(
                    "purged tenant tombstone is immutable".into(),
                ));
            }
            *slot = tenant.clone();
        } else if tenants.iter().any(|existing| {
            existing.namespace_binding.namespace == tenant.namespace_binding.namespace
        }) {
            return Err(MemoryError::Conflict(format!(
                "namespace {} is already bound",
                tenant.namespace_binding.namespace
            )));
        } else {
            tenants.push(tenant.clone());
        }
        Ok(())
    }

    async fn update_tenant_state(
        &self,
        tenant_id: &str,
        expected_version: u64,
        from: TenantStatus,
        to: TenantStatus,
    ) -> Result<u64, MemoryError> {
        let mut tenants = self.lock_tenants();
        let t = tenants
            .iter_mut()
            .find(|t| t.id == tenant_id)
            .ok_or_else(|| MemoryError::NotFound(format!("tenant {tenant_id}")))?;
        if t.version != expected_version || t.status != from {
            return Err(MemoryError::Conflict(format!(
                "tenant {tenant_id} CAS failed: version {} (expected {}) status {:?} (expected {:?})",
                t.version, expected_version, t.status, from
            )));
        }
        t.status = to;
        t.version = t
            .version
            .checked_add(1)
            .ok_or_else(|| MemoryError::Conflict(format!("tenant {tenant_id} version overflow")))?;
        Ok(t.version)
    }

    async fn update_tenant_state_fenced(
        &self,
        tenant_id: &str,
        expected_version: u64,
        from: TenantStatus,
        to: TenantStatus,
        lease: &LeaseFence<'_>,
    ) -> Result<u64, MemoryError> {
        let mut tenants = self.lock_tenants();
        let t = tenants
            .iter_mut()
            .find(|t| t.id == tenant_id)
            .ok_or_else(|| MemoryError::NotFound(format!("tenant {tenant_id}")))?;
        if t.version != expected_version || t.status != from {
            return Err(MemoryError::Conflict(format!(
                "tenant {tenant_id} CAS failed: version {} (expected {}) status {:?} (expected {:?})",
                t.version, expected_version, t.status, from
            )));
        }
        match &t.provisioning_lease {
            Some(stored)
                if stored.owner_id == lease.owner_id
                    && stored.lease_id == lease.lease_id
                    && stored.fencing_generation == lease.fencing_generation
                    && stored.expires_at > chrono::Utc::now() => {}
            Some(stored) => {
                return Err(MemoryError::Conflict(format!(
                    "tenant {tenant_id} fenced CAS failed: lease mismatch (got owner={} lease={} gen={}; expected owner={} lease={} gen={})",
                    stored.owner_id,
                    stored.lease_id,
                    stored.fencing_generation,
                    lease.owner_id,
                    lease.lease_id,
                    lease.fencing_generation,
                )));
            }
            None => {
                return Err(MemoryError::Conflict(format!(
                    "tenant {tenant_id} fenced CAS failed: no active lease"
                )));
            }
        }
        t.status = to;
        t.version = t
            .version
            .checked_add(1)
            .ok_or_else(|| MemoryError::Conflict(format!("tenant {tenant_id} version overflow")))?;
        Ok(t.version)
    }

    async fn update_tenant_schema_version_fenced(
        &self,
        tenant_id: &str,
        expected_version: u64,
        new_schema_version: u32,
        lease_owner_id: &str,
        lease_id: &str,
        fencing_generation: u64,
    ) -> Result<u64, MemoryError> {
        let mut tenants = self.lock_tenants();
        let t = tenants
            .iter_mut()
            .find(|t| t.id == tenant_id)
            .ok_or_else(|| MemoryError::NotFound(format!("tenant {tenant_id}")))?;
        if t.version != expected_version {
            return Err(MemoryError::Conflict(format!(
                "tenant {tenant_id} schema-version CAS failed: version {} (expected {})",
                t.version, expected_version
            )));
        }
        match &t.provisioning_lease {
            Some(stored)
                if stored.owner_id == lease_owner_id
                    && stored.lease_id == lease_id
                    && stored.fencing_generation == fencing_generation
                    && stored.expires_at > chrono::Utc::now() => {}
            Some(stored) => {
                return Err(MemoryError::Conflict(format!(
                    "tenant {tenant_id} schema-version fenced CAS failed: lease mismatch (got owner={} lease={} gen={}; expected owner={} lease={} gen={})",
                    stored.owner_id,
                    stored.lease_id,
                    stored.fencing_generation,
                    lease_owner_id,
                    lease_id,
                    fencing_generation,
                )));
            }
            None => {
                return Err(MemoryError::Conflict(format!(
                    "tenant {tenant_id} schema-version fenced CAS failed: no active lease"
                )));
            }
        }
        t.schema_version = new_schema_version;
        t.version = t
            .version
            .checked_add(1)
            .ok_or_else(|| MemoryError::Conflict(format!("tenant {tenant_id} version overflow")))?;
        Ok(t.version)
    }

    async fn update_ready_tenant_schema_version(
        &self,
        tenant_id: &str,
        expected_version: u64,
        expected_schema_version: u32,
        new_schema_version: u32,
    ) -> Result<u64, MemoryError> {
        let mut tenants = self.lock_tenants();
        let tenant = tenants
            .iter_mut()
            .find(|tenant| tenant.id == tenant_id)
            .ok_or_else(|| MemoryError::NotFound(format!("tenant {tenant_id}")))?;
        if tenant.status != TenantStatus::Ready
            || tenant.version != expected_version
            || tenant.schema_version != expected_schema_version
            || new_schema_version < expected_schema_version
        {
            return Err(MemoryError::Conflict(format!(
                "tenant {tenant_id} ready schema-version CAS failed"
            )));
        }
        tenant.schema_version = new_schema_version;
        tenant.version = tenant
            .version
            .checked_add(1)
            .ok_or_else(|| MemoryError::Conflict(format!("tenant {tenant_id} version overflow")))?;
        Ok(tenant.version)
    }

    async fn list_tenants(
        &self,
        limit: usize,
    ) -> Result<Vec<crate::http::registry::models::Tenant>, MemoryError> {
        let tenants = self.lock_tenants();
        Ok(tenants.iter().take(limit).cloned().collect())
    }

    async fn list_ready_tenants(
        &self,
        cursor: Option<&str>,
        limit: usize,
    ) -> Result<Vec<crate::http::registry::models::Tenant>, MemoryError> {
        let tenants = self.lock_tenants();
        let mut out = Vec::new();
        let mut started = cursor.is_none();
        for t in tenants.iter() {
            if !matches!(t.status, TenantStatus::Ready) {
                continue;
            }
            if !started {
                if Some(t.id.as_str()) == cursor {
                    started = true;
                }
                continue;
            }
            out.push(t.clone());
            if out.len() >= limit {
                break;
            }
        }
        Ok(out)
    }

    #[cfg(feature = "control-plane")]
    async fn has_pending_deletions(&self) -> Result<bool, MemoryError> {
        Ok(self
            .lock_tenants()
            .iter()
            .any(|tenant| tenant.status == TenantStatus::Deleting))
    }

    #[cfg(feature = "control-plane")]
    async fn has_stalled_deletions(
        &self,
        now: DateTime<Utc>,
        cutoff: DateTime<Utc>,
    ) -> Result<bool, MemoryError> {
        #[cfg(test)]
        if self.recovery_unreadable {
            return Err(MemoryError::Storage("private tenant".into()));
        }
        let accounts = self.lock_accounts();
        let tenants = self.lock_tenants();
        let events = self.lock_audit_events();
        Ok(tenants.iter().any(|tenant| {
            tenant.status == TenantStatus::Deleting
                && tenant
                    .provisioning_lease
                    .as_ref()
                    .is_none_or(|lease| lease.expires_at <= now)
                && accounts
                    .iter()
                    .filter(|account| account.tenant_id == tenant.id)
                    .any(|account| {
                        events.iter().any(|event| {
                            event.account_id == account.id
                                && (event.action == "account_deletion_started"
                                    || event.action == "account_deletion_started_operator")
                                && event.occurred_at <= cutoff
                        })
                    })
        }))
    }

    async fn list_deleting_tenants(
        &self,
        limit: usize,
        now: chrono::DateTime<Utc>,
    ) -> Result<Vec<crate::http::registry::models::Tenant>, MemoryError> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        let tenants = self.lock_tenants();
        let mut out = Vec::new();
        for t in tenants.iter() {
            if matches!(t.status, TenantStatus::Deleting)
                && t.provisioning_lease
                    .as_ref()
                    .is_none_or(|lease| lease.expires_at <= now)
            {
                out.push(t.clone());
            }
            if out.len() >= limit {
                break;
            }
        }
        Ok(out)
    }

    #[cfg(feature = "control-plane")]
    async fn begin_operator_deletion(
        &self,
        tenant_id: &str,
        actor: &str,
        now: DateTime<Utc>,
    ) -> Result<(), MemoryError> {
        let mut accounts = self.lock_accounts();
        let account_index = accounts
            .iter()
            .position(|account| account.tenant_id == tenant_id)
            .ok_or_else(|| MemoryError::NotFound(format!("account for tenant {tenant_id}")))?;
        let account_id = accounts[account_index].id.clone();
        if accounts[account_index].status == AccountStatus::Deleting {
            return Ok(());
        }
        if accounts[account_index].status != AccountStatus::Active {
            return Err(MemoryError::Conflict("account is not active".into()));
        }
        let mut tenants = self.lock_tenants();
        let tenant_index = tenants
            .iter()
            .position(|tenant| tenant.id == tenant_id)
            .ok_or_else(|| MemoryError::NotFound(format!("tenant {tenant_id}")))?;
        if tenants[tenant_index].status == TenantStatus::Purged {
            return Err(MemoryError::Conflict(
                "tenant deletion tombstone is purged".into(),
            ));
        }
        let next_version = tenants[tenant_index]
            .version
            .checked_add(1)
            .ok_or_else(|| MemoryError::Conflict("tenant version overflow".into()))?;
        accounts[account_index].status = AccountStatus::Deleting;
        tenants[tenant_index].status = TenantStatus::Deleting;
        tenants[tenant_index].provisioning_lease = None;
        tenants[tenant_index].version = next_version;
        for key in self.lock_api_keys().iter_mut() {
            if key.account_id == account_id {
                key.status = ApiKeyStatus::Revoked;
            }
        }
        self.sessions
            .lock()
            .expect("poisoned")
            .retain(|_, session| session.account_id != account_id);
        let mut audit_events = self.lock_audit_events();
        if !audit_events.iter().any(|event| {
            event.account_id == account_id && event.action == "account_deletion_started_operator"
        }) {
            audit_events.push(ControlAuditEvent::for_account(
                &account_id,
                AuditActorKind::Operator,
                actor,
                "account_deletion_started_operator",
                now,
            ));
        }
        Ok(())
    }

    #[cfg(feature = "control-plane")]
    async fn finalize_account_deletion(
        &self,
        tenant_id: &str,
        lease_owner_id: &str,
        lease_id: &str,
        fencing_generation: u64,
        completed_at: DateTime<Utc>,
    ) -> Result<(), MemoryError> {
        let mut tenants = self.lock_tenants();
        let tenant_index = tenants
            .iter()
            .position(|tenant| tenant.id == tenant_id)
            .ok_or_else(|| MemoryError::NotFound(format!("tenant {tenant_id}")))?;
        if tenants[tenant_index].status == TenantStatus::Purged {
            return Ok(());
        }
        if tenants[tenant_index].status != TenantStatus::Deleting {
            return Err(MemoryError::Conflict(format!(
                "tenant {tenant_id} is not deleting"
            )));
        }
        let lease_matches = tenants[tenant_index]
            .provisioning_lease
            .as_ref()
            .is_some_and(|lease| {
                lease.owner_id == lease_owner_id
                    && lease.lease_id == lease_id
                    && lease.fencing_generation == fencing_generation
                    && lease.expires_at > Utc::now()
            });
        if !lease_matches {
            return Err(MemoryError::Conflict(format!(
                "tenant {tenant_id} deletion lease is stale"
            )));
        }
        let accounts = self.lock_accounts();
        let account_id = accounts
            .iter()
            .find(|account| account.tenant_id == tenant_id)
            .map(|account| account.id.clone())
            .ok_or_else(|| MemoryError::NotFound(format!("account for tenant {tenant_id}")))?;
        let account = accounts
            .iter()
            .find(|account| account.id == account_id)
            .ok_or_else(|| MemoryError::NotFound(format!("account {account_id}")))?;
        if account.status != AccountStatus::Deleting {
            return Err(MemoryError::Conflict(format!(
                "account {account_id} is not deleting"
            )));
        }
        tenants[tenant_index].status = TenantStatus::Purged;
        tenants[tenant_index].provisioning_lease = None;
        tenants[tenant_index].version = tenants[tenant_index]
            .version
            .checked_add(1)
            .ok_or_else(|| MemoryError::Conflict("tenant version overflow".into()))?;
        let mut audit_events = self.lock_audit_events();
        audit_events.push(ControlAuditEvent::for_account(
            &account_id,
            AuditActorKind::System,
            lease_owner_id,
            "account_deletion_completed",
            completed_at,
        ));
        Ok(())
    }
}

#[async_trait::async_trait]
impl ApiKeyStore for InMemoryStore {
    async fn find_api_key(&self, id: &str) -> Result<Option<ApiKey>, MemoryError> {
        Ok(self
            .api_keys
            .lock()
            .expect("in-memory store poisoned")
            .iter()
            .find(|k| k.id == id)
            .cloned())
    }

    async fn write_api_key(&self, key: &ApiKey) -> Result<(), MemoryError> {
        let mut keys = self.lock_api_keys();
        if keys.iter().any(|stored| stored.id == key.id) {
            return Err(MemoryError::Conflict(format!(
                "api key {} already exists",
                key.id
            )));
        }
        keys.push(key.clone());
        Ok(())
    }

    async fn list_api_keys(&self, account_id: &str) -> Result<Vec<ApiKeyMeta>, MemoryError> {
        Ok(self
            .api_keys
            .lock()
            .expect("in-memory store poisoned")
            .iter()
            .filter(|k| k.account_id == account_id)
            .map(|k| ApiKeyMeta {
                version: k.version,
                id: k.id.clone(),
                name: k.name.clone(),
                status: k.status,
                created_at: k.created_at,
                expires_at: k.expires_at,
                last_used_at: k.last_used_at,
                grants: k.grants.clone(),
            })
            .collect())
    }

    async fn update_grants(
        &self,
        account_id: &str,
        key_id: &str,
        version: u64,
        grants: &[String],
    ) -> Result<(), MemoryError> {
        if grants
            .iter()
            .any(|g| g == crate::models::registry::MEMORY_RETRACT_SCOPE)
        {
            return Err(MemoryError::Auth("issuance denied".into()));
        }
        let mut keys = self.lock_api_keys();
        let key = keys
            .iter_mut()
            .find(|k| {
                k.id == key_id
                    && k.account_id == account_id
                    && k.version == version
                    && k.status == ApiKeyStatus::Active
                    && k.expires_at.is_none_or(|t| t > chrono::Utc::now())
            })
            .ok_or_else(|| MemoryError::Conflict("key unavailable".into()))?;
        key.version = version
            .checked_add(1)
            .ok_or_else(|| MemoryError::Conflict("key version overflow".into()))?;
        key.grants = grants.to_vec();
        Ok(())
    }

    async fn revoke_api_key(&self, account_id: &str, key_id: &str) -> Result<(), MemoryError> {
        let mut keys = self.lock_api_keys();
        let k = keys
            .iter_mut()
            .find(|k| k.id == key_id && k.account_id == account_id)
            .ok_or_else(|| MemoryError::NotFound(format!("api key {key_id}")))?;
        if k.status == ApiKeyStatus::Revoked {
            return Err(MemoryError::Conflict(format!(
                "api key {key_id} is already revoked"
            )));
        }
        k.status = ApiKeyStatus::Revoked;
        k.version = k
            .version
            .checked_add(1)
            .ok_or_else(|| MemoryError::Conflict(format!("api key {key_id} version overflow")))?;
        Ok(())
    }

    async fn touch_api_key(&self, key_id: &str, used_at: DateTime<Utc>) -> Result<(), MemoryError> {
        let mut keys = self.lock_api_keys();
        if let Some(k) = keys.iter_mut().find(|k| {
            k.id == key_id
                && k.status == ApiKeyStatus::Active
                && k.expires_at.is_none_or(|expires_at| expires_at > used_at)
        }) {
            k.last_used_at = Some(used_at);
        }
        Ok(())
    }

    async fn create_api_key_if_below_limit(
        &self,
        key: &ApiKey,
        max_active: u32,
    ) -> Result<(), MemoryError> {
        // The in-memory registry has no trusted account policy.
        if key
            .grants
            .iter()
            .any(|g| g == crate::models::registry::MEMORY_RETRACT_SCOPE)
        {
            return Err(MemoryError::Auth("issuance denied".into()));
        }
        let mut keys = self.lock_api_keys();
        let now = chrono::Utc::now();
        let active = keys
            .iter()
            .filter(|k| {
                k.account_id == key.account_id
                    && matches!(k.status, ApiKeyStatus::Active)
                    && k.expires_at.is_none_or(|expires_at| expires_at > now)
            })
            .count() as u32;
        if active >= max_active {
            return Err(MemoryError::Conflict(format!(
                "account {} reached max active api keys {max_active}",
                key.account_id
            )));
        }
        if keys.iter().any(|k| k.id == key.id) {
            return Err(MemoryError::Conflict(format!(
                "api key {} already exists",
                key.id
            )));
        }
        keys.push(key.clone());
        Ok(())
    }

    async fn revoke_all_api_keys(&self, account_id: &str) -> Result<u64, MemoryError> {
        let mut keys = self.lock_api_keys();
        let mut count = 0u64;
        for k in keys.iter_mut() {
            if k.account_id == account_id && matches!(k.status, ApiKeyStatus::Active) {
                k.status = ApiKeyStatus::Revoked;
                count += 1;
            }
        }
        Ok(count)
    }
}

#[async_trait::async_trait]
impl ProvisioningStore for InMemoryStore {
    async fn claim_provisioning(
        &self,
        tenant_id: &str,
        owner_id: &str,
        lease_id: &str,
        lease_ttl_secs: i64,
    ) -> Result<Option<crate::http::leases::ProvisioningLease>, MemoryError> {
        use crate::http::registry::models::ProvisioningLeaseState;
        use crate::http::registry::models::TenantStatus as S;
        if lease_ttl_secs <= 0 {
            return Err(MemoryError::Validation(
                "provisioning lease TTL must be positive".into(),
            ));
        }
        let mut tenants = self.lock_tenants();
        let t = tenants
            .iter_mut()
            .find(|t| t.id == tenant_id)
            .ok_or_else(|| MemoryError::NotFound(format!("tenant {tenant_id}")))?;
        if matches!(t.status, S::Ready | S::Purged) {
            return Ok(None);
        }
        let now = chrono::Utc::now();
        let new_generation = match &t.provisioning_lease {
            // An active lease cannot be stolen before expiry.
            // Takeover is safe only after the datastore-time
            // lease expires, at which point the generation is
            // advanced so the prior holder becomes stale.
            Some(existing) if existing.expires_at > now => {
                return Err(MemoryError::Conflict(format!(
                    "tenant {tenant_id} provisioning lease is still active"
                )));
            }
            Some(existing) => existing.fencing_generation.checked_add(1).ok_or_else(|| {
                MemoryError::Conflict(format!(
                    "tenant {tenant_id} provisioning fence generation overflow"
                ))
            })?,
            // No lease: generation 1 is the initial fence.
            None => 1u64,
        };
        let lease = ProvisioningLeaseState {
            owner_id: owner_id.to_string(),
            lease_id: lease_id.to_string(),
            expires_at: now + chrono::Duration::seconds(lease_ttl_secs),
            fencing_generation: new_generation,
            heartbeat_at: now,
        };
        t.provisioning_lease = Some(lease.clone());
        t.version = t
            .version
            .checked_add(1)
            .ok_or_else(|| MemoryError::Conflict(format!("tenant {tenant_id} version overflow")))?;
        Ok(Some(crate::http::leases::ProvisioningLease {
            owner_id: lease.owner_id,
            lease_id: lease.lease_id,
            fencing_generation: lease.fencing_generation,
            expires_at: lease.expires_at,
            heartbeat_at: lease.heartbeat_at,
        }))
    }

    async fn release_provisioning_lease(
        &self,
        tenant_id: &str,
        lease_owner_id: &str,
        lease_id: &str,
        fencing_generation: u64,
    ) -> Result<(), MemoryError> {
        let mut tenants = self.lock_tenants();
        let t = tenants
            .iter_mut()
            .find(|t| t.id == tenant_id)
            .ok_or_else(|| MemoryError::NotFound(format!("tenant {tenant_id}")))?;
        match &t.provisioning_lease {
            Some(stored)
                if stored.owner_id == lease_owner_id
                    && stored.lease_id == lease_id
                    && stored.fencing_generation == fencing_generation =>
            {
                t.provisioning_lease = None;
                t.version = t.version.checked_add(1).ok_or_else(|| {
                    MemoryError::Conflict(format!("tenant {tenant_id} version overflow"))
                })?;
                Ok(())
            }
            _ => Err(MemoryError::Conflict(format!(
                "tenant {tenant_id} release failed: lease mismatch"
            ))),
        }
    }

    async fn heartbeat_provisioning(
        &self,
        tenant_id: &str,
        owner_id: &str,
        lease_id: &str,
        fencing_generation: u64,
        heartbeat_at: chrono::DateTime<chrono::Utc>,
        expires_at: chrono::DateTime<chrono::Utc>,
    ) -> Result<(), MemoryError> {
        let mut tenants = self.lock_tenants();
        let t = tenants
            .iter_mut()
            .find(|t| t.id == tenant_id)
            .ok_or_else(|| MemoryError::NotFound(format!("tenant {tenant_id}")))?;
        let now = chrono::Utc::now();
        let stored_matches = t.provisioning_lease.as_ref().is_some_and(|stored| {
            stored.owner_id == owner_id
                && stored.lease_id == lease_id
                && stored.fencing_generation == fencing_generation
                && stored.expires_at > now
        });
        if stored_matches {
            let stored = t.provisioning_lease.as_mut().expect("checked above");
            stored.heartbeat_at = heartbeat_at;
            stored.expires_at = expires_at;
            t.version = t.version.checked_add(1).ok_or_else(|| {
                MemoryError::Conflict(format!("tenant {tenant_id} version overflow"))
            })?;
            Ok(())
        } else {
            Err(MemoryError::Conflict(format!(
                "tenant {tenant_id} heartbeat failed: lease mismatch"
            )))
        }
    }

    async fn list_due_provisioning(
        &self,
        limit: usize,
        now: chrono::DateTime<chrono::Utc>,
    ) -> Result<Vec<crate::http::registry::models::Tenant>, MemoryError> {
        let tenants = self.lock_tenants();
        let mut out = Vec::new();
        for t in tenants.iter() {
            // Mirrors the durable query: `Suspended` is a terminal,
            // operator-chosen state and is not provisioning work, while
            // `NamespaceCreating` must stay resumable after a crash between
            // the two provisioning transitions.
            if !matches!(
                t.status,
                TenantStatus::Reserved
                    | TenantStatus::NamespaceCreating
                    | TenantStatus::Migrating
                    | TenantStatus::Failed
            ) {
                continue;
            }
            let lease_active = t
                .provisioning_lease
                .as_ref()
                .is_some_and(|l| l.expires_at > now);
            if lease_active {
                continue;
            }
            out.push(t.clone());
            if out.len() >= limit {
                break;
            }
        }
        Ok(out)
    }

    async fn append_provisioning_event(
        &self,
        tenant_id: &str,
        stage: &str,
    ) -> Result<(), MemoryError> {
        self.events
            .lock()
            .expect("in-memory store poisoned")
            .push((tenant_id.to_string(), stage.to_string()));
        Ok(())
    }
}

#[async_trait::async_trait]
impl UsageStore for InMemoryStore {
    async fn load_plan(&self, version: u32) -> Result<Plan, MemoryError> {
        Ok(self
            .plans
            .lock()
            .expect("poisoned")
            .get(&version)
            .cloned()
            .unwrap_or_else(|| Plan {
                version,
                ..Plan::default()
            }))
    }

    async fn ensure_plan(&self, plan: &Plan) -> Result<(), MemoryError> {
        self.plans
            .lock()
            .expect("poisoned")
            .entry(plan.version)
            .or_insert_with(|| plan.clone());
        Ok(())
    }

    async fn load_usage(
        &self,
        tenant_id: &str,
    ) -> Result<crate::operations::quota::UsageCounter, MemoryError> {
        Ok(self
            .usage
            .lock()
            .expect("poisoned")
            .get(tenant_id)
            .cloned()
            .unwrap_or_default())
    }

    async fn reserve_ingest_usage(
        &self,
        tenant_id: &str,
        source_bytes: u64,
        episodes: u64,
        plan: &crate::operations::quota::QuotaPlan,
        now: chrono::DateTime<chrono::Utc>,
    ) -> Result<crate::operations::quota::QuotaDecision, MemoryError> {
        let mut usage = self.lock_usage();
        let counter = usage.entry(tenant_id.to_owned()).or_default();
        Ok(crate::operations::quota::enforce_ingest(
            plan,
            counter,
            source_bytes,
            episodes,
            now,
        ))
    }

    async fn reconcile_usage(
        &self,
        tenant_id: &str,
        expected: crate::operations::quota::UsageCounter,
    ) -> Result<(), MemoryError> {
        let mut usage = self.lock_usage();
        let current = usage.entry(tenant_id.to_owned()).or_default();
        if current.window_start == expected.window_start
            && current.ingest_current_minute == expected.ingest_current_minute
        {
            *current = expected;
        }
        Ok(())
    }

    async fn ensure_local_plan(&self, plan: &Plan) -> Result<Plan, MemoryError> {
        let mut plans = self.plans.lock().expect("poisoned");
        let plan_id = format!("local_plan_v{}", plan.version);
        if let Some(existing) = plans.get(&plan.version).filter(|p| p.id == plan_id) {
            if existing.limits != plan.limits {
                return Err(MemoryError::Conflict("plan limit mismatch".into()));
            }
            Ok(existing.clone())
        } else {
            plans.insert(plan.version, plan.clone());
            Ok(plan.clone())
        }
    }
}

#[async_trait::async_trait]
impl SessionStore for InMemoryStore {
    #[cfg(feature = "control-plane")]
    async fn store_session(
        &self,
        policy: &BrowserPolicyFence,
        session: &crate::control::session::ControlPlaneSession,
    ) -> Result<(), MemoryError> {
        self.require_oidc_policy(policy)?;
        if session.browser_policy_epoch != Some(policy.epoch) {
            return Err(MemoryError::Conflict(
                "session epoch does not match the durable policy".into(),
            ));
        }
        let mut sessions = self.lock_sessions();
        if sessions.contains_key(&session.cookie_hash)
            || sessions.values().any(|stored| stored.id == session.id)
        {
            return Err(MemoryError::Conflict("session already exists".into()));
        }
        sessions.insert(session.cookie_hash.clone(), session.clone());
        Ok(())
    }

    #[cfg(feature = "control-plane")]
    async fn find_session(
        &self,
        policy: &BrowserPolicyFence,
        cookie_hash: &str,
    ) -> Result<Option<crate::control::session::ControlPlaneSession>, MemoryError> {
        self.require_oidc_policy(policy)?;
        let now = chrono::Utc::now();
        Ok(self
            .sessions
            .lock()
            .expect("in-memory store poisoned")
            .get(cookie_hash)
            .filter(|session| {
                session.idle_expiry > now
                    && session.absolute_expiry > now
                    && session.browser_policy_epoch == Some(policy.epoch)
            })
            .cloned())
    }

    #[cfg(feature = "control-plane")]
    async fn touch_session(
        &self,
        policy: &BrowserPolicyFence,
        session_id: &str,
        cookie_hash: &str,
    ) -> Result<(), MemoryError> {
        self.require_oidc_policy(policy)?;
        let now = chrono::Utc::now();
        let mut sessions = self.lock_sessions();
        let updated = sessions
            .get_mut(cookie_hash)
            .filter(|s| s.id == session_id && s.browser_policy_epoch == Some(policy.epoch))
            .ok_or_else(|| MemoryError::NotFound(format!("session {session_id}")))?;
        if updated.absolute_expiry <= now || updated.idle_expiry <= now {
            return Err(MemoryError::Conflict(format!(
                "session {session_id} has expired"
            )));
        }
        let next_idle = (now + chrono::Duration::minutes(30)).min(updated.absolute_expiry);
        updated.idle_expiry = next_idle;
        Ok(())
    }

    #[cfg(feature = "control-plane")]
    async fn delete_session(
        &self,
        policy: &BrowserPolicyFence,
        cookie_hash: &str,
    ) -> Result<(), MemoryError> {
        self.require_oidc_policy(policy)?;
        let mut sessions = self.lock_sessions();
        let matches_epoch = sessions
            .get(cookie_hash)
            .is_some_and(|session| session.browser_policy_epoch == Some(policy.epoch));
        if !matches_epoch {
            return Err(MemoryError::NotFound("session not found".into()));
        }
        sessions
            .remove(cookie_hash)
            .map(|_| ())
            .ok_or_else(|| MemoryError::NotFound("session not found".into()))
    }

    #[cfg(feature = "control-plane")]
    async fn store_oidc_request(
        &self,
        policy: &BrowserPolicyFence,
        state_hash: &str,
        sealed_payload: &[u8],
        aead_nonce: &[u8; 12],
    ) -> Result<(), MemoryError> {
        self.require_oidc_policy(policy)?;
        let mut requests = self.lock_oidc_requests();
        if requests.contains_key(state_hash) {
            return Err(MemoryError::Conflict(
                "OIDC request state already exists".into(),
            ));
        }
        requests.insert(
            state_hash.to_string(),
            (sealed_payload.to_vec(), *aead_nonce),
        );
        Ok(())
    }

    #[cfg(feature = "control-plane")]
    async fn take_oidc_request(
        &self,
        policy: &BrowserPolicyFence,
        state_hash: &str,
    ) -> Result<Option<(Vec<u8>, [u8; 12])>, MemoryError> {
        self.require_oidc_policy(policy)?;
        Ok(self
            .oidc_requests
            .lock()
            .expect("poisoned")
            .remove(state_hash))
    }

    #[cfg(feature = "control-plane")]
    async fn create_deletion_challenge(
        &self,
        challenge: &DeletionChallengeRecord,
    ) -> Result<(), MemoryError> {
        let mut challenges = self.lock_deletion_challenges();
        if challenges.iter().any(|c| c.verifier == challenge.verifier) {
            return Err(MemoryError::Conflict(
                "deletion challenge already exists".into(),
            ));
        }
        challenges.push(challenge.clone());
        Ok(())
    }

    #[cfg(feature = "control-plane")]
    async fn consume_deletion_challenge(
        &self,
        verifier: &str,
        account_id: &str,
        session_id: &str,
        now: chrono::DateTime<chrono::Utc>,
    ) -> Result<(), MemoryError> {
        let mut challenges = self.lock_deletion_challenges();
        let c = challenges
            .iter_mut()
            .find(|c| c.verifier == verifier)
            .ok_or_else(|| MemoryError::NotFound("deletion challenge".into()))?;
        if c.account_id != account_id || c.session_id != session_id {
            return Err(MemoryError::Conflict(
                "deletion challenge tuple mismatch".into(),
            ));
        }
        if c.consumed_at.is_some() {
            return Err(MemoryError::Conflict(
                "deletion challenge already consumed".into(),
            ));
        }
        if c.expires_at <= now {
            return Err(MemoryError::Conflict("deletion challenge expired".into()));
        }
        c.consumed_at = Some(now);
        Ok(())
    }
}

#[async_trait::async_trait]
impl BrowserPolicyStore for InMemoryStore {
    #[cfg(feature = "control-plane")]
    async fn reconcile_browser_policy(
        &self,
        desired: &[crate::http::config::BrowserAuthMethod],
        local: Option<LocalKeyFingerprints>,
    ) -> Result<BrowserPolicyFence, MemoryError> {
        use crate::http::config::BrowserAuthMethod;
        // The in-memory backend stores no fingerprints: it has no `local`
        // surface, so `local` may only ever be absent here.
        if local.is_some() {
            return Err(MemoryError::Conflict(
                "the in-memory registry does not implement local fingerprints".into(),
            ));
        }
        let mut policy = self.lock_browser_policy();
        let desired = BrowserAuthMethod::canonical_set(desired);
        let fence = match policy.as_ref() {
            None => BrowserPolicyFence {
                methods: desired.clone(),
                epoch: 1,
            },
            Some(existing) => {
                if let Some(held) = existing.methods.iter().find(|m| !desired.contains(m)) {
                    return Err(MemoryError::Conflict(format!(
                        "browser authentication method '{}' is enabled durably but not in this \
                         configuration",
                        held.as_str()
                    )));
                }
                BrowserPolicyFence {
                    methods: desired.clone(),
                    epoch: existing.epoch,
                }
            }
        };
        *policy = Some(fence.clone());
        Ok(fence)
    }

    #[cfg(feature = "control-plane")]
    async fn remove_browser_auth_method(
        &self,
        method: crate::http::config::BrowserAuthMethod,
    ) -> Result<BrowserPolicyFence, MemoryError> {
        use crate::http::config::BrowserAuthMethod;
        let mut policy = self.lock_browser_policy();
        let Some(existing) = policy.as_mut() else {
            return Err(MemoryError::Conflict(
                "no durable browser-auth policy exists yet".into(),
            ));
        };
        if !existing.methods.contains(&method) {
            return Err(MemoryError::Conflict(format!(
                "browser authentication method '{}' is not enabled",
                method.as_str()
            )));
        }
        let remaining: Vec<BrowserAuthMethod> = existing
            .methods
            .iter()
            .copied()
            .filter(|held| *held != method)
            .collect();
        if remaining.is_empty() {
            return Err(MemoryError::Conflict(
                "removing this method would leave no browser authentication method".into(),
            ));
        }
        // The durable backend appends an operator-action audit row in
        // `local_admin_audit`, which the in-memory double does not model at all
        // (it holds no local-admin table), so only the policy change is mirrored.
        existing.methods = remaining;
        existing.epoch += 1;
        Ok(existing.clone())
    }
}

#[async_trait::async_trait]
impl StoreHealth for InMemoryStore {
    async fn ping(&self) -> bool {
        true
    }
}

impl InMemoryStore {
    pub fn provisioning_events(&self) -> Vec<(String, String)> {
        self.events
            .lock()
            .expect("in-memory store poisoned")
            .clone()
    }

    pub fn audit_events(&self) -> Vec<ControlAuditEvent> {
        self.audit_events
            .lock()
            .expect("in-memory store poisoned")
            .clone()
    }
}
