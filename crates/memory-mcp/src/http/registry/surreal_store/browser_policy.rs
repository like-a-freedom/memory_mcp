use super::{SurrealRegistryStore, map_storage_error, required_u64, thrown_token};
use crate::error::MemoryError;
use crate::http::config::BrowserAuthMethod;
use crate::http::registry::models::BrowserPolicyFence;
use crate::http::registry::models::policy_methods_from_row;
use crate::http::registry::storage::BrowserPolicyStore;
use crate::service::local_admin::contracts::LocalKeyFingerprints;
use serde_json::json;

#[async_trait::async_trait]
impl BrowserPolicyStore for SurrealRegistryStore {
    #[cfg(feature = "control-plane")]
    async fn reconcile_browser_policy(
        &self,
        desired: &[BrowserAuthMethod],
        local: Option<LocalKeyFingerprints>,
    ) -> Result<BrowserPolicyFence, MemoryError> {
        if local.is_some() != desired.contains(&BrowserAuthMethod::Local) {
            return Err(MemoryError::Storage(
                "local fingerprints must be supplied exactly when the local method is enabled"
                    .into(),
            ));
        }
        // Statement order: `BEGIN`(0) `LET`(1) `IF`(2) `IF`(3) `LET`(4)
        // `IF`(5) `IF`(6) `IF`(7) `UPDATE`(8) `SELECT`(9) `COMMIT`(10). Result
        // index 9 is the policy readback. `array::includes` is not in this
        // build's function registry, so membership is the `IN` operator; `??`
        // reads a legacy row's `mode` as its one-method set.
        //
        // The fingerprint statements are guarded on `$writes_local` rather than
        // written unconditionally: a `NULL` parameter does not coerce into the
        // `option<string>` columns, and an absent method's parameters are never
        // bound at all.
        let canonical_desired = BrowserAuthMethod::canonical_set(desired);
        let sql = "
            BEGIN TRANSACTION;
            LET $existing = (SELECT mode, epoch, methods, local_session_fingerprint, local_csrf_fingerprint FROM browser_auth_policy LIMIT 2);
            IF array::len($existing) = 0 {
                CREATE browser_auth_policy SET
                    mode = $desired[0],
                    methods = $desired,
                    epoch = 1,
                    version = 1,
                    created_at = time::now(),
                    updated_at = time::now();
            };
            IF array::len($existing) > 1 { THROW 'policy_ambiguous'; };
            LET $methods = $existing[0].methods ?? [$existing[0].mode];
            IF ('local' IN $methods AND NOT ('local' IN $desired)) OR ('oidc' IN $methods AND NOT ('oidc' IN $desired)) { THROW 'policy_removal'; };
            IF $writes_local AND 'local' IN $methods AND ($existing[0].local_session_fingerprint != $session_fingerprint OR $existing[0].local_csrf_fingerprint != $csrf_fingerprint) { THROW 'policy_key_mismatch'; };
            IF $writes_local { UPDATE browser_auth_policy SET local_session_fingerprint = $session_fingerprint, local_csrf_fingerprint = $csrf_fingerprint; };
            UPDATE browser_auth_policy SET methods = $desired, updated_at = time::now();
            SELECT mode, epoch, methods FROM browser_auth_policy LIMIT 2;
            COMMIT TRANSACTION;";
        let mut params = json!({
            "desired": canonical_desired
                .iter()
                .map(|method| method.as_str())
                .collect::<Vec<_>>(),
            "writes_local": local.is_some(),
        });
        if let Some(fingerprints) = local {
            params["session_fingerprint"] = json!(hex::encode(fingerprints.session));
            params["csrf_fingerprint"] = json!(hex::encode(fingerprints.csrf));
        }
        let rows = self
            .handle()
            .query_json_at(sql, Some(params), 9)
            .await
            .map_err(|error| {
                match thrown_token(&error, &["policy_removal", "policy_key_mismatch"]) {
                Some("policy_removal") => MemoryError::Conflict(
                    "this deployment's durable browser-auth policy enables a method that the \
                     configuration omits; removing a method is an explicit operation, not a \
                     startup reconciliation"
                        .into(),
                ),
                Some(_) => MemoryError::Conflict(
                    "the local administrator's key fingerprints do not match the durable policy; \
                     MEMORY_MCP_HTTP_SESSION_KEY and MEMORY_MCP_HTTP_CSRF_KEY must be the keys \
                     the policy was created with"
                        .into(),
                ),
                None => map_storage_error("reconcile browser policy", error),
            }
            })?;
        let Some(row) = rows.into_iter().next() else {
            return Err(MemoryError::Storage(
                "reconcile_browser_policy returned no rows".into(),
            ));
        };
        let methods = policy_methods_from_row(&row).ok_or_else(|| {
            MemoryError::Storage(
                "policy row carries neither an enabled-method set nor a recognized mode".into(),
            )
        })?;
        for method in canonical_desired {
            if !methods.contains(&method) {
                return Err(MemoryError::Storage(format!(
                    "policy row does not enable '{}'",
                    method.as_str()
                )));
            }
        }
        let epoch = required_u64(&row, "epoch")?;
        Ok(BrowserPolicyFence { methods, epoch })
    }

