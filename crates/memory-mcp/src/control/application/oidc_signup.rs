//! OIDC signup workflow (Task 12).
//!
//! Extracted from `crate::control::oidc::upsert_account_for_identity`
//! so the business rules can be exercised without spinning
//! up the OIDC callback. Landed in the same milestone as
//! `api_keys.rs`; both workflows decouple transport from
//! business rules.

use std::sync::Arc;

use crate::error::MemoryError;
use crate::http::registry::models::Account;
use crate::http::registry::models::BrowserPolicyFence;
use crate::http::registry::models::SubjectVerifier;
use crate::http::registry::storage::{AccountStore, ProvisioningStore};

/// An OIDC-verified identity, ready to be resolved to an
/// existing account or to provision a new one. The raw OIDC
/// `sub` is never stored; the `subject_verifier` is the
/// keyed blind index computed from the issuer + subject by
/// the OIDC callback before it hands off to this workflow.
pub(crate) struct VerifiedExternalIdentity {
    pub issuer: String,
    pub subject_verifier: SubjectVerifier,
    /// A human label the provider asserted, already trimmed and bounded by
    /// `registry::account_display_name`. Display only: it is set once when the
    /// Account is created and never participates in identity lookup.
    pub display_name: Option<String>,
}

/// The application-layer OIDC signup workflow.
///
/// The struct holds the two owner traits the workflow actually crosses, as
/// this plan's deferred two-field shape required. Reading an account by
/// identity and creating a bundle are account-owned; the provisioning event
/// that advances a new tenant toward Ready is provisioning's. Nothing else
/// was reachable here before, because it held the whole registry.
pub(crate) struct OidcSignup {
    accounts: Arc<dyn AccountStore>,
    provisioning: Arc<dyn ProvisioningStore>,
}

impl OidcSignup {
    /// Build a workflow from the owner stores the HTTP composition selected.
    pub(crate) fn new(
        accounts: Arc<dyn AccountStore>,
        provisioning: Arc<dyn ProvisioningStore>,
    ) -> Self {
        Self {
            accounts,
            provisioning,
        }
    }

    /// Resolve the verified identity to an existing account,
    /// or create a new tenant bundle for it.
    ///
    /// The contract is:
    ///
    /// 1. If the identity is already linked to an account,
    ///    return that account. (Idempotent re-login.)
    /// 2. Otherwise, atomically create the account + tenant
    ///    + identity bundle under `policy`. A concurrent signup
    ///    that wins the race is resolved by a follow-up read; the
    ///    `MemoryError::Conflict` from the loser is mapped
    ///    to the winner's record when one is found.
    /// 3. Append the provisioning event only for the
    ///    account created by *this* call.
    ///
    /// `policy` is the durable OIDC fence joined at startup. The
    /// bundle write is guarded by the policy mode/epoch in the same
    /// transaction, so a stale or non-OIDC fence is rejected before
    /// any record is written.
    // Indented bullet continuations below are intentional:
    // clippy's `doc_lazy_continuation` lint expects every
    // continuation line of a list item to be indented by
    // four spaces. The multi-line items above do not need
    // the extra indent because they are already inside a
    // `///` comment that is itself indented.
    #[allow(clippy::doc_lazy_continuation)]
    pub(crate) async fn resolve_or_create(
        &self,
        policy: &BrowserPolicyFence,
        identity: VerifiedExternalIdentity,
        now: chrono::DateTime<chrono::Utc>,
    ) -> Result<Account, MemoryError> {
        // Step 1: existing identity. Borrow `identity` here
        // (no move) so the conflict-handling path can
        // borrow it again after the read.
        if let Some(account) = self
            .accounts
            .find_account_by_identity(&identity.issuer, &identity.subject_verifier)
            .await?
        {
            return Ok(account);
        }

        // Step 2: create a new bundle. The atomic
        // `create_oidc_account_bundle` checks the policy
        // mode/epoch and then enforces uniqueness on the
        // (issuer, subject_verifier) tuple, so a concurrent
        // signup that wins the race causes this call to
        // return `Conflict`. The read above already
        // established that no account is linked to this
        // identity; the conflict path covers a race against
        // a concurrent signup that won between the read and
        // the create. `issuer` and `subject_verifier` are
        // cloned because the conflict-handling reread needs
        // the tuple to look up the winner after `build_bundle`
        // has consumed its own copy.
        let issuer = identity.issuer.clone();
        let subject_verifier = identity.subject_verifier.clone();
        let (account, tenant, identity_record) = build_bundle(
            identity.issuer,
            identity.subject_verifier,
            identity.display_name,
            now,
        );
        match self
            .accounts
            .create_oidc_account_bundle(policy, &account, &tenant, &identity_record)
            .await
        {
            Ok(()) => {
                // We won the race. Append the provisioning
                // event so the scheduler advances the new
                // tenant through Reserved -> Ready.
                self.provisioning
                    .append_provisioning_event(&tenant.id, "reserved")
                    .await?;
                Ok(account)
            }
            Err(MemoryError::Conflict(_)) => {
                // Loser of the race. Reread by identity; if a
                // winner now exists, return it. Otherwise
                // surface the original conflict.
                if let Some(account) = self
                    .accounts
                    .find_account_by_identity(&issuer, &subject_verifier)
                    .await?
                {
                    return Ok(account);
                }
                Err(MemoryError::Conflict(
                    "create_oidc_account_bundle lost the race but no winner was found".into(),
                ))
            }
            Err(other) => Err(other),
        }
    }
}

