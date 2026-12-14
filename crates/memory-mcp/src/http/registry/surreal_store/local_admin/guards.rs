use crate::service::local_admin::contracts::AdminFence;
use serde_json::{Map, Value, json};

/// The browser-auth policy guard, shared by every local-admin statement that
/// reads or mutates under a policy fence.
///
/// It is a two-statement fragment and, inside a transaction, occupies result
/// indices 1 and 2 (index 0 is the opening `BEGIN TRANSACTION`); the first
/// method-specific statement is index 3. Each method that interpolates it here
/// says so in its own doc comment, because the index arithmetic is what callers
/// decode against.
///
/// The check is deliberately two statements rather than one. At the eight
/// transaction sites the read must be in the same snapshot as the write that
/// follows, and the throw must abort the transaction; checking the epoch in
/// Rust first would leave a window between the check and the commit in which
/// the policy epoch could advance. (`inspect_challenge` uses this fragment
/// standalone, and its comment there explains why the snapshot argument does not
/// apply to it — but it still uses the same rule, so an inspection and a
/// mutation can never disagree about which epoch is current.)
/// `BrowserPolicyStore` has no read method for exactly this reason — its two
/// methods are both writes, and calling either to validate would mutate the
/// policy. This fragment is the only way to read the row under the fence.
///
/// It is the *local* half of the fence. The OIDC half is a different constant,
/// `OIDC_POLICY_GUARD`, which tests for `oidc` rather than `local` and runs as
/// three statements; the two are not interchangeable and are not unified.
pub(super) const POLICY_GUARD: &str = r#"
LET $guard_policy = (SELECT epoch, mode, methods FROM browser_auth_policy LIMIT 2);
IF array::len($guard_policy) != 1 OR NOT ('local' IN $guard_policy[0].methods ?? [$guard_policy[0].mode]) OR $guard_policy[0].epoch != $epoch { THROW 'policy_stale'; };
"#;

/// The full mutation guard: the policy fence, then the presented admin, the
/// presented session, and the two conflict writes.
///
/// A constant 8-statement fragment, so within any guarded mutation transaction it
/// occupies result indices 1..=8 (index 0 is the opening `BEGIN TRANSACTION`) and
/// the first method-specific statement is index 9. The two `UPDATE`s touch the
/// admin `version` and the session row so a concurrent recovery, logout or
/// rotation aborts the transaction. The session touch matches every live
/// session, including the final 30 minutes of absolute lifetime, and caps the
/// idle deadline at the absolute one.
///
/// It is [`POLICY_GUARD`] — the same two statements the read-only methods
/// interpolate — followed by the admin and session checks, which those methods
/// cannot use: they bind no `$admin_id`, `$generation` or `$session_verifier`.
pub(super) const MUTATION_GUARD: &str = r#"
LET $guard_policy = (SELECT epoch, mode, methods FROM browser_auth_policy LIMIT 2);
IF array::len($guard_policy) != 1 OR NOT ('local' IN $guard_policy[0].methods ?? [$guard_policy[0].mode]) OR $guard_policy[0].epoch != $epoch { THROW 'policy_stale'; };
LET $guard_admin = (SELECT state, credential_generation FROM local_admin WHERE id = type::record('local_admin', $admin_id) LIMIT 1);
IF array::len($guard_admin) = 0 OR $guard_admin[0].state != 'active' OR $guard_admin[0].credential_generation != $generation { THROW 'admin_stale'; };
LET $guard_session = (SELECT id FROM local_admin_session WHERE cookie_verifier = $session_verifier AND admin_id = $admin_id AND credential_generation = $generation AND mode_epoch = $epoch AND revoked_at IS NONE AND idle_expiry > time::now() AND absolute_expiry > time::now() AND auth_time > time::now() - 600s LIMIT 1);
IF array::len($guard_session) = 0 { THROW 'session_invalid'; };
UPDATE type::record('local_admin', $admin_id) SET version = version + 1, updated_at = time::now();
UPDATE local_admin_session SET idle_expiry = IF absolute_expiry > time::now() + 1800s { time::now() + 1800s } ELSE { absolute_expiry } WHERE cookie_verifier = $session_verifier AND revoked_at IS NONE;
"#;

/// Bind the guard parameters shared by every guarded mutation.
fn guarded_vars(fence: &AdminFence) -> Map<String, Value> {
    let mut vars = Map::new();
    vars.insert("epoch".into(), json!(fence.policy.epoch));
    vars.insert("admin_id".into(), json!(fence.admin_id.clone()));
    vars.insert("generation".into(), json!(fence.credential_generation));
    vars.insert("session_verifier".into(), json!(fence.session_id.clone()));
    vars
}

/// Guard variables plus method-specific parameters.
pub(super) fn with_guard(fence: &AdminFence, extra: Value) -> Value {
    let mut vars = guarded_vars(fence);
    if let Value::Object(extra) = extra {
        vars.extend(extra);
    }
    Value::Object(vars)
}
