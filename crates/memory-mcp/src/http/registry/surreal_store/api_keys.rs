use super::{SurrealRegistryStore, decode_api_key, map_storage_error};
use crate::error::MemoryError;
use crate::http::registry::models::{ApiKey, ApiKeyMeta};
use crate::http::registry::storage::ApiKeyStore;
use chrono::{DateTime, Utc};
use serde_json::json;

// Serialize policy decisions with both issuance and in-place grant changes.
const KEY_AUTHORITY: &str = "LET $authority = UPSERT type::record('api_key_authority', $account_id)
                 SET revision = (revision ?? 0) + 1 RETURN allow_retract;
             IF $withdrawal AND $authority[0].allow_retract != true { THROW 'withdrawal issuance denied'; };
             LET $owner = SELECT tenant_id, status FROM type::record('account', $account_id) FOR UPDATE;
             IF $owner[0].status != 'active' { THROW 'key owner unavailable'; };
             LET $tenant = SELECT plan_version, status FROM type::record('tenant', $owner[0].tenant_id) FOR UPDATE;
             IF $tenant[0].status != 'ready' { THROW 'key owner unavailable'; };";

#[async_trait::async_trait]
impl ApiKeyStore for SurrealRegistryStore {
    async fn find_api_key(&self, key_id: &str) -> Result<Option<ApiKey>, MemoryError> {
        let rows = self
            .handle()
            .query_json(
                "SELECT * FROM type::table($table) WHERE id = type::record($table, $id) LIMIT 1",
                Some(json!({"table": "api_key", "id": key_id})),
            )
            .await
            .map_err(|err| map_storage_error("find_api_key", err))?;
        rows.into_iter()
            .next()
            .map(|row| decode_api_key(&row))
            .transpose()
    }

    #[cfg(any(test, feature = "test-fixtures"))]
    async fn write_api_key(&self, key: &ApiKey) -> Result<(), MemoryError> {
        let expires_assignment = if key.expires_at.is_some() {
            "expires_at = type::datetime($expires_at)"
        } else {
            "expires_at = NONE"
        };
        let used_assignment = if key.last_used_at.is_some() {
            "last_used_at = type::datetime($last_used_at)"
        } else {
            "last_used_at = NONE"
        };
        let sql = format!(
            "CREATE type::record($table, $id) SET id = $id, account_id = $account_id, name = $name, verifier = $verifier, status = $status, created_at = type::datetime($created_at), {expires_assignment}, {used_assignment}, version = $version, grants = $grants"
        );
        self.handle()
            .query_json(
                &sql,
                Some(json!({
                    "table": "api_key",
                    "id": key.id,
                    "account_id": key.account_id,
                    "name": key.name,
                    "verifier": hex::encode(key.verifier.0),
                    "status": serde_json::to_value(key.status).map_err(|error| MemoryError::Storage(format!("encode key status: {error}")))?,
                    "created_at": key.created_at.to_rfc3339(),
                    "expires_at": key.expires_at.map(|value| value.to_rfc3339()),
                    "last_used_at": key.last_used_at.map(|value| value.to_rfc3339()),
                    "version": key.version,
                    "grants": key.grants,
                })),
            )
            .await
            .map_err(|err| map_storage_error("write_api_key", err))?;
        Ok(())
    }

    async fn list_api_keys(&self, account_id: &str) -> Result<Vec<ApiKeyMeta>, MemoryError> {
        let rows = self
            .handle()
            .query_json(
                "SELECT id, name, status, created_at, expires_at, last_used_at, verifier, version, grants \
                 FROM type::table($table) WHERE account_id = $account_id",
                Some(json!({"table": "api_key", "account_id": account_id})),
            )
            .await
            .map_err(|err| map_storage_error("list_api_keys", err))?;
        rows.into_iter()
            .map(|row| {
                let key = decode_api_key(&row)?;
                Ok(ApiKeyMeta {
                    version: key.version,
                    id: key.id,
                    name: key.name,
                    status: key.status,
                    created_at: key.created_at,
                    expires_at: key.expires_at,
                    last_used_at: key.last_used_at,
                    grants: key.grants,
                })
            })
            .collect()
    }

    async fn update_grants(
        &self,
        account_id: &str,
        key_id: &str,
        version: u64,
        grants: &[String],
    ) -> Result<(), MemoryError> {
        let sql = format!(
            "BEGIN TRANSACTION;
             {KEY_AUTHORITY}
             LET $changed = UPDATE type::record('api_key', $id)
                 SET grants = $grants, version += 1
                 WHERE account_id = $account_id AND status = 'active' AND version = $version
                     AND (expires_at IS NONE OR expires_at > time::now()) RETURN id;
             IF array::len($changed) != 1 {{ THROW 'key unavailable'; }};
             COMMIT TRANSACTION;"
        );
        self.handle()
            .query_json(
                &sql,
                Some(json!({
                    "account_id": account_id,
                    "id": key_id,
                    "version": version,
                    "grants": grants,
                    "withdrawal": grants.iter().any(|g| g == crate::models::registry::MEMORY_RETRACT_SCOPE),
                })),
            )
            .await
            .map_err(|err| key_write_error("update key grants", err))?;
        Ok(())
    }