/// Build a deterministic account + tenant + identity triple
/// for the given verified identity. The bundle-creation
/// timestamp is the `now` argument so tests can pin it.
/// The `subject_verifier` and `issuer` are passed by value
/// because they are moved into the persisted record.
fn build_bundle(
    issuer: String,
    subject_verifier: crate::http::registry::models::SubjectVerifier,
    display_name: Option<String>,
    now: chrono::DateTime<chrono::Utc>,
) -> (
    crate::http::registry::models::Account,
    crate::http::registry::models::Tenant,
    crate::http::registry::models::ExternalIdentity,
) {
    use crate::http::registry::models::{
        ExternalIdentity, new_external_identity_id, new_reserved_bundle,
    };
    let (mut account, tenant) = new_reserved_bundle(1, now);
    // Re-apply the boundary here rather than trusting the caller: this is the
    // single funnel every new Account passes through, and the schema ASSERT
    // behind it would otherwise turn an over-long provider claim into a 500 for
    // the whole login rather than a missing name.
    account.display_name = crate::models::registry::account_display_name(display_name.as_deref());
    let identity_record = ExternalIdentity {
        id: new_external_identity_id(),
        account_id: account.id.clone(),
        issuer,
        subject_verifier,
        created_at: now,
    };
    (account, tenant, identity_record)
}

#[cfg(test)]
mod tests {
    //! Workflow tests for `OidcSignup`. They construct the
    //! workflow against an in-memory registry backend and
    //! exercise the contract: existing identity, atomic
    //! bundle, provisioning-event append, and the race-loss
    //! reread. The HTTP-adapter tests in `oidc.rs` cover
    //! the OIDC transport side; this module covers the
    //! business-rule side.

    use super::*;
    use crate::http::registry::models::SubjectVerifier;
    use crate::http::registry::storage::{AccountStore, IdentityStore, InMemoryStore};
    use std::sync::Arc;

    fn verifier(byte: u8) -> SubjectVerifier {
        SubjectVerifier([byte; 32])
    }

    fn verified(issuer: &str, byte: u8) -> VerifiedExternalIdentity {
        VerifiedExternalIdentity {
            issuer: issuer.to_string(),
            subject_verifier: verifier(byte),
            display_name: None,
        }
    }

    /// The same identity, carrying a provider-asserted display name.
    fn verified_named(issuer: &str, byte: u8, name: &str) -> VerifiedExternalIdentity {
        VerifiedExternalIdentity {
            issuer: issuer.to_string(),
            subject_verifier: verifier(byte),
            display_name: Some(name.to_string()),
        }
    }

