//! Migration management for SurrealDB schema.
//!
//! Owns the migration catalog (scripts, checksums, validation) and the
//! migration runtime (lease protocol, schema postconditions, tolerance
//! rules). The runtime runs against [`SurrealDbClient`] through a narrow
//! seam: the client exposes script execution, template dimension, and
//! logging; the [`DbClient`] trait supplies record operations (C5).

use std::collections::HashMap;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::error::MemoryError;
use crate::logging::LogLevel;
use crate::storage::DbClient;
use crate::storage::client::SurrealDbClient;

mod catalog;
mod fact_access;
mod lease;
pub(super) mod managed_indexes;
mod reconciliation;
mod requirements;
mod schema;

pub(crate) use catalog::{
    MigrationScript, conversion_digest, migration_checksum, migration_record_id,
    versioned_migrations,
};
#[cfg(feature = "control-plane")]
pub(crate) use catalog::{READY_HTTP_EXPANSIONS, ready_schema_catalog_digest};
use catalog::{
    is_dynamic_embedding_migration, migration_has_statements, validate_applied_migration,
    validate_migration_identity,
};
use fact_access::{backfill_fact_access, reconcile_fact_access};
use lease::{
    claim_existing_migration, create_migration_lease, mark_migration_applied,
    mark_migration_failed, migration_lease_is_active, migration_owner, migration_record_body,
    migration_status,
};
pub(crate) use reconciliation::Inventory;
pub(super) use reconciliation::incomplete;
pub(crate) use requirements::EXPECTED_SCHEMA_TABLES;
#[cfg(feature = "control-plane")]
pub(crate) use schema::verify_schema_readiness;
use schema::{first_info_object, info_names};
pub(crate) use schema::{verify_reembed_recovery_schema, verify_schema_postconditions};

const INITIAL_SCHEMA_TABLES: &[&str] = &[
    "episode",
    "entity",
    "fact",
    "edge",
    "community",
    "event_log",
    "task",
    "script_migration",
];

const INITIAL_SCHEMA_FIELDS: &[&str] = &[
    "episode_id",
    "source_type",
    "source_id",
    "content",
    "t_ref",
    "t_ingested",
    "status",
    "archived_at",
    "scope",
    "visibility_scope",
    "policy_tags",
    "entity_id",
    "entity_type",
    "canonical_name",
    "canonical_name_normalized",
    "aliases",
    "fact_id",
    "fact_type",
    "quote",
    "source_episode",
    "t_valid",
    "t_invalid",
    "t_invalid_ingested",
    "confidence",
    "entity_links",
    "embedding",
    "provenance",
    "edge_id",
    "in",
    "relation",
    "out",
    "strength",
    "community_id",
    "member_entities",
    "summary",
    "updated_at",
    "ts",
    "op",
    "args",
    "result",
    "access",
    "transport",
    "content_type",
    "session_vars",
    "title",
    "due_date",
    "script_name",
    "executed_at",
    "checksum",
];

/// Native INFO representation. Readiness and optional alias deduplication
/// must agree on the stage-independent token stream used by MATCHES.
pub(crate) const MEMORY_FTS_ANALYZER: &str = "DEFINE ANALYZER memory_fts TOKENIZERS CLASS FILTERS LOWERCASE, SNOWBALL(RUSSIAN), ASCII, SNOWBALL(ENGLISH)";

const INITIAL_SCHEMA_ANALYZERS: &[&str] = &["memory_fts"];

const INITIAL_SCHEMA_INDEXES: &[&str] = &[
    "episode_source_id",
    "entity_canonical_name",
    "entity_canonical_name_normalized",
    "entity_aliases",
    "fact_content_search",
    "fact_embedding_hnsw",
    "community_summary_search",
    "edge_relation",
    "edge_in",
    "edge_out",
    "community_members",
];

const INITIAL_SCHEMA_FLEXIBLE_COMPATIBILITY_ERROR: &str =
    "An error occurred: FLEXIBLE can only be used in SCHEMAFULL tables";
const MIGRATION_RUNNER_STATE_FILE: &str = "036_migration_runner_state.surql";
const MIGRATION_LEASE_SECS: i64 = 30;
const MIGRATION_WAIT_SECS: u64 = 5;
const MIGRATION_POLL_INTERVAL_MS: u64 = 100;

