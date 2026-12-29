use super::{
    SurrealRegistryStore, classify_deletion_error, decode_tenant, encoded_status,
    map_storage_error, returned_version,
};
use crate::error::MemoryError;
use crate::http::registry::models::{ProvisioningLeaseState, Tenant, TenantStatus};
use crate::http::registry::storage::{LeaseFence, TenantStore};
use chrono::{DateTime, Utc};
use serde_json::{Value, json};

/// SurrealQL `SET` assignment plus query variables for writing a
/// tenant's `provisioning_lease`. Nested datetimes inside a FLEXIBLE
/// object are not coerced from bound strings by the schema, so every
/// datetime uses an explicit `type::datetime` cast, matching every
/// other datetime write in this store.
pub(super) fn lease_write_assignment(lease: Option<&ProvisioningLeaseState>) -> (String, Value) {
    match lease {
        None => ("provisioning_lease = NONE".to_owned(), json!({})),
        Some(lease) => (
            "provisioning_lease = { owner_id: $lease_owner_id, lease_id: $lease_id, \
             fencing_generation: $lease_fencing_generation, \
             expires_at: type::datetime($lease_expires_at), \
             heartbeat_at: type::datetime($lease_heartbeat_at) }"
                .to_owned(),
            json!({
                "lease_owner_id": lease.owner_id,
                "lease_id": lease.lease_id,
                "lease_fencing_generation": lease.fencing_generation,
                "lease_expires_at": lease.expires_at.to_rfc3339(),
                "lease_heartbeat_at": lease.heartbeat_at.to_rfc3339(),
            }),
        ),
    }
}

/// What a transition writes to `retry_stage`, given the pair it moves between.
///
/// A `Failed` tenant is only retryable if it remembers the stage it failed in:
/// both retry paths re-enter that stage, and the table admits `Failed` only to
/// `NamespaceCreating` and `Migrating`. Recording it in the same compare-and-set
/// that performs the transition is what makes the two agree — a worker that
/// fails between the stages and an operator who retries later both leave and
/// read a record that names the same stage.
///
/// Only the move *into* `Failed` records one, and only from a working stage.
/// Every other transition clears it, so the column never carries a stage from a
/// failure the tenant has since moved past.
///
/// The SQL fragment and bound value a transition writes to `retry_stage`.
///
/// The fragment is text rather than a bound value because the column is
/// `Option<TenantStatus>` and SurrealDB will not coerce a bound `NULL` into
/// it — it wants the literal `NONE`, which no `$parameter` can carry. The
/// tenant writes above build the same two-valued pair.
fn retry_stage_value(from: TenantStatus, to: TenantStatus) -> (String, String) {
    let records_the_stage = to == TenantStatus::Failed
        && matches!(
            from,
            TenantStatus::NamespaceCreating | TenantStatus::Migrating
        );
    if records_the_stage {
        (
            "retry_stage = $retry_stage".to_owned(),
            encoded_status(from, "tenant retry stage").unwrap_or_default(),
        )
    } else {
        ("retry_stage = NONE".to_owned(), String::new())
    }
}

#[async_trait::async_trait]
impl TenantStore for SurrealRegistryStore {
    async fn find_tenant_by_account(
        &self,
        account_id: &str,
    ) -> Result<Option<Tenant>, MemoryError> {
        let rows = self
            .handle()
            .query_json(
                "SELECT tenant_id FROM type::table($table) WHERE id = type::record($table, $id) LIMIT 1",
                Some(json!({"table": "account", "id": account_id})),
            )
            .await
            .map_err(|err| map_storage_error("find_tenant_by_account", err))?;
        let tenant_id = rows.into_iter().next().and_then(|v| {
            v.get("tenant_id")
                .and_then(|t| t.as_str().map(|s| s.to_string()))
        });
        let Some(tenant_id) = tenant_id else {
            return Ok(None);
        };
        self.find_tenant_by_id(&tenant_id).await
    }

    async fn find_tenant_by_id(&self, tenant_id: &str) -> Result<Option<Tenant>, MemoryError> {
        let rows = self
            .handle()
            .query_json(
                "SELECT * FROM type::table($table) WHERE id = type::record($table, $id) LIMIT 1",
                Some(json!({"table": "tenant", "id": tenant_id})),
            )
            .await
            .map_err(|err| map_storage_error("find_tenant_by_id", err))?;
        rows.into_iter()
            .next()
            .map(|row| decode_tenant(&row))
            .transpose()
    }

