//! Read the current tenant overlay and project only public client and key metadata.
use super::{decode_status, infra, require_str, require_u64};
use crate::error::MemoryError;
use crate::http::registry::models::{AccountStatus, ApiKeyMeta, TenantStatus};
use crate::service::local_admin::contracts::{ClientView, LocalResult};
use serde_json::Value;

/// The live `account`/`tenant` overlay appended to every client projection.
///
/// `local_admin_client` is a workflow sidecar: it owns the CAS guard
/// `version` and the local-admin ownership scope, but it is only a
/// point-in-time snapshot of provisioning state. The `account` and `tenant`
/// rows written by the provisioning worker are authoritative, so the
/// projection fetches them alongside the sidecar.
///
/// `$parent` is scoped to the *immediately enclosing* statement, so the
/// tenant lookup cannot name the client row directly: it has to walk
/// `local_admin_client → account → tenant`, invoking `$parent` once per
/// level. Writing `$parent.account_id` inside the tenant subquery silently
/// yields `NONE` (the account row has no `account_id` field) and the overlay
/// disappears rather than failing.
pub(super) const CLIENT_LIVE_PROJECTION: &str = r#"
           (SELECT VALUE tenant_id FROM account WHERE id = type::record('account', $parent.account_id) LIMIT 1)[0] AS tenant_id,
           (SELECT VALUE status FROM account WHERE id = type::record('account', $parent.account_id) LIMIT 1)[0] AS live_account_status,
           (SELECT VALUE (SELECT status, plan_version, schema_version, retry_stage FROM tenant
                          WHERE id = type::record('tenant', $parent.tenant_id) LIMIT 1)[0]
            FROM account WHERE id = type::record('account', $parent.account_id) LIMIT 1)[0] AS live_tenant
"#;

/// The live tenant fields the view needs.
#[derive(serde::Deserialize)]
struct LiveTenant {
    status: TenantStatus,
    plan_version: u32,
    schema_version: u32,
    #[serde(default)]
    retry_stage: Option<TenantStatus>,
}

/// Decode a bare status token.
fn decode_status_token<T: serde::de::DeserializeOwned>(raw: &str, label: &str) -> LocalResult<T> {
    serde_json::from_value(Value::String(raw.to_owned()))
        .map_err(|error| infra(MemoryError::Storage(format!("decode {label}: {error}"))))
}

/// Closed mapping from live provisioning state to a safe, bounded reason.
///
/// Only allowlisted stage tokens are rendered, so a raw storage or migration
/// error can never reach a caller through this field.
fn provisioning_reason(status: TenantStatus, retry_stage: Option<TenantStatus>) -> Option<String> {
    match status {
        TenantStatus::Failed => Some(match retry_stage {
            Some(stage) => format!("provisioning failed at {}", stage_token(stage)),
            None => "provisioning failed".to_owned(),
        }),
        TenantStatus::Reserved | TenantStatus::NamespaceCreating | TenantStatus::Migrating => {
            retry_stage.map(|stage| format!("retrying from {}", stage_token(stage)))
        }
        TenantStatus::Ready
        | TenantStatus::Suspended
        | TenantStatus::Deleting
        | TenantStatus::Purged => None,
    }
}

/// Allowlisted token for one provisioning stage.
fn stage_token(status: TenantStatus) -> &'static str {
    match status {
        TenantStatus::Reserved => "reserved",
        TenantStatus::NamespaceCreating => "namespace_creating",
        TenantStatus::Migrating => "migrating",
        TenantStatus::Ready => "ready",
        TenantStatus::Suspended => "suspended",
        TenantStatus::Failed => "failed",
        TenantStatus::Deleting => "deleting",
        TenantStatus::Purged => "purged",
    }
}

/// Decode a `local_admin_client` row plus its live `account`/`tenant` overlay.
///
/// Live values win when the referenced row is readable; the sidecar snapshot
/// is the fallback, because a client whose account vanished must still render
/// rather than fail the whole page. The CAS guard `version` always comes from
/// the sidecar row — the tenant carries its own independent version.
pub(super) fn decode_client_view(row: &Value) -> LocalResult<ClientView> {
    let live_tenant: Option<LiveTenant> = match row.get("live_tenant").filter(|v| v.is_object()) {
        Some(value) => Some(serde_json::from_value(value.clone()).map_err(|error| {
            infra(MemoryError::Storage(format!("decode live tenant: {error}")))
        })?),
        None => None,
    };

    let account_status = match row.get("live_account_status").and_then(Value::as_str) {
        Some(raw) => decode_status_token::<AccountStatus>(raw, "live account status")?,
        None => decode_status::<AccountStatus>(row, "account_status")?,
    };

    let tenant_status = match live_tenant.as_ref() {
        Some(tenant) => tenant.status,
        None => decode_status::<TenantStatus>(row, "tenant_status")?,
    };

    // A live record that predates a field falls back to the sidecar snapshot.
    let plan_version = match live_tenant.as_ref() {
        Some(tenant) => tenant.plan_version,
        None => u32::try_from(require_u64(row, "plan_version")?).map_err(|_| {
            infra(MemoryError::Storage(
                "client plan_version out of range".into(),
            ))
        })?,
    };
    let schema_version = match live_tenant.as_ref() {
        Some(tenant) => tenant.schema_version,
        None => u32::try_from(require_u64(row, "schema_version")?).map_err(|_| {
            infra(MemoryError::Storage(
                "client schema_version out of range".into(),
            ))
        })?,
    };

    let provisioning_reason = live_tenant
        .as_ref()
        .and_then(|tenant| provisioning_reason(tenant.status, tenant.retry_stage));

    Ok(ClientView {
        account_id: require_str(row, "account_id")?,
        tenant_id: require_str(row, "tenant_id")?,
        display_name: require_str(row, "display_name")?,
        account_status,
        tenant_status,
        plan_version,
        schema_version,
        version: require_u64(row, "version")?,
        provisioning_reason,
    })
}

/// Decode an issue-key row into public metadata.
pub(super) fn key_meta_from_api_key(row: &Value) -> LocalResult<ApiKeyMeta> {
    let key = super::super::decode_api_key(row).map_err(infra)?;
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
}

/// Decode a `RETURN { items: (SELECT …) }` envelope into a page of rows.
///
/// The durable handle can only take a single value per statement, so
/// multi-row reads are wrapped in one object; a missing or malformed
/// envelope is an error, never an empty page.
pub(super) fn decode_page<T>(
    row: Option<&Value>,
    decode: impl Fn(&Value) -> LocalResult<T>,
) -> LocalResult<Vec<T>> {
    let row = row.ok_or_else(|| {
        infra(MemoryError::Storage(
            "list query returned no envelope".into(),
        ))
    })?;
    let items = row
        .get("items")
        .and_then(Value::as_array)
        .ok_or_else(|| infra(MemoryError::Storage("list envelope has no items".into())))?;
    items.iter().map(decode).collect()
}
