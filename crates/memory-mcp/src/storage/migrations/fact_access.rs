//! Resumable backfill under the migration lease.
use super::{
    DbClient, MIGRATION_LEASE_SECS, MemoryError, SurrealDbClient, Value, json,
    migration_record_body,
};

/// The namespace must be offline to older writers during this upgrade. New
/// workers are admitted only after this lease-protected, resumable copy settles.
/// Neither a replay nor a conflicting existing side row overwrites newer heat.
pub(super) async fn backfill_fact_access(
    client: &SurrealDbClient,
    namespace: &str,
    migration_id: &str,
    owner: &str,
) -> Result<(), MemoryError> {
    let key = migration_record_body(migration_id)?;
    loop {
        let state = client
            .select_one(migration_id, namespace)
            .await?
            .ok_or_else(|| {
                MemoryError::Storage("fact access migration lease disappeared".into())
            })?;
        let cursor = state.get("fact_access_cursor").and_then(Value::as_str);
        let rows = fact_access_legacy_batch(client, namespace, cursor).await?;
        if rows.is_empty() {
            return Ok(());
        }
        let last_key = rows
            .last()
            .and_then(|row| row.get("record_key"))
            .cloned()
            .ok_or_else(|| MemoryError::Storage("fact access backfill has no cursor".into()))?;
        // The lease guard, exact copy, and progress cursor share one commit.
        // Exact assignments let the adapter replay a batch on retry.
        client.transaction_query(
            "LET $lease = SELECT owner, status FROM type::record('script_migration', $migration_key); \
             IF $lease[0].owner != $owner OR $lease[0].status != 'applying' { THROW 'fact access migration lease lost'; }; \
             FOR $row IN $rows { \
               LET $stamp = IF $row.last_accessed IS NONE OR $row.last_accessed IS NULL THEN NONE ELSE type::datetime($row.last_accessed) END; \
               LET $existing = SELECT source_episode, access_count, last_accessed FROM type::record('fact_access', $row.record_key); \
               IF array::len($existing) > 0 { \
                 IF $existing[0].source_episode != $row.source_episode OR $existing[0].access_count != $row.access_count OR $existing[0].last_accessed != $stamp { THROW 'fact access migration found conflicting heat'; }; \
               } ELSE { \
                 CREATE type::record('fact_access', $row.record_key) SET source_episode = $row.source_episode, access_count = $row.access_count, last_accessed = $stamp RETURN NONE; \
               }; \
             }; \
             UPDATE type::record('script_migration', $migration_key) SET fact_access_cursor = $last_key, lease_expires_at = type::datetime($lease_until) RETURN NONE;",
            Some(json!({"migration_key":key,"owner":owner,"rows":rows,"last_key":last_key,"lease_until":(chrono::Utc::now()+chrono::Duration::seconds(MIGRATION_LEASE_SECS)).to_rfc3339()})),
            namespace,
        ).await?;
    }
}

/// Check the entire eligible source again, including batches committed before a
/// failed attempt. This never repairs a conflict or advances the copy cursor.
pub(super) async fn reconcile_fact_access(
    client: &SurrealDbClient,
    namespace: &str,
    migration_id: &str,
    owner: &str,
) -> Result<(), MemoryError> {
    let key = migration_record_body(migration_id)?;
    let mut cursor: Option<String> = None;
    loop {
        let rows = fact_access_legacy_batch(client, namespace, cursor.as_deref()).await?;
        if rows.is_empty() {
            return Ok(());
        }
        let last_key = rows
            .last()
            .and_then(|row| row.get("record_key"))
            .and_then(Value::as_str)
            .ok_or_else(|| MemoryError::Storage("fact access reconciliation has no cursor".into()))?
            .to_owned();
        client.transaction_query(
            "LET $lease = SELECT owner, status FROM type::record('script_migration', $migration_key); \
             IF $lease[0].owner != $owner OR $lease[0].status != 'applying' { THROW 'fact access migration lease lost'; }; \
             FOR $row IN $rows { \
               LET $stamp = IF $row.last_accessed IS NONE OR $row.last_accessed IS NULL THEN NONE ELSE type::datetime($row.last_accessed) END; \
               LET $existing = SELECT source_episode, access_count, last_accessed FROM type::record('fact_access', $row.record_key); \
               IF array::len($existing) != 1 { THROW 'fact access reconciliation found missing heat'; }; \
               IF $existing[0].source_episode != $row.source_episode OR $existing[0].access_count != $row.access_count OR $existing[0].last_accessed != $stamp { THROW 'fact access reconciliation found conflicting heat'; }; \
             }; \
             UPDATE type::record('script_migration', $migration_key) SET lease_expires_at = type::datetime($lease_until) RETURN NONE;",
            Some(json!({"migration_key":key,"owner":owner,"rows":rows,"lease_until":(chrono::Utc::now()+chrono::Duration::seconds(MIGRATION_LEASE_SECS)).to_rfc3339()})),
            namespace,
        ).await?;
        cursor = Some(last_key);
    }
}

async fn fact_access_legacy_batch(
    client: &SurrealDbClient,
    namespace: &str,
    cursor: Option<&str>,
) -> Result<Vec<Value>, MemoryError> {
    const BATCH: usize = 128;
    let range = if cursor.is_some() {
        "AND id > type::record('fact', $cursor)"
    } else {
        ""
    };
    let sql = format!(
        "SELECT id, record::id(id) AS record_key, fact_id, source_episode, access_count, last_accessed FROM fact WHERE (access_count != 0 OR last_accessed IS NOT NONE) {range} ORDER BY id LIMIT {BATCH}"
    );
    let rows = client
        .query(&sql, Some(json!({"cursor":cursor})), namespace)
        .await?;
    let mut rows = rows
        .as_array()
        .cloned()
        .ok_or_else(|| MemoryError::Storage("fact access backfill returned no row array".into()))?;
    for row in &mut rows {
        let record_key = row
            .get("record_key")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                MemoryError::Storage("fact access backfill requires string fact keys".into())
            })?;
        let expected = format!("fact:{record_key}");
        crate::storage::require_record_kind(&expected, "fact")?;
        if row.get("fact_id").and_then(Value::as_str) != Some(expected.as_str())
            || row.get("source_episode").and_then(Value::as_str).is_none()
        {
            return Err(MemoryError::Storage(
                "fact access backfill found inconsistent fact identity".into(),
            ));
        }
        if row.get("access_count").is_none_or(Value::is_null) {
            row["access_count"] = json!(0);
        } else if row["access_count"].as_i64().is_none() {
            return Err(MemoryError::Storage(
                "fact access backfill found an invalid counter".into(),
            ));
        }
    }
    Ok(rows)
}
