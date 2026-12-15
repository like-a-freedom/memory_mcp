use super::{SurrealRegistryStore, decode_tenant, map_storage_error};
use crate::error::MemoryError;
use crate::http::registry::models::Tenant;
use crate::http::registry::storage::ProvisioningStore;
use chrono::{DateTime, Utc};
use serde_json::{Value, json};

#[async_trait::async_trait]
impl ProvisioningStore for SurrealRegistryStore {
    async fn claim_provisioning(
        &self,
        tenant_id: &str,
        owner_id: &str,
        lease_id: &str,
        lease_ttl_secs: i64,
    ) -> Result<Option<crate::http::leases::ProvisioningLease>, MemoryError> {
        if lease_ttl_secs <= 0 {
            return Err(MemoryError::Validation(
                "provisioning lease TTL must be positive".into(),
            ));
        }
        let now_str = Utc::now().to_rfc3339();
        // Use a server-side function via $let, but Surreal's query
        // engine allows arithmetic on datetimes; we pass the
        // current time as ISO and let the engine compute expires.
        let expires_at = (Utc::now() + chrono::Duration::seconds(lease_ttl_secs)).to_rfc3339();
        let rows = self
            .handle()
            .query_json(
                "UPDATE type::record($table, $id) SET \
                 provisioning_lease = { owner_id: $owner, lease_id: $lease, \
                 fencing_generation: (IF provisioning_lease IS NONE OR \
                 provisioning_lease.expires_at < time::now() THEN \
                 (IF provisioning_lease IS NONE THEN 1 ELSE provisioning_lease.fencing_generation + 1 END) \
                 ELSE provisioning_lease.fencing_generation END), \
                 expires_at: type::datetime($exp), heartbeat_at: type::datetime($now) }, \
                 version = version + 1 \
                 WHERE status IN ['reserved', 'namespace_creating', 'migrating', 'suspended', 'failed', 'deleting'] \
                 AND (provisioning_lease IS NONE OR provisioning_lease.expires_at <= time::now()) \
                 RETURN AFTER",
                Some(json!({
                    "table": "tenant",
                    "id": tenant_id,
                    "owner": owner_id,
                    "lease": lease_id,
                    "now": now_str,
                    "exp": expires_at,
                })),
            )
            .await
            .map_err(|err| map_storage_error("claim_provisioning", err))?;
        let Some(row) = rows.into_iter().next() else {
            return Ok(None);
        };
        let lease_json = row
            .get("provisioning_lease")
            .cloned()
            .unwrap_or(Value::Null);
        let lease: crate::http::leases::ProvisioningLease = serde_json::from_value(lease_json)
            .map_err(|err| MemoryError::Storage(format!("decode lease: {err}")))?;
        Ok(Some(lease))
    }

    async fn release_provisioning_lease(
        &self,
        tenant_id: &str,
        lease_owner_id: &str,
        lease_id: &str,
        fencing_generation: u64,
    ) -> Result<(), MemoryError> {
        let rows = self
            .handle()
            .query_json(
                "UPDATE type::record($table, $id) SET provisioning_lease = NONE, version = version + 1 \
                 WHERE provisioning_lease.owner_id = $owner \
                 AND provisioning_lease.lease_id = $lease \
                 AND provisioning_lease.fencing_generation = $gen RETURN AFTER",
                Some(json!({
                    "table": "tenant",
                    "id": tenant_id,
                    "owner": lease_owner_id,
                    "lease": lease_id,
                    "gen": fencing_generation,
                })),
            )
            .await
            .map_err(|err| map_storage_error("release_provisioning_lease", err))?;
        if rows.is_empty() {
            return Err(MemoryError::Conflict(format!(
                "tenant {tenant_id} release failed: lease mismatch"
            )));
        }
        Ok(())
    }

    async fn heartbeat_provisioning(
        &self,
        tenant_id: &str,
        owner_id: &str,
        lease_id: &str,
        fencing_generation: u64,
        heartbeat_at: DateTime<Utc>,
        expires_at: DateTime<Utc>,
    ) -> Result<(), MemoryError> {
        let rows = self
            .handle()
            .query_json(
                "UPDATE type::record($table, $id) SET \
                 provisioning_lease.heartbeat_at = type::datetime($hb), \
                 provisioning_lease.expires_at = type::datetime($exp), \
                 version = version + 1 \
                 WHERE provisioning_lease.owner_id = $owner \
                 AND provisioning_lease.lease_id = $lease \
                 AND provisioning_lease.fencing_generation = $gen \
                 AND provisioning_lease.expires_at > time::now() \
                 RETURN AFTER",
                Some(json!({
                    "table": "tenant",
                    "id": tenant_id,
                    "owner": owner_id,
                    "lease": lease_id,
                    "gen": fencing_generation,
                    "hb": heartbeat_at.to_rfc3339(),
                    "exp": expires_at.to_rfc3339(),
                })),
            )
            .await
            .map_err(|err| map_storage_error("heartbeat_provisioning", err))?;
        if rows.is_empty() {
            return Err(MemoryError::Conflict(format!(
                "tenant {tenant_id} heartbeat failed: lease mismatch"
            )));
        }
        Ok(())
    }

    async fn list_due_provisioning(
        &self,
        limit: usize,
        _now: DateTime<Utc>,
    ) -> Result<Vec<Tenant>, MemoryError> {
        // `Suspended` is deliberately absent: a suspended tenant is a
        // terminal, operator-chosen state (see `provisioning::reconcile`),
        // so the worker must not claim a lease for it or attempt to advance
        // it back to `Ready`. Resume is an explicit operator action that
        // performs the `Suspended -> Ready` transition itself.
        //
        // `namespace_creating` is present because a worker that dies between
        // the `Reserved -> NamespaceCreating` and `NamespaceCreating ->
        // Migrating` writes must be resumed by the next tick; omitting it
        // stranded such a tenant forever.
        let rows = self
            .handle()
            .query_json(
                "SELECT * FROM type::table($table) \
                 WHERE status IN ['reserved', 'namespace_creating', 'migrating', 'failed'] \
                 AND (provisioning_lease IS NONE OR provisioning_lease.expires_at <= time::now()) \
                 LIMIT $limit",
                Some(json!({"table": "tenant", "limit": limit})),
            )
            .await
            .map_err(|err| map_storage_error("list_due_provisioning", err))?;
        rows.into_iter().map(|row| decode_tenant(&row)).collect()
    }

    async fn append_provisioning_event(
        &self,
        tenant_id: &str,
        stage: &str,
    ) -> Result<(), MemoryError> {
        self.handle()
            .query_json(
                "CREATE provisioning_event SET tenant_id = $tenant_id, stage = $stage",
                Some(json!({"tenant_id": tenant_id, "stage": stage})),
            )
            .await
            .map_err(|err| map_storage_error("append_provisioning_event", err))?;
        Ok(())
    }
}