    /// ADR-0057 removal, as one transaction: the narrowed set, the advanced
    /// epoch and the operator-action audit row commit together or not at all.
    ///
    /// Statement order: `BEGIN`(0) `LET`(1) `IF`(2) `IF`(3) `LET`(4) `IF`(5)
    /// `IF`(6) `UPDATE`(7) `CREATE`(8) `SELECT`(9) `COMMIT`(10). Result index 9
    /// is the policy readback.
    ///
    /// The set left behind is derived in Rust and passed in as `$remaining`,
    /// with the statement asserting that the same method is present in
    /// `$methods`. For a two-method universe the two conditions together are
    /// exactly "the stored set minus `$method`": the stored set holds `$method`
    /// and the other method, so what remains is the other method. Expressing it
    /// this way avoids `array::filter`/`array::difference`, which are not in this
    /// build's function registry.
    ///
    /// `mode` — the pre-048 column — is left as it was, exactly as
    /// `reconcile_browser_policy` leaves it: `methods` is authoritative and `mode`
    /// is read only as the fallback for a row that predates it.
    #[cfg(feature = "control-plane")]
    async fn remove_browser_auth_method(
        &self,
        method: BrowserAuthMethod,
    ) -> Result<BrowserPolicyFence, MemoryError> {
        let remaining = match method {
            BrowserAuthMethod::Local => BrowserAuthMethod::Oidc,
            BrowserAuthMethod::Oidc => BrowserAuthMethod::Local,
        };
        // One id names the operation, and it is the audit row's durable id: a
        // derived id would collide when a method is removed, restored by
        // configuration, and removed again.
        let operation_id = uuid::Uuid::new_v4().to_string();
        let sql = "
            BEGIN TRANSACTION;
            LET $existing = (SELECT mode, epoch, methods FROM browser_auth_policy LIMIT 2);
            IF array::len($existing) = 0 { THROW 'policy_absent'; };
            IF array::len($existing) > 1 { THROW 'policy_ambiguous'; };
            LET $methods = $existing[0].methods ?? [$existing[0].mode];
            IF NOT ($method IN $methods) { THROW 'method_not_enabled'; };
            IF NOT ($remaining[0] IN $methods) { THROW 'policy_would_be_empty'; };
            UPDATE browser_auth_policy SET methods = $remaining, epoch = epoch + 1, updated_at = time::now();
            CREATE type::record('local_admin_audit', $operation_id) SET
                id = $operation_id,
                event_time = time::now(),
                actor_kind = 'cli',
                actor_id = 'local_admin_cli',
                action = 'auth_method_removed',
                target_admin_id = NONE,
                target_account_id = NONE,
                target_tenant_id = NONE,
                target_key_id = NONE,
                target_method = $method,
                outcome = 'success',
                request_id = $operation_id;
            SELECT mode, epoch, methods FROM browser_auth_policy LIMIT 1;
            COMMIT TRANSACTION;";
        let rows = self
            .handle()
            .query_json_at(
                sql,
                Some(json!({
                    "method": method.as_str(),
                    "remaining": [remaining.as_str()],
                    "operation_id": operation_id,
                })),
                9,
            )
            .await
            .map_err(|error| {
                match thrown_token(
                    &error,
                    &[
                        "policy_absent",
                        "policy_ambiguous",
                        "method_not_enabled",
                        "policy_would_be_empty",
                    ],
                ) {
                    Some("method_not_enabled") => MemoryError::Conflict(format!(
                        "browser authentication method '{}' is not enabled by the durable policy",
                        method.as_str()
                    )),
                    Some("policy_would_be_empty") => MemoryError::Conflict(
                        "removing this method would leave no browser authentication method".into(),
                    ),
                    Some(_) => MemoryError::Storage(
                        "the durable browser-auth policy is absent or ambiguous; refusing to \
                         remove a method from a row that is not exactly one policy"
                            .into(),
                    ),
                    None => map_storage_error("remove browser auth method", error),
                }
            })?;
        let Some(row) = rows.into_iter().next() else {
            return Err(MemoryError::Storage(
                "remove_browser_auth_method returned no rows".into(),
            ));
        };
        let methods = policy_methods_from_row(&row).ok_or_else(|| {
            MemoryError::Storage(
                "policy row carries neither an enabled-method set nor a recognized mode".into(),
            )
        })?;
        let epoch = required_u64(&row, "epoch")?;
        Ok(BrowserPolicyFence { methods, epoch })
    }
}
