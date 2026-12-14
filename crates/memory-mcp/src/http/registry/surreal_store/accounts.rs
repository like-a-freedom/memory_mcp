use super::tenants::lease_write_assignment;
use super::{SurrealRegistryStore, classify_deletion_error, decode_account, map_storage_error};
use crate::error::MemoryError;
use crate::http::registry::models::{
    Account, AccountStatus, BrowserPolicyFence, ExternalIdentity, SubjectVerifier, Tenant,
};
use crate::http::registry::storage::AccountStore;
use chrono::{DateTime, Utc};
use serde_json::json;

#[async_trait::async_trait]
impl AccountStore for SurrealRegistryStore {
    async fn find_account_by_id(&self, account_id: &str) -> Result<Option<Account>, MemoryError> {
        let rows = self
            .handle()
            .query_json(
                // `display_name` must be projected here: the projection names
                // the columns the decoder ever sees, so omitting it would store
                // the name and still read `None` back for every account.
                "SELECT id, status, tenant_id, created_at, display_name FROM type::table($table) WHERE id = type::record($table, $id) LIMIT 1",
                Some(json!({"table": "account", "id": account_id})),
            )
            .await
            .map_err(|err| map_storage_error("find_account_by_id", err))?;
        rows.into_iter()
            .next()
            .map(|row| decode_account(&row))
            .transpose()
    }

    async fn find_account_by_identity(
        &self,
        issuer: &str,
        subject_verifier: &SubjectVerifier,
    ) -> Result<Option<Account>, MemoryError> {
        let verifier_hex = hex::encode(subject_verifier.0);
        let rows = self
            .handle()
            .query_json(
                "SELECT account_id FROM type::table($table) WHERE issuer = $issuer AND subject_verifier = $verifier LIMIT 1",
                Some(json!({"table": "external_identity", "issuer": issuer, "verifier": verifier_hex})),
            )
            .await
            .map_err(|err| map_storage_error("find_account_by_identity", err))?;
        let Some(row) = rows.into_iter().next() else {
            return Ok(None);
        };
        let Some(account_id) = row.get("account_id").and_then(|v| v.as_str()) else {
            return Ok(None);
        };
        self.find_account_by_id(account_id).await
    }

    async fn write_account(&self, account: &Account) -> Result<(), MemoryError> {
        let status = serde_json::to_value(account.status)
            .map_err(|error| MemoryError::Storage(format!("encode account status: {error}")))?;
        // An absent display name binds NONE explicitly rather than null, which
        // SurrealDB refuses to coerce into an `option<string>`.
        let display_name_assignment = if account.display_name.is_some() {
            "display_name = $display_name"
        } else {
            "display_name = NONE"
        };
        self.handle()
            .query_json(
                &format!(
                    "UPSERT type::record($table, $id) SET id = $id, status = IF status = 'deleting' AND $status != 'deleting' THEN status ELSE $status END, tenant_id = $tenant_id, created_at = type::datetime($created_at), {display_name_assignment}"
                ),
                Some(json!({
                    "table": "account",
                    "id": account.id,
                    "status": status,
                    "tenant_id": account.tenant_id,
                    "created_at": account.created_at.to_rfc3339(),
                    "display_name": account.display_name.clone(),
                })),
            )
            .await
            .map_err(|err| map_storage_error("write_account", err))?;
        Ok(())
    }