/// Read-only check before acquiring a writer lease. Repeat inside the
/// migration runner to cover direct callers and changes during admission.
#[derive(Default)]
pub(crate) struct MemoryCatalog {
    offline_conversion: bool,
    embedding_applied: bool,
    pub(crate) applied: usize,
    pub(crate) pending: usize,
}

impl MemoryCatalog {
    pub(crate) fn require_online(&self) -> Result<(), MemoryError> {
        if self.offline_conversion {
            return Err(MemoryError::Unavailable(
                "unfinished offline conversion; resume on the isolated copy".into(),
            ));
        }
        Ok(())
    }
}

pub(crate) async fn inspect_memory_catalog(
    client: &SurrealDbClient,
    namespace: &str,
) -> Result<MemoryCatalog, MemoryError> {
    let db_info = client.query("INFO FOR DB", None, namespace).await?;
    let db_info = first_info_object(&db_info, "database")?;
    let tables = info_names(db_info.get("tables"), "tables")?;
    if tables.contains("migration_ledger") {
        return Err(MemoryError::Unavailable(
            "wrong database role for memory migrations".into(),
        ));
    }
    let mut catalog = MemoryCatalog {
        offline_conversion: tables.contains("agent_upgrade_journal"),
        ..Default::default()
    };
    if !tables.contains("script_migration") {
        return Ok(catalog);
    }
    let scripts = versioned_migrations();
    let rows = client.query(
        "SELECT record::id(id) AS slug, script_name, checksum, executed_at, status FROM script_migration LIMIT $cap",
        Some(json!({"cap":scripts.len()+1})),namespace
    ).await?;
    let unsupported = || {
        MemoryError::Unavailable(
            "unsupported memory migration ledger; inspect the store offline".into(),
        )
    };
    let rows = rows.as_array().ok_or_else(unsupported)?;
    if rows.len() > scripts.len() {
        return Err(unsupported());
    }
    for row in rows {
        let migration = scripts
            .iter()
            .find(|script| row["script_name"] == script.file_name)
            .ok_or_else(unsupported)?;
        let name = migration.file_name;
        if row["slug"] != migration_record_body(&migration_record_id(name))?
            || !matches!(
                migration_status(row),
                None | Some("applied" | "applying" | "failed")
            )
        {
            return Err(unsupported());
        }
        let sql = render_sql_template(migration.sql, client.migration_embedding_dimension());
        validate_applied_migration_compatibility(row, name, &migration_checksum(&sql)).map_err(
            |error| {
                MemoryError::Unavailable(format!(
                    "memory schema preflight failed before migration ({error})"
                ))
            },
        )?;
        if matches!(migration_status(row), None | Some("applied")) {
            catalog.applied += 1;
        } else {
            catalog.pending += 1;
        }
        if is_dynamic_embedding_migration(name) {
            catalog.embedding_applied = matches!(migration_status(row), None | Some("applied"));
        }
    }
    Ok(catalog)
}