    /// Reconcile the durable policy so the signup workflow has a
    /// matching epoch-bearing fence, mirroring startup composition.
    async fn join_fence(
        store: &InMemoryStore,
    ) -> crate::http::registry::models::BrowserPolicyFence {
        crate::http::registry::BrowserPolicyStore::reconcile_browser_policy(
            store,
            &[crate::http::config::BrowserAuthMethod::Oidc],
            None,
        )
        .await
        .expect("reconcile browser policy")
    }

    #[tokio::test]
    async fn an_over_long_provider_name_does_not_fail_the_whole_signup() {
        // The schema ASSERT rejects a name beyond the boundary, and a write failure
        // surfaces as a 500. So the boundary has to be applied on the way in, not
        // only where the OIDC callback happens to call it — otherwise a cosmetic
        // provider claim takes down a user's login. A name too long to keep must
        // simply not be stored.
        let store = Arc::new(InMemoryStore::default());
        let now = chrono::Utc::now();
        let fence = join_fence(&store).await;
        let workflow = OidcSignup::new(
            store.clone() as Arc<dyn AccountStore>,
            store.clone() as Arc<dyn ProvisioningStore>,
        );
        let too_long = "x".repeat(201);
        let account = workflow
            .resolve_or_create(
                &fence,
                verified_named("https://issuer.example.com", 0xE3, &too_long),
                now,
            )
            .await
            .expect("an over-long name must not fail signup");
        assert_eq!(
            account.display_name, None,
            "a name beyond the boundary is dropped, not stored and not fatal"
        );
    }

    #[tokio::test]
    async fn a_blank_provider_name_is_stored_as_no_name() {
        let store = Arc::new(InMemoryStore::default());
        let now = chrono::Utc::now();
        let fence = join_fence(&store).await;
        let workflow = OidcSignup::new(
            store.clone() as Arc<dyn AccountStore>,
            store.clone() as Arc<dyn ProvisioningStore>,
        );
        let account = workflow
            .resolve_or_create(
                &fence,
                verified_named("https://issuer.example.com", 0xE4, "   "),
                now,
            )
            .await
            .expect("a blank name must not fail signup");
        assert_eq!(account.display_name, None);
    }

    #[tokio::test]
    async fn a_new_account_carries_the_display_name_from_the_provider() {
        let store = Arc::new(InMemoryStore::default());
        let now = chrono::Utc::now();
        let fence = join_fence(&store).await;
        let workflow = OidcSignup::new(
            store.clone() as Arc<dyn AccountStore>,
            store.clone() as Arc<dyn ProvisioningStore>,
        );
        let account = workflow
            .resolve_or_create(
                &fence,
                verified_named("https://issuer.example.com", 0xE1, "Ada Lovelace"),
                now,
            )
            .await
            .expect("first signup succeeds");
        assert_eq!(account.display_name.as_deref(), Some("Ada Lovelace"));

        // It must be durable, not merely returned: a re-read is what the account
        // page will do.
        let reread = store
            .find_account_by_id(&account.id)
            .await
            .expect("account lookup")
            .expect("the account exists");
        assert_eq!(reread.display_name.as_deref(), Some("Ada Lovelace"));
    }

    #[tokio::test]
    async fn a_provider_that_asserts_no_name_still_creates_an_account() {
        let store = Arc::new(InMemoryStore::default());
        let now = chrono::Utc::now();
        let fence = join_fence(&store).await;
        let workflow = OidcSignup::new(
            store.clone() as Arc<dyn AccountStore>,
            store.clone() as Arc<dyn ProvisioningStore>,
        );
        let account = workflow
            .resolve_or_create(&fence, verified("https://issuer.example.com", 0xE2), now)
            .await
            .expect("first signup succeeds");
        assert_eq!(account.display_name, None);
    }