    async fn write_tenant(&self, tenant: &Tenant) -> Result<(), MemoryError> {
        let status = serde_json::to_value(tenant.status)
            .map_err(|error| MemoryError::Storage(format!("encode tenant status: {error}")))?;
        let retry_stage_assignment = if tenant.retry_stage.is_some() {
            "retry_stage = $retry_stage"
        } else {
            "retry_stage = NONE"
        };
        let (lease_assignment, lease_vars) =
            lease_write_assignment(tenant.provisioning_lease.as_ref());
        let sql = format!(
            "UPSERT type::record($table, $id) SET id = $id, status = IF status = 'purged' AND $status != 'purged' THEN status ELSE $status END, namespace_binding = IF namespace_binding IS NONE THEN $binding ELSE namespace_binding END, plan_version = $plan_version, schema_version = $schema_version, {retry_stage_assignment}, {lease_assignment}, created_at = type::datetime($created_at), version = $version"
        );
        self.handle()
            .query_json(&sql, {
                let mut vars = json!({
                    "table": "tenant",
                    "id": tenant.id,
                    "status": status,
                    "binding": tenant.namespace_binding,
                    "plan_version": tenant.plan_version,
                    "schema_version": tenant.schema_version,
                    "retry_stage": tenant.retry_stage,
                    "created_at": tenant.created_at.to_rfc3339(),
                    "version": tenant.version,
                });
                if let (Some(vars), Some(lease_vars)) =
                    (vars.as_object_mut(), lease_vars.as_object())
                {
                    vars.extend(lease_vars.clone());
                }
                Some(vars)
            })
            .await
            .map_err(|err| map_storage_error("write_tenant", err))?;
        Ok(())
    }

    async fn update_tenant_state(
        &self,
        tenant_id: &str,
        expected_version: u64,
        from: TenantStatus,
        to: TenantStatus,
    ) -> Result<u64, MemoryError> {
        let from_str = encoded_status(from, "tenant state")?;
        let to_str = encoded_status(to, "tenant state")?;
        let (retry_stage, retry_stage_value) = retry_stage_value(from, to);
        let rows = self
            .handle()
            .query_json(
                &format!(
                    "UPDATE type::record($table, $id) SET status = $to, version = version + 1, \
                     {retry_stage} \
                     WHERE version = $expected AND status = $from RETURN AFTER"
                ),
                Some(json!({
                    "table": "tenant",
                    "id": tenant_id,
                    "to": to_str,
                    "expected": expected_version,
                    "from": from_str,
                    "retry_stage": retry_stage_value,
                })),
            )
            .await
            .map_err(|err| map_storage_error("update_tenant_state", err))?;
        if rows.is_empty() {
            return Err(MemoryError::Conflict(format!(
                "tenant {tenant_id} state CAS failed"
            )));
        }
        let new_version = returned_version(&rows, "update_tenant_state")?;
        Ok(new_version)
    }

    async fn update_tenant_state_fenced(
        &self,
        tenant_id: &str,
        expected_version: u64,
        from: TenantStatus,
        to: TenantStatus,
        lease: &LeaseFence<'_>,
    ) -> Result<u64, MemoryError> {
        let from_str = encoded_status(from, "tenant state")?;
        let to_str = encoded_status(to, "tenant state")?;
        let (retry_stage, retry_stage_value) = retry_stage_value(from, to);
        let rows = self
            .handle()
            .query_json(
                &format!(
                    "UPDATE type::record($table, $id) SET status = $to, version = version + 1, \
                     {retry_stage} \
                     WHERE version = $expected AND status = $from \
                     AND provisioning_lease.owner_id = $owner \
                     AND provisioning_lease.lease_id = $lease \
                     AND provisioning_lease.fencing_generation = $gen \
                     AND provisioning_lease.expires_at > time::now() \
                     RETURN AFTER"
                ),
                Some(json!({
                    "table": "tenant",
                    "id": tenant_id,
                    "to": to_str,
                    "expected": expected_version,
                    "from": from_str,
                    "retry_stage": retry_stage_value,
                    "owner": lease.owner_id,
                    "lease": lease.lease_id,
                    "gen": lease.fencing_generation,
                })),
            )
            .await
            .map_err(|err| map_storage_error("update_tenant_state_fenced", err))?;
        if rows.is_empty() {
            return Err(MemoryError::Conflict(format!(
                "tenant {tenant_id} fenced CAS failed"
            )));
        }
        let new_version = returned_version(&rows, "update_tenant_state_fenced")?;
        Ok(new_version)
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
        let rows = self
            .handle()
            .query_json(
                "UPDATE type::record($table, $id) SET schema_version = $new, version = version + 1 \
                 WHERE version = $expected \
                 AND provisioning_lease.owner_id = $owner \
                 AND provisioning_lease.lease_id = $lease \
                 AND provisioning_lease.fencing_generation = $gen \
                 AND provisioning_lease.expires_at > time::now() \
                 RETURN AFTER",
                Some(json!({
                    "table": "tenant",
                    "id": tenant_id,
                    "new": new_schema_version,
                    "expected": expected_version,
                    "owner": lease_owner_id,
                    "lease": lease_id,
                    "gen": fencing_generation,
                })),
            )
            .await
            .map_err(|err| map_storage_error("update_tenant_schema_version_fenced", err))?;
        if rows.is_empty() {
            return Err(MemoryError::Conflict(format!(
                "tenant {tenant_id} schema-version fenced CAS failed"
            )));
        }
        let new_version = returned_version(&rows, "update_tenant_schema_version_fenced")?;
        Ok(new_version)
    }

