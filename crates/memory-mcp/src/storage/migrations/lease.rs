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
    let body = migration_record_body(record_id)?;
    // The ledger read can be stale by the time this write reaches the
    // database. In particular, a completed script also has no lease.
    let sql = format!(
        "UPDATE script_migration:⟨{body}⟩
         SET status = 'applying', owner = $owner, lease_expires_at = type::datetime($lease_expires_at),
             started_at = type::datetime($started_at), last_error = NONE
         WHERE status = 'failed'
            OR (status = 'applying' AND (lease_expires_at IS NONE OR lease_expires_at <= time::now()))
         RETURN AFTER"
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
    // The token fences one attempt. Replicas and retries can share both the
    // PID and the executor thread name.
    uuid::Uuid::new_v4().simple().to_string()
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

/// A blocking index rebuild can outlast the initial reservation. Keep its
/// statement alive across renewals and never grant a stale owner more time.
pub(super) async fn run_ddl(
    client: &SurrealDbClient,
    record_id: &str,
    owner: &str,
    namespace: &str,
    script: impl Future<Output = Result<(), MemoryError>>,
) -> Result<(), MemoryError> {
    let mut script = std::pin::pin!(script);
    let period = std::time::Duration::from_secs(MIGRATION_LEASE_SECS.unsigned_abs() / 3);
    loop {
        tokio::select! {
            biased;
            () = tokio::time::sleep(period) => {}
            outcome = &mut script => return outcome,
        }
        let renewed = client.query(
            "UPDATE type::record('script_migration', $key)
             SET lease_expires_at = type::datetime($until)
             WHERE status = 'applying' AND owner = $owner AND lease_expires_at > time::now()
             RETURN VALUE owner",
            Some(json!({
                "key": migration_record_body(record_id)?,
                "owner": owner,
                "until": (chrono::Utc::now() + chrono::Duration::seconds(MIGRATION_LEASE_SECS)).to_rfc3339(),
            })),
            namespace,
        ).await;
        if !matches!(&renewed, Ok(rows) if rows[0] == owner) {
            // Dropping a remote request does not stop the DDL. Wait for its
            // outcome before the fenced failure transition permits a retry.
            script.await?;
            renewed?;
            return Err(MemoryError::Storage(format!(
                "migration `{record_id}` lost its applying lease during schema changes"
            )));
        }
    }
}