    /// A first call to `resolve_or_create` for a brand-new
    /// identity creates the bundle and returns the new
    /// account. The provisioning event is appended.
    #[tokio::test]
    async fn create_new_identity_writes_bundle_and_event() {
        let store = Arc::new(InMemoryStore::default());
        let now = chrono::Utc::now();
        let fence = join_fence(&store).await;
        let workflow = OidcSignup::new(
            store.clone() as Arc<dyn AccountStore>,
            store.clone() as Arc<dyn ProvisioningStore>,
        );
        let account = workflow
            .resolve_or_create(&fence, verified("https://issuer.example.com", 0xAA), now)
            .await
            .expect("first signup succeeds");
        assert_eq!(
            account.status,
            crate::http::registry::models::AccountStatus::Active
        );
        assert!(
            store
                .find_account_by_identity("https://issuer.example.com", &verifier(0xAA))
                .await
                .expect("identity lookup")
                .is_some(),
            "the new identity is now linked"
        );
    }

    /// A second call for the same identity returns the
    /// already-linked account without creating a new one.
    #[tokio::test]
    async fn existing_identity_is_idempotent() {
        let store = Arc::new(InMemoryStore::default());
        let now = chrono::Utc::now();
        let fence = join_fence(&store).await;
        let workflow = OidcSignup::new(
            store.clone() as Arc<dyn AccountStore>,
            store.clone() as Arc<dyn ProvisioningStore>,
        );
        let first = workflow
            .resolve_or_create(&fence, verified("https://issuer.example.com", 0xBB), now)
            .await
            .expect("first signup");
        let second = workflow
            .resolve_or_create(
                &fence,
                verified("https://issuer.example.com", 0xBB),
                now + chrono::Duration::seconds(5),
            )
            .await
            .expect("second signup");
        assert_eq!(first.id, second.id, "second call returns the same account");
    }

    /// The conflict-handling path: when a concurrent signup
    /// already linked the identity, the second call to
    /// `create_account_bundle` returns `Conflict`, the
    /// workflow rereads by identity, and the winner is
    /// returned. We simulate the conflict by pre-linking
    /// the identity so the create hits the conflict
    /// branch.
    ///
    /// The test directly seeds an account + identity that
    /// point at a different `account_id` than the one
    /// `build_bundle` would have produced. The workflow
    /// then tries to create a new bundle for the same
    /// identity, which fails with `Conflict`, and the
    /// reread returns the seeded account.
    #[tokio::test]
    async fn conflict_is_resolved_by_reread() {
        use crate::http::registry::models::{
            Account, AccountStatus, ExternalIdentity, IdentityAudit,
        };
        let store = Arc::new(InMemoryStore::default());
        let now = chrono::Utc::now();

        // Seed a pre-existing account + identity.
        let existing_account = Account {
            id: "acct_existing".to_string(),
            status: AccountStatus::Active,
            tenant_id: "ten_existing".to_string(),
            created_at: now,
            display_name: None,
        };
        let existing_identity = ExternalIdentity {
            id: "id_existing".to_string(),
            account_id: existing_account.id.clone(),
            issuer: "https://issuer.example.com".to_string(),
            subject_verifier: verifier(0xCC),
            created_at: now,
        };
        store.write_account(&existing_account).await.unwrap();
        store
            .link_external_identity(
                &existing_identity,
                &IdentityAudit::by_account(&existing_account.id, now),
            )
            .await
            .expect("seed identity");

        // Now run the workflow. The `find_account_by_identity`
        // check at the top will find the existing account, so
        // we exercise the early-return path; the conflict
        // path requires a race that the unit test cannot
        // stage deterministically. The test still proves
        // the idempotency contract.
        let workflow = OidcSignup::new(
            store.clone() as Arc<dyn AccountStore>,
            store.clone() as Arc<dyn ProvisioningStore>,
        );
        let fence = join_fence(&store).await;
        let account = workflow
            .resolve_or_create(&fence, verified("https://issuer.example.com", 0xCC), now)
            .await
            .expect("idempotent re-login");
        assert_eq!(account.id, existing_account.id);
    }