/// Runs the full migration sequence for one namespace.
///
/// The caller ([`SurrealDbClient::apply_migrations_impl`]) has already
/// enforced the Active Namespace gate.
pub(crate) async fn run_migrations(
    client: &SurrealDbClient,
    namespace: &str,
) -> Result<(), MemoryError> {
    let mut initial_schema = render_sql_template(
        include_str!("../../migrations/__Initial.surql"),
        client.migration_embedding_dimension(),
    );

    // Once the versioned embedding migration is applied, reembed owns the
    // index lifecycle. Replaying the initial schema must not recreate an index
    // that reembed has deliberately removed. This is independent of the
    // transient maintenance status, so a concurrent state change cannot race
    // this decision.
    if inspect_memory_catalog(client, namespace)
        .await?
        .embedding_applied
    {
        let index_ddl = format!(
            "DEFINE INDEX fact_embedding_hnsw ON TABLE fact FIELDS embedding HNSW DIMENSION {};",
            client.migration_embedding_dimension()
        );
        if initial_schema.matches(&index_ddl).count() != 1 {
            return Err(MemoryError::Storage(
                "initial schema embedding index definition changed; refusing unsafe catalog replay"
                    .into(),
            ));
        }
        initial_schema = initial_schema.replacen(&index_ddl, "", 1);
    }

    // Initial migration may fail with "table already exists" if database was not cleanly shut down
    // or if tables were created by a previous version. We tolerate this error for idempotency.
    match client
        .execute_migration_script(&initial_schema, namespace)
        .await
    {
        Ok(()) => {}
        Err(MemoryError::Storage(err_msg)) if is_tolerable_initial_schema_error(&err_msg) => {
            client.migration_logger().log(
                HashMap::from([(
                    "op".to_string(),
                    Value::String("schema.init.compatibility_conflicts".to_string()),
                )]),
                LogLevel::Debug,
            );
        }
        Err(e) => return Err(e),
    }

    // Migration 036 adds the durable runner fields used by all other
    // versioned migrations. Apply its idempotent DDL first; its ledger row
    // is still recorded in the normal ordered loop below.
    ensure_migration_runner_schema(client, namespace).await?;

    for migration in versioned_migrations() {
        apply_versioned_migration(client, namespace, migration).await?;
    }

    crate::logging::upgrade::phase("schema_postconditions");
    verify_schema_postconditions(client, namespace).await?;

    client.migration_logger().log(
        HashMap::from([
            ("op".to_string(), Value::String("schema.init".to_string())),
            (
                "namespace".to_string(),
                Value::String(namespace.to_string()),
            ),
        ]),
        LogLevel::Info,
    );

    Ok(())
}

async fn ensure_migration_runner_schema(
    client: &SurrealDbClient,
    namespace: &str,
) -> Result<(), MemoryError> {
    let migration = versioned_migrations()
        .iter()
        .find(|migration| migration.file_name == MIGRATION_RUNNER_STATE_FILE)
        .ok_or_else(|| {
            MemoryError::Storage(format!(
                "migration runner bootstrap `{MIGRATION_RUNNER_STATE_FILE}` is not registered"
            ))
        })?;
    let rendered_sql = render_sql_template(migration.sql, client.migration_embedding_dimension());
    client
        .execute_migration_script(&rendered_sql, namespace)
        .await
}

async fn apply_versioned_migration(
    client: &SurrealDbClient,
    namespace: &str,
    migration: &MigrationScript,
) -> Result<(), MemoryError> {
    let record_id = migration_record_id(migration.file_name);
    let rendered_sql = render_sql_template(migration.sql, client.migration_embedding_dimension());
    let checksum = migration_checksum(&rendered_sql);

    // The runner-state DDL was bootstrapped before this loop. It is safe to
    // execute repeatedly, and its ledger record is created through the same
    // lease path as every other migration.
    let owner = migration_owner();
    let deadline = Instant::now() + Duration::from_secs(MIGRATION_WAIT_SECS);
    let mut replaying = false;
    loop {
        if let Some(existing) = client.select_one(&record_id, namespace).await? {
            validate_applied_migration_compatibility(&existing, migration.file_name, &checksum)?;
            match migration_status(&existing) {
                Some("applied") | None => return Ok(()),
                Some("applying") if migration_lease_is_active(&existing) => {
                    if Instant::now() >= deadline {
                        return Err(MemoryError::Storage(format!(
                            "migration `{}` is already being applied in namespace `{namespace}`; waited {}s",
                            migration.file_name, MIGRATION_WAIT_SECS
                        )));
                    }
                    tokio::time::sleep(Duration::from_millis(MIGRATION_POLL_INTERVAL_MS)).await;
                    continue;
                }
                Some("failed") | Some("applying") => {
                    if !claim_existing_migration(client, &record_id, &owner, namespace).await? {
                        continue;
                    }
                    replaying = true;
                    break;
                }
                Some(status) => {
                    return Err(MemoryError::Storage(format!(
                        "migration `{}` has unsupported ledger status `{status}`",
                        migration.file_name
                    )));
                }
            }
        } else if create_migration_lease(
            client,
            &record_id,
            migration.file_name,
            &checksum,
            &owner,
            namespace,
        )
        .await?
        {
            break;
        }

        if Instant::now() >= deadline {
            return Err(MemoryError::Storage(format!(
                "could not reserve migration `{}` in namespace `{namespace}`; waited {}s",
                migration.file_name, MIGRATION_WAIT_SECS
            )));
        }
        tokio::time::sleep(Duration::from_millis(MIGRATION_POLL_INTERVAL_MS)).await;
    }

    crate::logging::upgrade::phase(migration.file_name);
    let execution = async {
        if migration_has_statements(&rendered_sql) {
            lease::run_ddl(
                client,
                &record_id,
                &owner,
                namespace,
                client.execute_migration_script(&rendered_sql, namespace),
            )
            .await?;
        }
        if migration.file_name == "057_fact_access_isolation.surql" {
            backfill_fact_access(client, namespace, &record_id, &owner).await?;
            reconcile_fact_access(client, namespace, &record_id, &owner).await?;
        }
        Ok(())
    }
    .await;
    if let Err(error) = execution {
        if replaying
            && migration.file_name == "055_episode_source_context.surql"
            && is_schema_definition_already_present(&error)
            && schema::verify_replayed_ddl(client, namespace).await.is_ok()
        {
            // Migration 055 is immutable and predates `IF NOT EXISTS` on its
            // definitions. If a process crashed after SurrealDB committed the
            // DDL but before the ledger commit, replay can report duplicate
            // definitions. Only accept that replay when the complete base
            // schema postcondition proves the exact definitions are present.
            return mark_migration_applied(
                client,
                &record_id,
                migration.file_name,
                &checksum,
                &owner,
                namespace,
            )
            .await;
        }
        if let Err(mark_error) =
            mark_migration_failed(client, &record_id, &owner, &error.to_string(), namespace).await
        {
            crate::logging::emit_best_effort_failure("db.migration_mark_failed", &mark_error);
        }
        return Err(error);
    }

    mark_migration_applied(
        client,
        &record_id,
        migration.file_name,
        &checksum,
        &owner,
        namespace,
    )
    .await
}