    async fn revoke_api_key(&self, account_id: &str, key_id: &str) -> Result<(), MemoryError> {
        let rows = self
            .handle()
            .query_json(
                "UPDATE type::record($table, $id) SET status = 'revoked', version = version + 1 WHERE account_id = $account_id AND status = 'active' RETURN AFTER",
                Some(json!({"table": "api_key", "id": key_id, "account_id": account_id})),
            )
            .await
            .map_err(|err| map_storage_error("revoke_api_key", err))?;
        if rows.is_empty() {
            return Err(MemoryError::NotFound("api key not found".into()));
        }
        Ok(())
    }

    async fn touch_api_key(&self, key_id: &str, used_at: DateTime<Utc>) -> Result<(), MemoryError> {
        self.handle()
            .query_json(
                "UPDATE type::record($table, $id) SET last_used_at = type::datetime($used_at) WHERE status = 'active' AND (expires_at IS NONE OR expires_at > type::datetime($used_at))",
                Some(json!({"table": "api_key", "id": key_id, "used_at": used_at.to_rfc3339()})),
            )
            .await
            .map_err(|err| map_storage_error("touch_api_key", err))?;
        Ok(())
    }

    async fn create_api_key_if_below_limit(
        &self,
        key: &ApiKey,
        max_active: u32,
    ) -> Result<(), MemoryError> {
        if max_active == 0 {
            return Err(MemoryError::Conflict("active API key limit is zero".into()));
        }
        let expires_assignment = if key.expires_at.is_some() {
            "expires_at = type::datetime($expires_at)"
        } else {
            "expires_at = NONE"
        };
        let used_assignment = if key.last_used_at.is_some() {
            "last_used_at = type::datetime($last_used_at)"
        } else {
            "last_used_at = NONE"
        };
        let status = serde_json::to_value(key.status)
            .map_err(|error| MemoryError::Storage(format!("encode key status: {error}")))?;
        let sql = format!(
            "BEGIN TRANSACTION;
             {KEY_AUTHORITY}
             LET $active = SELECT count() AS count FROM api_key
                 WHERE account_id = $account_id AND status = 'active'
                 AND (expires_at IS NONE OR expires_at > time::now()) GROUP ALL;
             IF array::len($active) > 0 AND $active[0].count >= $max_active {{ THROW 'active API key limit reached'; }};
             LET $plan = SELECT limits.max_active_api_keys AS cap FROM plan WHERE version = $tenant[0].plan_version LIMIT 1;
             IF $plan[0].cap IS NONE OR $plan[0].cap <= 0 OR
                 (array::len($active) > 0 AND $active[0].count >= $plan[0].cap) {{ THROW 'active API key limit reached'; }};
             CREATE type::record('api_key', $id) SET id = $id, account_id = $account_id,
                 name = $name, verifier = $verifier, status = $status, created_at = type::datetime($created_at),
                 {expires_assignment}, {used_assignment}, version = $version, grants = $grants;
             COMMIT TRANSACTION;"
        );
        self.handle()
            .query_json(
                &sql,
                Some(json!({
                    "id": key.id,
                    "account_id": key.account_id,
                    "name": key.name,
                    "verifier": hex::encode(key.verifier.0),
                    "status": status,
                    "created_at": key.created_at.to_rfc3339(),
                    "expires_at": key.expires_at.map(|value| value.to_rfc3339()),
                    "last_used_at": key.last_used_at.map(|value| value.to_rfc3339()),
                    "version": key.version,
                    "grants": key.grants,
                    "withdrawal": key.grants.iter().any(|g|g==crate::models::registry::MEMORY_RETRACT_SCOPE),
                    "max_active": max_active,
                })),
            )
            .await
            .map_err(|err| key_write_error("create API key", err))?;
        Ok(())
    }

    async fn revoke_all_api_keys(&self, account_id: &str) -> Result<u64, MemoryError> {
        let rows = self
            .handle()
            .query_json(
                "UPDATE type::table($table) SET status = 'revoked', version = version + 1 WHERE account_id = $account_id AND status = 'active' RETURN BEFORE",
                Some(json!({"table": "api_key", "account_id": account_id})),
            )
            .await
            .map_err(|err| map_storage_error("revoke all api keys", err))?;
        Ok(rows.len() as u64)
    }
}

fn key_write_error(operation: &'static str, error: MemoryError) -> MemoryError {
    match error {
        MemoryError::Storage(message)
            if message.contains("withdrawal issuance denied")
                || message.contains("key owner unavailable") =>
        {
            MemoryError::Auth("issuance denied".into())
        }
        MemoryError::Storage(message) if message.contains("active API key limit reached") => {
            MemoryError::Conflict("active API key limit reached".into())
        }
        MemoryError::Storage(message) if message.contains("key unavailable") => {
            MemoryError::Conflict("key unavailable".into())
        }
        other => map_storage_error(operation, other),
    }
}