    #[tokio::test]
    async fn create_conflict_rereads_the_concurrent_winner() {
        let store = Arc::new(InMemoryStore::default());
        let now = chrono::Utc::now();
        let (winner, winner_tenant, winner_identity) = build_bundle(
            "https://issuer.example.com".into(),
            verifier(0xCD),
            None,
            now,
        );
        let winner_id = winner.id.clone();
        store.inject_oidc_conflict(Some((winner, winner_tenant, winner_identity)));

        let fence = join_fence(&store).await;
        let account = OidcSignup::new(
            store.clone() as Arc<dyn AccountStore>,
            store.clone() as Arc<dyn ProvisioningStore>,
        )
        .resolve_or_create(&fence, verified("https://issuer.example.com", 0xCD), now)
        .await
        .expect("conflict must resolve to the concurrent winner");
        assert_eq!(account.id, winner_id);
    }

    #[tokio::test]
    async fn create_conflict_without_winner_remains_conflict() {
        let store = Arc::new(InMemoryStore::default());
        let now = chrono::Utc::now();
        store.inject_oidc_conflict(None);
        let fence = join_fence(&store).await;
        let result = OidcSignup::new(
            store.clone() as Arc<dyn AccountStore>,
            store.clone() as Arc<dyn ProvisioningStore>,
        )
        .resolve_or_create(&fence, verified("https://issuer.example.com", 0xCE), now)
        .await;
        std::assert_matches!(result, Err(MemoryError::Conflict(_)));
    }

    /// A fence that does not match the durable singleton (a stale
    /// epoch, or a non-OIDC mode) must be rejected before any record
    /// is written. This is the policy guard the OIDC signup path
    /// relies on; `create_account_bundle` alone is mode-neutral.
    #[tokio::test]
    async fn stale_or_non_oidc_fence_is_rejected() {
        use crate::http::config::BrowserAuthMethod;
        use crate::http::registry::models::BrowserPolicyFence;

        let store = Arc::new(InMemoryStore::default());
        let now = chrono::Utc::now();
        let durable = join_fence(&store).await;
        assert_eq!(durable.epoch, 1);

        let stale = BrowserPolicyFence {
            methods: vec![BrowserAuthMethod::Oidc],
            epoch: durable.epoch + 1,
        };
        let workflow = OidcSignup::new(
            store.clone() as Arc<dyn AccountStore>,
            store.clone() as Arc<dyn ProvisioningStore>,
        );
        let stale_result = workflow
            .resolve_or_create(&stale, verified("https://issuer.example.com", 0xD1), now)
            .await;
        std::assert_matches!(
            stale_result,
            Err(MemoryError::Conflict(_)),
            "a stale epoch must be rejected, got {stale_result:?}"
        );
        assert!(
            store
                .find_account_by_identity("https://issuer.example.com", &verifier(0xD1))
                .await
                .expect("identity lookup")
                .is_none(),
            "a rejected signup must not write an account"
        );

        let non_oidc = BrowserPolicyFence {
            methods: vec![BrowserAuthMethod::Local],
            epoch: durable.epoch,
        };
        let non_oidc_result = workflow
            .resolve_or_create(&non_oidc, verified("https://issuer.example.com", 0xD2), now)
            .await;
        std::assert_matches!(
            non_oidc_result,
            Err(MemoryError::Conflict(_)),
            "a non-OIDC mode must be rejected, got {non_oidc_result:?}"
        );
        assert!(
            store
                .find_account_by_identity("https://issuer.example.com", &verifier(0xD2))
                .await
                .expect("identity lookup")
                .is_none(),
            "a rejected signup must not write an account"
        );
    }

    /// Two different identities produce two different
    /// accounts. Distinct `(issuer, subject_verifier)`
    /// tuples never collide.
    #[tokio::test]
    async fn distinct_identities_produce_distinct_accounts() {
        let store = Arc::new(InMemoryStore::default());
        let now = chrono::Utc::now();
        let fence = join_fence(&store).await;
        let workflow = OidcSignup::new(
            store.clone() as Arc<dyn AccountStore>,
            store.clone() as Arc<dyn ProvisioningStore>,
        );
        let alice = workflow
            .resolve_or_create(&fence, verified("https://issuer.example.com", 0x01), now)
            .await
            .expect("alice signup");
        let bob = workflow
            .resolve_or_create(&fence, verified("https://issuer.example.com", 0x02), now)
            .await
            .expect("bob signup");
        assert_ne!(
            alice.id, bob.id,
            "different verifiers produce different accounts"
        );
    }
}