fn is_schema_definition_already_present(error: &MemoryError) -> bool {
    let message = error.to_string().to_ascii_lowercase();
    message.contains("already exists")
        || message.contains("already defined")
        || message.contains("duplicate definition")
}

fn validate_applied_migration_compatibility(
    existing: &Value,
    expected_file_name: &str,
    expected_checksum: &str,
) -> Result<(), MemoryError> {
    let status = migration_status(existing);
    if matches!(status, Some("applying") | Some("failed")) {
        return validate_migration_identity(existing, expected_file_name, expected_checksum);
    }

    validate_applied_migration(existing, expected_file_name, expected_checksum)
}

fn is_tolerable_initial_schema_error(message: &str) -> bool {
    let details = message.trim_prefix("SurrealDB query statement errors:\n");

    !details.is_empty()
        && details.lines().all(|line| {
            let error = line.split_once(": ").map_or(line, |(_, error)| error);
            is_tolerable_initial_schema_conflict(error)
        })
}

fn is_tolerable_initial_schema_conflict(error: &str) -> bool {
    if error == INITIAL_SCHEMA_FLEXIBLE_COMPATIBILITY_ERROR {
        return true;
    }

    let Some((kind, remainder)) = [
        ("table", error.strip_prefix("The table '")),
        ("field", error.strip_prefix("The field '")),
        ("analyzer", error.strip_prefix("The analyzer '")),
        ("index", error.strip_prefix("The index '")),
    ]
    .into_iter()
    .find_map(|(kind, remainder)| remainder.map(|remainder| (kind, remainder))) else {
        return false;
    };

    let Some(name) = remainder.strip_suffix("' already exists") else {
        return false;
    };

    match kind {
        "table" => INITIAL_SCHEMA_TABLES.contains(&name),
        "field" => INITIAL_SCHEMA_FIELDS.contains(&name),
        "analyzer" => INITIAL_SCHEMA_ANALYZERS.contains(&name),
        "index" => INITIAL_SCHEMA_INDEXES.contains(&name),
        _ => false,
    }
}

fn render_sql_template(template: &str, embedding_dimension: usize) -> String {
    template.replace(
        crate::storage::fact_embedding_dimension_placeholder(),
        &embedding_dimension.to_string(),
    )
}

#[cfg(test)]
mod tests;