    async fn update_ready_tenant_schema_version(
        &self,
        tenant_id: &str,
        expected_version: u64,
        expected_schema_version: u32,
        new_schema_version: u32,
    ) -> Result<u64, MemoryError> {
        if new_schema_version < expected_schema_version {
            return Err(MemoryError::Validation(
                "ready tenant schema version cannot move backwards".to_owned(),
            ));
        }
        let rows = self
            .handle()
            .query_json(
                "UPDATE type::record($table, $id) SET schema_version = $new, version = version + 1 \
                 WHERE status = 'ready' AND version = $expected AND schema_version = $current \
                 RETURN AFTER",
                Some(json!({
                    "table": "tenant",
                    "id": tenant_id,
                    "new": new_schema_version,
                    "current": expected_schema_version,
                    "expected": expected_version,
                })),
            )
            .await
            .map_err(|err| map_storage_error("update_ready_tenant_schema_version", err))?;
        if rows.is_empty() {
            return Err(MemoryError::Conflict(format!(
                "tenant {tenant_id} ready schema-version CAS failed"
            )));
        }
        returned_version(&rows, "update_ready_tenant_schema_version")
    }

    async fn list_tenants(&self, limit: usize) -> Result<Vec<Tenant>, MemoryError> {
        let rows = self
            .handle()
            .query_json(
                "SELECT * FROM tenant ORDER BY id LIMIT $limit",
                Some(json!({"limit": limit})),
            )
            .await
            .map_err(|error| map_storage_error("list tenants", error))?;
        rows.into_iter().map(|row| decode_tenant(&row)).collect()
    }

    async fn list_ready_tenants(
        &self,
        cursor: Option<&str>,
        limit: usize,
    ) -> Result<Vec<Tenant>, MemoryError> {
        let rows = self
            .handle()
            .query_json(
                "SELECT * FROM tenant \
                 WHERE status = 'ready' \
                 AND ($cursor IS NONE OR id > type::record('tenant', $cursor)) \
                 ORDER BY id LIMIT $limit",
                Some(json!({"cursor": cursor, "limit": limit})),
            )
            .await
            .map_err(|error| map_storage_error("list ready tenants", error))?;
        rows.into_iter().map(|row| decode_tenant(&row)).collect()
    }

    #[cfg(feature = "control-plane")]
    async fn has_pending_deletions(&self) -> Result<bool, MemoryError> {
        let rows = self
            .handle()
            .query_json(
                "SELECT id FROM tenant WHERE status = 'deleting' LIMIT 1",
                None,
            )
            .await
            .map_err(|error| map_storage_error("read deletion recovery status", error))?;
        Ok(!rows.is_empty())
    }

    #[cfg(feature = "control-plane")]
    async fn has_stalled_deletions(
        &self,
        now: DateTime<Utc>,
        cutoff: DateTime<Utc>,
    ) -> Result<bool, MemoryError> {
        let rows = self.handle().query_json(
            "SELECT id FROM tenant WHERE status = 'deleting' AND deletion_started_at <= type::datetime($cutoff) AND (provisioning_lease IS NONE OR provisioning_lease.expires_at <= type::datetime($now)) LIMIT 1",
            Some(json!({"now": now.to_rfc3339(), "cutoff": cutoff.to_rfc3339()})),
        ).await.map_err(|error| map_storage_error("read stalled deletion recovery", error))?;
        Ok(!rows.is_empty())
    }

    async fn list_deleting_tenants(
        &self,
        limit: usize,
        now: DateTime<Utc>,
    ) -> Result<Vec<Tenant>, MemoryError> {
        let rows = self
            .handle()
            .query_json(
                "SELECT * FROM tenant WHERE status = 'deleting' \
                 AND (provisioning_lease IS NONE OR provisioning_lease.expires_at <= type::datetime($now)) \
                 ORDER BY id LIMIT $limit",
                Some(json!({"limit": limit, "now": now.to_rfc3339()})),
            )
            .await
            .map_err(|error| map_storage_error("list deleting tenants", error))?;
        rows.into_iter().map(|row| decode_tenant(&row)).collect()
    }

