//! Acquisition, takeover and fenced terminal transitions for script migrations.
use super::{DbClient, MIGRATION_LEASE_SECS, MemoryError, SurrealDbClient, Value, json};

pub(super) async fn create_migration_lease(
    client: &SurrealDbClient,
    record_id: &str,
    file_name: &str,
    checksum: &str,
    owner: &str,
    namespace: &str,
) -> Result<bool, MemoryError> {
    let body = migration_record_body(record_id)?;
    let now = chrono::Utc::now();
    let sql = format!(
        "CREATE script_migration:⟨{body}⟩ SET script_name = $script_name, checksum = $checksum, status = 'applying', owner = $owner, lease_expires_at = type::datetime($lease_expires_at), started_at = type::datetime($started_at), executed_at = type::datetime($executed_at) RETURN *"
    );
    match client
        .query(
            &sql,
            Some(json!({
                "script_name": file_name,
                "checksum": checksum,
                "owner": owner,
                "lease_expires_at": (now + chrono::Duration::seconds(MIGRATION_LEASE_SECS)).to_rfc3339(),
                "started_at": now.to_rfc3339(),
                "executed_at": now.to_rfc3339(),
            })),
            namespace,
        )
        .await
    {
        Ok(_) => Ok(true),
        Err(MemoryError::Storage(message))
            if super::super::client::is_record_already_exists_error(&message) =>
        {
            Ok(false)
        }
        Err(error) => Err(error),
    }
}

pub(super) async fn claim_existing_migration(
    client: &SurrealDbClient,
    record_id: &str,
    owner: &str,
    namespace: &str,
) -> Result<bool, MemoryError> {
    let Some(body) = record_id.strip_prefix("script_migration:") else {
        return Err(MemoryError::Storage(format!(
            "invalid migration ledger id `{record_id}`"
        )));
    };
    let sql = format!(
        "UPDATE script_migration:⟨{body}⟩ SET status = 'applying', owner = $owner, lease_expires_at = type::datetime($lease_expires_at), started_at = type::datetime($started_at), last_error = NONE WHERE status != 'applying' OR lease_expires_at IS NONE OR lease_expires_at <= time::now() RETURN AFTER"
    );
    let now = chrono::Utc::now();
    let result = client
        .query(
            &sql,
            Some(json!({
                "owner": owner,
                "lease_expires_at": (now + chrono::Duration::seconds(MIGRATION_LEASE_SECS)).to_rfc3339(),
                "started_at": now.to_rfc3339(),
            })),
            namespace,
        )
        .await?;
    Ok(!result.as_array().is_none_or(Vec::is_empty))
}

pub(super) async fn mark_migration_failed(
    client: &SurrealDbClient,
    record_id: &str,
    owner: &str,
    error: &str,
    namespace: &str,
) -> Result<(), MemoryError> {
    let body = migration_record_body(record_id)?;
    let sql = format!(
        "UPDATE script_migration:⟨{body}⟩ SET status = 'failed', owner = NONE, lease_expires_at = NONE, last_error = $error WHERE status = 'applying' AND owner = $owner RETURN AFTER"
    );
    let changed = client
        .query(
            &sql,
            Some(json!({"owner": owner, "error": error})),
            namespace,
        )
        .await?;
    if changed.as_array().is_none_or(Vec::is_empty) {
        return Err(MemoryError::Storage(
            "migration lost its applying lease before failure transition".into(),
        ));
    }
    Ok(())
}

pub(super) async fn mark_migration_applied(
    client: &SurrealDbClient,
    record_id: &str,
    file_name: &str,
    checksum: &str,
    owner: &str,
    namespace: &str,
) -> Result<(), MemoryError> {
    let body = migration_record_body(record_id)?;
    let sql = format!(
        "UPDATE script_migration:⟨{body}⟩ SET script_name = $script_name, checksum = $checksum, status = 'applied', owner = NONE, lease_expires_at = NONE, last_error = NONE, executed_at = type::datetime($executed_at) WHERE status = 'applying' AND owner = $owner RETURN AFTER"
    );
    let changed = client
        .query(
            &sql,
            Some(json!({
                "owner": owner,
                "script_name": file_name,
                "checksum": checksum,
                "executed_at": chrono::Utc::now().to_rfc3339(),
            })),
            namespace,
        )
        .await?;
    if changed.as_array().is_none_or(Vec::is_empty) {
        return Err(MemoryError::Storage(format!(
            "migration `{file_name}` lost its applying lease before completion"
        )));
    }
    Ok(())
}

pub(super) fn migration_record_body(record_id: &str) -> Result<&str, MemoryError> {
    let body = record_id.strip_prefix("script_migration:").ok_or_else(|| {
        MemoryError::Storage(format!("invalid migration ledger id `{record_id}`"))
    })?;
    if body.is_empty()
        || !body
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_')
    {
        return Err(MemoryError::Storage(format!(
            "invalid migration ledger id `{record_id}`"
        )));
    }
    Ok(body)
}

pub(super) fn migration_owner() -> String {
    format!(
        "{}:{}",
        std::process::id(),
        std::thread::current().name().unwrap_or("migration")
    )
}

pub(super) fn migration_status(record: &Value) -> Option<&str> {
    record.get("status").and_then(Value::as_str)
}

pub(super) fn migration_lease_is_active(record: &Value) -> bool {
    let Some(lease) = record
        .get("lease_expires_at")
        .and_then(Value::as_str)
        .and_then(|value| chrono::DateTime::parse_from_rfc3339(value).ok())
    else {
        return false;
    };
    lease > chrono::Utc::now()
}