    async fn transition_account_state(
        &self,
        account_id: &str,
        from: AccountStatus,
        to: AccountStatus,
    ) -> Result<(), MemoryError> {
        let from = serde_json::to_value(from)
            .map_err(|error| MemoryError::Storage(format!("encode account state: {error}")))?;
        let to = serde_json::to_value(to)
            .map_err(|error| MemoryError::Storage(format!("encode account state: {error}")))?;
        let rows = self
            .handle()
            .query_json(
                "UPDATE type::record($table, $id) SET status = $to WHERE status = $from AND NOT (status = 'deleting' AND $to != 'deleting') RETURN AFTER",
                Some(json!({"table": "account", "id": account_id, "from": from, "to": to})),
            )
            .await
            .map_err(|err| map_storage_error("transition account state", err))?;
        if rows.is_empty() {
            return Err(MemoryError::Conflict("account state CAS failed".into()));
        }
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
                "account and tenant relationship does not match".into(),
            ));
        }
        if let Some(identity) = identity
            && identity.account_id != account.id
        {
            return Err(MemoryError::Validation(
                "identity.account_id must equal account.id".into(),
            ));
        }
        let tenant_status = serde_json::to_value(tenant.status)
            .map_err(|error| MemoryError::Storage(format!("encode tenant status: {error}")))?;
        let account_status = serde_json::to_value(account.status)
            .map_err(|error| MemoryError::Storage(format!("encode account status: {error}")))?;
        let (lease_assignment, lease_vars) =
            lease_write_assignment(tenant.provisioning_lease.as_ref());
        let retry_stage_assignment = if tenant.retry_stage.is_some() {
            "retry_stage = $retry_stage"
        } else {
            "retry_stage = NONE"
        };
        // SurrealDB will not coerce a JSON null into an `option<string>`
        // ("Expected `none | string` but found `NULL`"), so an absent name
        // binds NONE explicitly rather than null — the same shape
        // `retry_stage_assignment` uses for the same reason.
        let display_name_assignment = if account.display_name.is_some() {
            "display_name = $display_name"
        } else {
            "display_name = NONE"
        };
        let mut script = format!(
            "BEGIN TRANSACTION; LET $existing_namespace = SELECT VALUE id FROM tenant WHERE namespace_binding.namespace = $namespace LIMIT 1; IF array::len($existing_namespace) > 0 {{ THROW 'namespace binding already exists'; }}; CREATE type::record('account', $account_id) SET id = $account_id, status = $account_status, tenant_id = $tenant_id, created_at = type::datetime($account_created_at), {display_name_assignment}; CREATE type::record('tenant', $tenant_record_id) SET id = $tenant_record_id, status = $tenant_status, namespace_binding = $binding, plan_version = $plan_version, schema_version = $schema_version, {retry_stage_assignment}, {lease_assignment}, created_at = type::datetime($tenant_created_at), version = $version;",
        );
        if identity.is_some() {
            script.push_str(" CREATE type::record('external_identity', $identity_id) SET id = $identity_id, issuer = $issuer, subject_verifier = $subject_verifier, account_id = $identity_account_id, created_at = type::datetime($identity_created_at);");
        }
        script.push_str(" COMMIT TRANSACTION;");
        let mut vars = json!({
            "account_id": account.id,
            "account_status": account_status,
            "tenant_id": account.tenant_id,
            "tenant_record_id": tenant.id,
            "tenant_status": tenant_status,
            "namespace": tenant.namespace_binding.namespace,
            "binding": tenant.namespace_binding,
            "plan_version": tenant.plan_version,
            "schema_version": tenant.schema_version,
            "retry_stage": tenant.retry_stage,
            "account_created_at": account.created_at.to_rfc3339(),
            // SurrealDB will not coerce JSON `null` into an `option<string>`
            // ("Expected `none | string` but found `NULL`"), so an absent name
            // must bind as a NONE value rather than a null.
            "display_name": account.display_name.clone(),
            "tenant_created_at": tenant.created_at.to_rfc3339(),
            "version": tenant.version,
        });
        if let (Some(vars), Some(lease_vars)) = (vars.as_object_mut(), lease_vars.as_object()) {
            vars.extend(lease_vars.clone());
        }
        if let Some(identity) = identity {
            let Some(object) = vars.as_object_mut() else {
                return Err(MemoryError::Storage(
                    "account bundle query variables are not an object".into(),
                ));
            };
            object.insert("identity_id".into(), json!(identity.id));
            object.insert("issuer".into(), json!(identity.issuer));
            object.insert(
                "subject_verifier".into(),
                json!(hex::encode(identity.subject_verifier.0)),
            );
            object.insert("identity_account_id".into(), json!(identity.account_id));
            object.insert(
                "identity_created_at".into(),
                json!(identity.created_at.to_rfc3339()),
            );
        }
        self.handle()
            .query_json(&script, Some(vars))
            .await
            .map_err(|error| map_storage_error("create account bundle", error))?;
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
        let account_status = serde_json::to_value(account.status)
            .map_err(|error| MemoryError::Storage(format!("encode account status: {error}")))?;
        let tenant_status = serde_json::to_value(tenant.status)
            .map_err(|error| MemoryError::Storage(format!("encode tenant status: {error}")))?;
        let (lease_assignment, lease_vars) =
            lease_write_assignment(tenant.provisioning_lease.as_ref());
        let retry_stage_assignment = if tenant.retry_stage.is_some() {
            "retry_stage = $retry_stage"
        } else {
            "retry_stage = NONE"
        };
        // An absent display name binds NONE explicitly: SurrealDB will not
        // coerce a JSON null into an `option<string>`.
        let display_name_assignment = if account.display_name.is_some() {
            "display_name = $display_name"
        } else {
            "display_name = NONE"
        };
        let script = format!(
            "BEGIN TRANSACTION;
            LET $policy = (SELECT mode, epoch, methods FROM browser_auth_policy LIMIT 2);
            IF array::len($policy) != 1 {{ THROW 'no_policy'; }};
            IF NOT ('oidc' IN $policy[0].methods ?? [$policy[0].mode]) {{ THROW 'mode_mismatch'; }};
            IF $policy[0].epoch != $expected_epoch {{ THROW 'epoch_mismatch'; }};
            CREATE type::record('account', $account_id) SET id = $account_id, status = $account_status, tenant_id = $tenant_id, created_at = type::datetime($account_created_at), {display_name_assignment};
            CREATE type::record('tenant', $tenant_record_id) SET id = $tenant_record_id, status = $tenant_status, namespace_binding = $binding, plan_version = $plan_version, schema_version = $schema_version, {retry_stage_assignment}, {lease_assignment}, created_at = type::datetime($tenant_created_at), version = $version;
            CREATE type::record('external_identity', $identity_id) SET id = $identity_id, issuer = $issuer, subject_verifier = $subject_verifier, account_id = $identity_account_id, created_at = type::datetime($identity_created_at);
            COMMIT TRANSACTION;",
        );
        let mut vars = json!({
            "expected_epoch": policy.epoch,
            "account_id": account.id,
            "account_status": account_status,
            "tenant_id": account.tenant_id,
            "tenant_record_id": tenant.id,
            "tenant_status": tenant_status,
            "namespace": tenant.namespace_binding.namespace,
            "binding": tenant.namespace_binding,
            "plan_version": tenant.plan_version,
            "schema_version": tenant.schema_version,
            "retry_stage": tenant.retry_stage,
            "account_created_at": account.created_at.to_rfc3339(),
            // SurrealDB will not coerce JSON `null` into an `option<string>`
            // ("Expected `none | string` but found `NULL`"), so an absent name
            // must bind as a NONE value rather than a null.
            "display_name": account.display_name.clone(),
            "tenant_created_at": tenant.created_at.to_rfc3339(),
            "version": tenant.version,
            "identity_id": identity.id,
            "issuer": identity.issuer,
            "subject_verifier": hex::encode(identity.subject_verifier.0),
            "identity_account_id": identity.account_id,
            "identity_created_at": identity.created_at.to_rfc3339(),
        });
        if let (Some(vars), Some(lease_vars)) = (vars.as_object_mut(), lease_vars.as_object()) {
            vars.extend(lease_vars.clone());
        }
        self.handle()
            .query_json(&script, Some(vars))
            .await
            .map_err(|error| map_storage_error("create OIDC account bundle", error))?;
        Ok(())
    }

    #[cfg(feature = "control-plane")]
    async fn begin_account_deletion(
        &self,
        verifier: &str,
        account_id: &str,
        session_id: &str,
        now: DateTime<Utc>,
    ) -> Result<(), MemoryError> {
        let script = "BEGIN TRANSACTION; \
            LET $challenge = SELECT * FROM deletion_challenge \
                WHERE verifier = $verifier AND account_id = $account_id \
                AND session_id = $session_id AND consumed_at IS NONE \
                AND expires_at > type::datetime($now) LIMIT 1; \
            IF array::len($challenge) = 0 { THROW 'deletion challenge is invalid or expired'; }; \
            LET $account = UPDATE type::record('account', $account_id) \
                SET status = 'deleting', \
                    deletion_challenge_id = <string> record::id($challenge[0].id), \
                    deletion_started_at = type::datetime($now) \
                WHERE status = 'active' RETURN AFTER; \
            IF array::len($account) = 0 { THROW 'account is not active'; }; \
            LET $tenant = UPDATE type::record('tenant', $account[0].tenant_id) \
                SET status = 'deleting', \
                    deletion_started_at = type::datetime($now), \
                    provisioning_lease = NONE, \
                    version = version + 1 \
                WHERE status IN ['reserved', 'namespace_creating', 'migrating', 'ready', 'suspended', 'failed', 'deleting'] \
                RETURN AFTER; \
            IF array::len($tenant) = 0 { THROW 'tenant deletion tombstone is already purged or missing'; }; \
            UPDATE api_key SET status = 'revoked', version = version + 1 \
                WHERE account_id = $account_id AND status = 'active'; \
            DELETE FROM control_plane_session WHERE account_id = $account_id; \
            LET $consumed = UPDATE deletion_challenge \
                SET consumed_at = type::datetime($now) \
                WHERE verifier = $verifier AND account_id = $account_id \
                AND session_id = $session_id AND consumed_at IS NONE \
                AND expires_at > type::datetime($now) RETURN AFTER; \
            IF array::len($consumed) = 0 { THROW 'deletion challenge was consumed concurrently'; }; \
            CREATE type::record('audit_event', $audit_id) SET \
                account_id = $account_id, actor_kind = 'account', \
                actor_principal = $account_id, action = 'account_deletion_started', \
                occurred_at = type::datetime($now), correlation_id = $audit_id; \
            COMMIT TRANSACTION;";
        let result = self
            .handle()
            .query_json(
                script,
                Some(json!({
                    "verifier": verifier,
                    "account_id": account_id,
                    "session_id": session_id,
                    "now": now.to_rfc3339(),
                    "audit_id": format!("deletion_start_{account_id}"),
                })),
            )
            .await;
        match result {
            Ok(_) => Ok(()),
            Err(error) => Err(classify_deletion_error(error)),
        }
    }
}