    #[cfg(feature = "control-plane")]
    async fn begin_operator_deletion(
        &self,
        tenant_id: &str,
        actor: &str,
        now: DateTime<Utc>,
    ) -> Result<(), MemoryError> {
        let audit_id = format!("operator_deletion_{tenant_id}");
        let script = "BEGIN TRANSACTION; \
            LET $tenant = SELECT * FROM tenant WHERE id = type::record('tenant', $tenant_id) LIMIT 1; \
            IF array::len($tenant) = 0 { THROW 'tenant not found'; }; \
            IF $tenant[0].status = 'purged' { THROW 'tenant is already purged'; }; \
            LET $account_record = (SELECT VALUE id FROM account WHERE tenant_id = $tenant_id LIMIT 1)[0]; \
            IF $account_record IS NONE { THROW 'account not found'; }; \
            LET $account_id = <string> record::id($account_record); \
            UPDATE account SET status = 'deleting', deletion_started_at = type::datetime($now) \
                WHERE tenant_id = $tenant_id AND status IN ['active', 'deleting']; \
            UPDATE tenant SET status = 'deleting', deletion_started_at = type::datetime($now), provisioning_lease = NONE, version = version + 1 \
                WHERE id = type::record('tenant', $tenant_id) AND status IN ['reserved', 'namespace_creating', 'migrating', 'ready', 'suspended', 'failed', 'deleting']; \
            UPDATE api_key SET status = 'revoked', version = version + 1 WHERE account_id = $account_id AND status = 'active'; \
            DELETE FROM control_plane_session WHERE account_id = $account_id; \
            IF count(SELECT * FROM audit_event WHERE correlation_id = $audit_id) = 0 { CREATE type::record('audit_event', $audit_id) SET account_id = $account_id, actor_kind = 'operator', actor_principal = $actor, action = 'account_deletion_started_operator', occurred_at = type::datetime($now), correlation_id = $audit_id; }; \
            COMMIT TRANSACTION;";
        self.handle()
            .query_json(
                script,
                Some(json!({
                    "tenant_id": tenant_id,
                    "actor": actor,
                    "now": now.to_rfc3339(),
                    "audit_id": audit_id,
                })),
            )
            .await
            .map_err(classify_deletion_error)?;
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
        let Some(tenant) = self.find_tenant_by_id(tenant_id).await? else {
            return Err(MemoryError::NotFound(format!("tenant {tenant_id}")));
        };
        if tenant.status == TenantStatus::Purged {
            return Ok(());
        }
        if tenant.status != TenantStatus::Deleting {
            return Err(MemoryError::Conflict(format!(
                "tenant {tenant_id} is not deleting"
            )));
        }
        let script = "BEGIN TRANSACTION; \
            LET $tenant = UPDATE type::record('tenant', $tenant_id) \
                SET status = 'purged', \
                    deletion_completed_at = type::datetime($completed_at), \
                    provisioning_lease = NONE, \
                    version = version + 1 \
                WHERE status = 'deleting' \
                AND provisioning_lease.owner_id = $owner_id \
                AND provisioning_lease.lease_id = $lease_id \
                AND provisioning_lease.fencing_generation = $fencing_generation \
                AND provisioning_lease.expires_at > time::now() RETURN AFTER; \
            IF array::len($tenant) = 0 { THROW 'deletion lease is stale or tenant is no longer deleting'; }; \
            LET $account = UPDATE account SET deletion_completed_at = type::datetime($completed_at) \
                WHERE tenant_id = $tenant_id AND status = 'deleting' RETURN AFTER; \
            IF array::len($account) = 0 { THROW 'deleting account tombstone is missing'; }; \
            CREATE type::record('audit_event', $audit_id) SET \
                account_id = <string> record::id($account[0].id), actor_kind = 'system', \
                actor_principal = $owner_id, action = 'account_deletion_completed', \
                occurred_at = type::datetime($completed_at), correlation_id = $audit_id; \
            COMMIT TRANSACTION;";
        let result = self
            .handle()
            .query_json(
                script,
                Some(json!({
                    "tenant_id": tenant_id,
                    "owner_id": lease_owner_id,
                    "lease_id": lease_id,
                    "fencing_generation": fencing_generation,
                    "completed_at": completed_at.to_rfc3339(),
                    "audit_id": format!("deletion_complete_{tenant_id}"),
                })),
            )
            .await;
        match result {
            Ok(_) => Ok(()),
            Err(error) => {
                let classified = classify_deletion_error(error);
                self.find_tenant_by_id(tenant_id)
                    .await?
                    .is_some_and(|current| current.status == TenantStatus::Purged)
                    .ok_or(classified)
            }
        }
    }
}
