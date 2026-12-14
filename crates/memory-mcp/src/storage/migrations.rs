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
use sha2::{Digest, Sha256};

use crate::error::MemoryError;
use crate::logging::LogLevel;
use crate::storage::DbClient;
use crate::storage::client::SurrealDbClient;

#[derive(Debug, Clone, Copy)]
pub struct MigrationScript {
    pub file_name: &'static str,
    pub sql: &'static str,
}

pub fn versioned_migrations() -> &'static [MigrationScript] {
    &[
        MigrationScript {
            file_name: "006_simplified_search_redesign.surql",
            sql: include_str!("../../migrations/006_simplified_search_redesign.surql"),
        },
        MigrationScript {
            file_name: "007_episode_archival_fields.surql",
            sql: include_str!("../../migrations/007_episode_archival_fields.surql"),
        },
        MigrationScript {
            file_name: "008_fact_semantic_embeddings.surql",
            sql: include_str!("../../migrations/008_fact_semantic_embeddings.surql"),
        },
        MigrationScript {
            file_name: "009_adaptive_memory_alignment.surql",
            sql: include_str!("../../migrations/009_adaptive_memory_alignment.surql"),
        },
        MigrationScript {
            file_name: "010_coerce_t_ingested_to_datetime.surql",
            sql: include_str!("../../migrations/010_coerce_t_ingested_to_datetime.surql"),
        },
        MigrationScript {
            file_name: "016_project_tag.surql",
            sql: include_str!("../../migrations/016_project_tag.surql"),
        },
        MigrationScript {
            file_name: "017_edge_origin.surql",
            sql: include_str!("../../migrations/017_edge_origin.surql"),
        },
        MigrationScript {
            file_name: "018_query_log.surql",
            sql: include_str!("../../migrations/018_query_log.surql"),
        },
        MigrationScript {
            file_name: "019_embedding_rebuild_maintenance.surql",
            sql: include_str!("../../migrations/019_embedding_rebuild_maintenance.surql"),
        },
        MigrationScript {
            file_name: "020_embedding_job_namespace_progress_flexible.surql",
            sql: include_str!(
                "../../migrations/020_embedding_job_namespace_progress_flexible.surql"
            ),
        },
        MigrationScript {
            file_name: "021_query_log_retrieval_diagnostics.surql",
            sql: include_str!("../../migrations/021_query_log_retrieval_diagnostics.surql"),
        },
        // Migration 034 defines edge.provenance, which 022 extends with nested
        // fields. Keep the historical SQL immutable and order the runner by
        // this dependency for fresh SurrealDB 4 catalogs.
        MigrationScript {
            file_name: "034_edge_provenance_schema_fix.surql",
            sql: include_str!("../../migrations/034_edge_provenance_schema_fix.surql"),
        },
        MigrationScript {
            file_name: "022_structured_provenance.surql",
            sql: include_str!("../../migrations/022_structured_provenance.surql"),
        },
        MigrationScript {
            file_name: "023_edge_composite_indexes.surql",
            sql: include_str!("../../migrations/023_edge_composite_indexes.surql"),
        },
        MigrationScript {
            file_name: "024_triples.surql",
            sql: include_str!("../../migrations/024_triples.surql"),
        },
        MigrationScript {
            file_name: "025_cyrillic_fts.surql",
            sql: include_str!("../../migrations/025_cyrillic_fts.surql"),
        },
        MigrationScript {
            file_name: "026_cyrillic_fts_active.surql",
            sql: include_str!("../../migrations/026_cyrillic_fts_active.surql"),
        },
        MigrationScript {
            file_name: "027_agent_memory_lifecycle.surql",
            sql: include_str!("../../migrations/027_agent_memory_lifecycle.surql"),
        },
        MigrationScript {
            file_name: "028_procedural_memory.surql",
            sql: include_str!("../../migrations/028_procedural_memory.surql"),
        },
        MigrationScript {
            file_name: "029_claim_reconciliation.surql",
            sql: include_str!("../../migrations/029_claim_reconciliation.surql"),
        },
        MigrationScript {
            file_name: "030_claim_reconciliation_hardening.surql",
            sql: include_str!("../../migrations/030_claim_reconciliation_hardening.surql"),
        },
        MigrationScript {
            file_name: "031_entity_extraction_projection.surql",
            sql: include_str!("../../migrations/031_entity_extraction_projection.surql"),
        },
        MigrationScript {
            file_name: "032_scope_free_active_namespace_expand.surql",
            sql: include_str!("../../migrations/032_scope_free_active_namespace_expand.surql"),
        },
        MigrationScript {
            file_name: "033_claim_identity_version.surql",
            sql: include_str!("../../migrations/033_claim_identity_version.surql"),
        },
        MigrationScript {
            file_name: "035_claim_legacy_identity_optional.surql",
            sql: include_str!("../../migrations/035_claim_legacy_identity_optional.surql"),
        },
        MigrationScript {
            file_name: "036_migration_runner_state.surql",
            sql: include_str!("../../migrations/036_migration_runner_state.surql"),
        },
        MigrationScript {
            file_name: "037_triple_legacy_namespace_optional.surql",
            sql: include_str!("../../migrations/037_triple_legacy_namespace_optional.surql"),
        },
        MigrationScript {
            file_name: "038_claim_source_span.surql",
            sql: include_str!("../../migrations/038_claim_source_span.surql"),
        },
        MigrationScript {
            file_name: "039_filesystem_ingestion.surql",
            sql: include_str!("../../migrations/039_filesystem_ingestion.surql"),
        },
        // Numbered 053 to sit after the SaaS-only scripts in filename order,
        // but it belongs to the base profile: both the stdio server and every
        // HTTP tenant replay this catalog, so a lookup index the context read
        // path needs must be registered here rather than in the SaaS list.
        MigrationScript {
            file_name: "053_context_lookup_indexes.surql",
            sql: include_str!("../../migrations/053_context_lookup_indexes.surql"),
        },
        MigrationScript {
            file_name: "054_query_index_coverage.surql",
            sql: include_str!("../../migrations/054_query_index_coverage.surql"),
        },
        MigrationScript {
            file_name: "055_episode_source_context.surql",
            sql: include_str!("../../migrations/055_episode_source_context.surql"),
        },
        MigrationScript {
            file_name: "056_knowledge_revisions.surql",
            sql: include_str!("../../migrations/056_knowledge_revisions.surql"),
        },
        MigrationScript {
            file_name: "057_fact_access_isolation.surql",
            sql: include_str!("../../migrations/057_fact_access_isolation.surql"),
        },
        MigrationScript {
            file_name: "058_agent_source_identity.surql",
            sql: include_str!("../../migrations/058_agent_source_identity.surql"),
        },
        MigrationScript {
            file_name: "059_optional_observation_time.surql",
            sql: include_str!("../../migrations/059_optional_observation_time.surql"),
        },
        MigrationScript {
            file_name: "060_agent_observation_search.surql",
            sql: include_str!("../../migrations/060_agent_observation_search.surql"),
        },
        MigrationScript {
            file_name: "061_agent_request_reservation.surql",
            sql: include_str!("../../migrations/061_agent_request_reservation.surql"),
        },
        MigrationScript {
            file_name: "062_agent_request_item.surql",
            sql: include_str!("../../migrations/062_agent_request_item.surql"),
        },
        MigrationScript {
            file_name: "063_agent_request_outcomes.surql",
            sql: include_str!("../../migrations/063_agent_request_outcomes.surql"),
        },
        MigrationScript {
            file_name: "064_agent_projection_lease.surql",
            sql: include_str!("../../migrations/064_agent_projection_lease.surql"),
        },
        MigrationScript {
            file_name: "065_agent_enrichment_job.surql",
            sql: include_str!("../../migrations/065_agent_enrichment_job.surql"),
        },
        MigrationScript {
            file_name: "066_agent_source_dependency.surql",
            sql: include_str!("../../migrations/066_agent_source_dependency.surql"),
        },
        MigrationScript {
            file_name: "067_agent_assertion_identity.surql",
            sql: include_str!("../../migrations/067_agent_assertion_identity.surql"),
        },
        MigrationScript {
            file_name: "068_agent_observation_annotations.surql",
            sql: include_str!("../../migrations/068_agent_observation_annotations.surql"),
        },
        MigrationScript {
            file_name: "069_agent_identity_bindings.surql",
            sql: include_str!("../../migrations/069_agent_identity_bindings.surql"),
        },
        MigrationScript {
            file_name: "070_observation_name_origin.surql",
            sql: include_str!("../../migrations/070_observation_name_origin.surql"),
        },
        MigrationScript {
            file_name: "071_source_withdrawal.surql",
            sql: include_str!("../../migrations/071_source_withdrawal.surql"),
        },
        MigrationScript {
            file_name: "072_claim_correction.surql",
            sql: include_str!("../../migrations/072_claim_correction.surql"),
        },
        MigrationScript {
            file_name: "073_claim_withdrawal.surql",
            sql: include_str!("../../migrations/073_claim_withdrawal.surql"),
        },
        // CLI processes and HTTP replicas both persist sealed continuation state.
        // Keep 074 byte-identical to the original HTTP expansion.
        MigrationScript {
            file_name: "074_recall_handles.surql",
            sql: include_str!("../../migrations/074_recall_handles.surql"),
        },
        // NOTE: SaaS-specific migrations (040–045) are NOT registered here.
        // They are applied separately by the HTTP profile's provisioning
        // path (SurrealRegistryStore::connect / connect_in_memory).
        // The stdio profile never needs these tables.
    ]
}

pub fn migration_record_id(file_name: &str) -> String {
    let slug = file_name
        .chars()
        .map(|character| match character {
            'a'..='z' | 'A'..='Z' | '0'..='9' => character,
            _ => '_',
        })
        .collect::<String>();
    format!("script_migration:{slug}")
}

pub fn migration_checksum(sql: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(sql.as_bytes());
    hex::encode(hasher.finalize())
}

#[cfg(feature = "control-plane")]
pub(crate) const READY_HTTP_EXPANSIONS: &[(&str, &str)] = &[(
    "045_tenant_task_kind.surql",
    include_str!("../../migrations/045_tenant_task_kind.surql"),
)];

/// Pin all scripts that the offline writer can execute, in execution order.
pub(crate) fn conversion_digest(
    dimension: usize,
    extra: impl IntoIterator<Item = (&'static str, &'static str)>,
) -> String {
    let mut hash = Sha256::new();
    hash.update(b"agent-upgrade-v1");
    hash.update((dimension as u64).to_be_bytes());
    let initial = (
        "__Initial.surql",
        include_str!("../../migrations/__Initial.surql"),
    );
    for (name, sql) in std::iter::once(initial)
        .chain(versioned_migrations().iter().map(|m| (m.file_name, m.sql)))
        .chain(extra)
    {
        for field in [name, sql] {
            hash.update((field.len() as u64).to_be_bytes());
            hash.update(field.as_bytes());
        }
    }
    hex::encode(hash.finalize())
}

/// Stable identity for the catalog slice that makes an HTTP tenant safe to
/// admit. A process-local successful-verification cache keys on this digest so
/// a runtime eviction does not replay every migration query for the same
/// binding. Dimension remains part of the caller's cache key and never causes
/// an embedding-index rebuild here.
#[cfg(feature = "control-plane")]
pub(crate) fn ready_schema_catalog_digest() -> String {
    let mut hasher = Sha256::new();
    for migration in versioned_migrations().iter().filter(|migration| {
        matches!(
            migration.file_name,
            "053_context_lookup_indexes.surql"
                | "054_query_index_coverage.surql"
                | "055_episode_source_context.surql"
                | "056_knowledge_revisions.surql"
                | "057_fact_access_isolation.surql"
                | "058_agent_source_identity.surql"
                | "059_optional_observation_time.surql"
                | "060_agent_observation_search.surql"
                | "061_agent_request_reservation.surql"
                | "062_agent_request_item.surql"
                | "063_agent_request_outcomes.surql"
                | "064_agent_projection_lease.surql"
                | "065_agent_enrichment_job.surql"
                | "066_agent_source_dependency.surql"
                | "067_agent_assertion_identity.surql"
                | "068_agent_observation_annotations.surql"
                | "069_agent_identity_bindings.surql"
                | "070_observation_name_origin.surql"
                | "071_source_withdrawal.surql"
                | "072_claim_correction.surql"
                | "073_claim_withdrawal.surql"
                | "074_recall_handles.surql"
        )
    }) {
        hasher.update(migration.file_name.as_bytes());
        hasher.update(migration.sql.as_bytes());
    }
    for (name, script) in READY_HTTP_EXPANSIONS {
        hasher.update(name.as_bytes());
        hasher.update(script.as_bytes());
    }
    hex::encode(hasher.finalize())
}

pub fn migration_has_statements(sql: &str) -> bool {
    sql.lines()
        .map(str::trim)
        .any(|line| !line.is_empty() && !line.starts_with("--"))
}

fn is_dynamic_embedding_migration(file_name: &str) -> bool {
    matches!(file_name, "008_fact_semantic_embeddings.surql")
}

/// Validates the immutable identity fields shared by every migration-ledger state.
///
/// In-progress records deliberately do not require `executed_at`: they must be
/// recoverable after a process crash. The caller is responsible for applying the
/// state-specific timestamp requirements.
pub(crate) fn validate_migration_identity(
    existing: &Value,
    expected_file_name: &str,
    expected_checksum: &str,
) -> Result<(), MemoryError> {
    let Some(map) = existing.as_object() else {
        return Err(MemoryError::Storage(
            "stored migration bookkeeping record must be an object".to_string(),
        ));
    };

    let applied_name = map
        .get("script_name")
        .and_then(json_string)
        .ok_or_else(|| MemoryError::Storage("migration record missing script_name".to_string()))?;
    let applied_checksum = map
        .get("checksum")
        .and_then(json_string)
        .ok_or_else(|| MemoryError::Storage("migration record missing checksum".to_string()))?;

    if applied_name != expected_file_name {
        return Err(MemoryError::ConfigInvalid(format!(
            "migration name mismatch for {expected_file_name}: found {applied_name}"
        )));
    }

    if applied_checksum != expected_checksum && !is_dynamic_embedding_migration(expected_file_name)
    {
        return Err(MemoryError::ConfigInvalid(format!(
            "migration {expected_file_name} was modified after execution"
        )));
    }

    Ok(())
}

pub fn validate_applied_migration(
    existing: &Value,
    expected_file_name: &str,
    expected_checksum: &str,
) -> Result<(), MemoryError> {
    let Some(map) = existing.as_object() else {
        return Err(MemoryError::Storage(
            "stored migration bookkeeping record must be an object".to_string(),
        ));
    };

    validate_migration_identity(existing, expected_file_name, expected_checksum)?;

    let executed_at = map
        .get("executed_at")
        .and_then(json_string)
        .ok_or_else(|| {
            MemoryError::Storage("applied migration record missing executed_at".to_string())
        })?;

    if chrono::DateTime::parse_from_rfc3339(executed_at).is_err() {
        return Err(MemoryError::Storage(format!(
            "applied migration {expected_file_name} has invalid executed_at"
        )));
    }

    Ok(())
}

fn json_string(value: &Value) -> Option<&str> {
    value.as_str()
}

// ─── Migration runtime (C5: moved from client.rs) ─────────────────────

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

/// Every table the migration sequence creates.
///
/// Exposed so a test can require the selectable set to equal it. That is the
/// whole point of publishing it: the list was private, which is why the
/// allowlist in `client.rs` could name ten of these twenty-three and nothing
/// would say so.
pub const EXPECTED_SCHEMA_TABLES: &[&str] = &[
    "episode",
    "entity",
    "fact",
    "edge",
    "community",
    "event_log",
    "task",
    "script_migration",
    "query_log",
    "embedding_state",
    "embedding_job",
    "triple",
    "memory_event",
    "event_projection_job",
    "memory_capture_audit",
    "procedure_candidate",
    "claim",
    "claim_relation",
    "claim_job",
    "claim_key_alias",
    "claim_policy",
    "entity_extraction_projection",
    "inbox_revision",
    "knowledge_revision_clock",
    "knowledge_revision",
    "fact_access",
    "agent_source_identity",
    "agent_request",
    "agent_request_item",
    "agent_source_dependency",
    "agent_claim_withdrawal",
    "recall_handle",
    "recall_admission",
    "agent_assertion_identity",
    "agent_assertion_projection",
];

const EXPECTED_SCHEMA_ANALYZERS: &[&str] = &["memory_fts", "memory_fts_ru"];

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

pub(crate) async fn verify_schema_postconditions(
    client: &SurrealDbClient,
    namespace: &str,
) -> Result<(), MemoryError> {
    verify_schema_postconditions_inner(client, namespace, false).await
}

pub(crate) async fn verify_reembed_recovery_schema(
    client: &SurrealDbClient,
    namespace: &str,
) -> Result<bool, MemoryError> {
    let state = client.select_one("embedding_state:fact", namespace).await?;
    if !state
        .as_ref()
        .and_then(|s| s.get("status"))
        .and_then(Value::as_str)
        .is_some_and(|status| matches!(status, "failed" | "rebuilding"))
    {
        return Ok(false);
    }
    let info = client.query("INFO FOR TABLE fact", None, namespace).await?;
    let indexes = info_names(first_info_object(&info, "fact")?.get("indexes"), "indexes")?;
    if indexes.contains("fact_embedding_hnsw") {
        return Ok(false);
    }
    for migration in versioned_migrations() {
        let record = client
            .select_one(&migration_record_id(migration.file_name), namespace)
            .await?
            .ok_or_else(|| {
                MemoryError::Storage(format!(
                    "reembed recovery requires applied migration `{}`",
                    migration.file_name
                ))
            })?;
        let sql = render_sql_template(migration.sql, client.migration_embedding_dimension());
        validate_applied_migration_compatibility(
            &record,
            migration.file_name,
            &migration_checksum(&sql),
        )?;
        if !matches!(migration_status(&record), Some("applied") | None) {
            return Err(MemoryError::Storage(format!(
                "reembed recovery requires completed migration `{}`",
                migration.file_name
            )));
        }
    }
    verify_schema_postconditions_inner(client, namespace, true).await?;
    Ok(true)
}

async fn verify_schema_postconditions_inner(
    client: &SurrealDbClient,
    namespace: &str,
    allow_missing_embedding_index: bool,
) -> Result<(), MemoryError> {
    let db_info = client.query("INFO FOR DB", None, namespace).await?;
    let db_info = first_info_object(&db_info, "database")?;
    let tables = info_names(db_info.get("tables"), "tables")?;
    let analyzers = info_names(db_info.get("analyzers"), "analyzers")?;

    for table in EXPECTED_SCHEMA_TABLES {
        if !tables.contains(*table) {
            return Err(MemoryError::Storage(format!(
                "schema readiness failed in namespace `{namespace}`: missing table `{table}`"
            )));
        }
    }
    for analyzer in EXPECTED_SCHEMA_ANALYZERS {
        if !analyzers.contains(*analyzer) {
            return Err(MemoryError::Storage(format!(
                "schema readiness failed in namespace `{namespace}`: missing analyzer `{analyzer}`"
            )));
        }
    }

    for table in EXPECTED_SCHEMA_TABLES {
        let table_info = client
            .query(&format!("INFO FOR TABLE {table}"), None, namespace)
            .await?;
        let table_info = first_info_object(&table_info, table)?;
        let fields = info_names(table_info.get("fields"), "fields")?;
        for field in required_schema_fields(table) {
            if !fields.contains(*field) {
                return Err(MemoryError::Storage(format!(
                    "schema readiness failed in namespace `{namespace}`: missing field `{field}` on table `{table}`"
                )));
            }
        }
        for (field, expected_type) in required_context_field_types(table) {
            let actual = table_info
                .get("fields")
                .and_then(Value::as_object)
                .and_then(|definitions| definitions.get(*field))
                .ok_or_else(|| {
                    MemoryError::Storage(format!(
                        "schema readiness failed in namespace `{namespace}`: missing field definition `{field}` on table `{table}`"
                    ))
                })?;
            let compatible = if *table == "episode" && *field != "t_ref" {
                optional_field_type_matches(actual, expected_type)
            } else {
                required_field_type_matches(actual, expected_type)
            };
            if !compatible {
                return Err(MemoryError::Storage(format!(
                    "schema readiness failed in namespace `{namespace}`: field `{field}` on table `{table}` has an incompatible definition"
                )));
            }
        }
        let indexes = info_names(table_info.get("indexes"), "indexes")?;
        for index in required_schema_indexes(table) {
            if allow_missing_embedding_index && *table == "fact" && *index == "fact_embedding_hnsw"
            {
                continue;
            }
            if !indexes.contains(*index) {
                return Err(MemoryError::Storage(format!(
                    "schema readiness failed in namespace `{namespace}`: missing index `{index}` on table `{table}`"
                )));
            }
        }
        for (index, expected) in required_context_index_definitions(table) {
            let actual = table_info
                .get("indexes")
                .and_then(Value::as_object)
                .and_then(|definitions| definitions.get(*index))
                .ok_or_else(|| {
                    MemoryError::Storage(format!(
                        "schema readiness failed in namespace `{namespace}`: missing index definition `{index}` on table `{table}`"
                    ))
                })?;
            if !schema_definition_matches(actual, table, index, expected) {
                return Err(MemoryError::Storage(format!(
                    "schema readiness failed in namespace `{namespace}`: index `{index}` on table `{table}` has an incompatible definition"
                )));
            }
        }
    }

    Ok(())
}

/// Verify the HTTP-only readiness postcondition after the base catalog has
/// been brought current. This remains separate from `run_migrations`: the
/// stdio profile intentionally has no `tenant_task` table.
#[cfg(feature = "control-plane")]
pub(crate) async fn verify_schema_readiness(
    client: &SurrealDbClient,
    namespace: &str,
) -> Result<(), MemoryError> {
    verify_schema_postconditions(client, namespace).await?;
    let info = client
        .query("INFO FOR TABLE tenant_task", None, namespace)
        .await?;
    let info = first_info_object(&info, "tenant_task")?;
    let fields = info
        .get("fields")
        .and_then(Value::as_object)
        .ok_or_else(|| {
            MemoryError::Storage(format!(
                "schema readiness failed in namespace `{namespace}`: INFO FOR tenant_task returned no fields map"
            ))
        })?;
    let Some(kind) = fields.get("kind") else {
        return Err(MemoryError::Storage(format!(
            "schema readiness failed in namespace `{namespace}`: missing field `kind` on table `tenant_task`"
        )));
    };
    optional_field_type_matches(kind, "string").ok_or_else(|| MemoryError::Storage(format!(
        "schema readiness failed in namespace `{namespace}`: field `kind` on table `tenant_task` has an incompatible definition"
    )))
}

fn required_context_index_definitions(table: &str) -> &'static [(&'static str, &'static str)] {
    match table {
        "knowledge_revision" => &[("knowledge_revision_number", "fields revision unique")],
        "agent_source_dependency" => &[
            (
                "agent_source_dependency_pair",
                "fields source_id, target_source_id unique",
            ),
            (
                "agent_source_dependency_target",
                "fields target_source_id, source_id",
            ),
        ],
        "event_projection_job" => &[(
            "event_projection_job_source_version",
            "fields episode_id, processing_version unique",
        )],
        "agent_request_item" => &[(
            "agent_request_item_position",
            "fields request_id, item_index unique",
        )],
        "agent_request" => &[
            ("agent_request_identity", "fields request_id unique"),
            (
                "agent_request_key",
                "fields owner_id, operation, retry_key unique",
            ),
        ],
        "recall_handle" => &[
            ("recall_handle_actor", "fields actor, expires"),
            ("recall_handle_expiry", "fields expires"),
            ("recall_handle_issuer", "fields issuer"),
        ],
        "agent_claim_withdrawal" => &[(
            "agent_claim_withdrawal_slot",
            "fields source_episode_id, subject_key, comparison_key_hash",
        )],
        "agent_assertion_identity" => &[
            ("agent_assertion_public", "fields public_id unique"),
            ("agent_assertion_key", "fields assertion_key unique"),
        ],
        "agent_assertion_projection" => &[
            ("agent_assertion_projection_claim", "fields claim_id unique"),
            (
                "agent_assertion_projection_public",
                "fields public_id, claim_id",
            ),
        ],
        "agent_source_identity" => &[
            ("agent_source_public", "fields public_id unique"),
            ("agent_source_episode", "fields episode_id unique"),
        ],
        "fact_access" => &[(
            "fact_access_source_recent",
            "fields source_episode, last_accessed",
        )],
        "episode" => &[
            ("episode_identity_lookup", "fields identity_keys.*"),
            ("episode_episode_id", "fields episode_id"),
            ("episode_t_ref", "fields t_ref"),
            (
                "episode_content_search",
                "fields content fulltext analyzer memory_fts",
            ),
            (
                "episode_source_context",
                "fields source_group, source_position",
            ),
        ],
        "fact" => &[
            ("fact_source_episode", "fields source_episode"),
            ("fact_t_valid", "fields t_valid"),
        ],
        "edge" => &[("edge_t_valid", "fields t_valid")],
        "entity" => &[("entity_aliases", "fields aliases.*")],
        "community" => &[("community_members", "fields member_entities.*")],
        _ => &[],
    }
}

fn required_context_field_types(table: &str) -> &'static [(&'static str, &'static str)] {
    match table {
        "knowledge_revision" => &[("revision", "int")],
        "knowledge_revision_clock" => &[("latest_revision", "int")],
        "claim" => &[("corrected_by", "option<string>")],
        "agent_source_dependency" => &[("source_id", "string"), ("target_source_id", "string")],
        "event_projection_job" => &[
            ("lease_owner", "option<string>"),
            ("event_id", "option<string>"),
            ("processing_version", "option<int>"),
        ],
        "agent_request_item" => &[
            ("request_id", "string"),
            ("item_index", "int"),
            ("source_id", "option<string>"),
            ("rejection_code", "option<string>"),
            ("rejection_message", "option<string>"),
            ("rejection_field", "option<string>"),
        ],
        "agent_request" => &[
            ("request_id", "string"),
            ("owner_id", "string"),
            ("operation", "string"),
            ("retry_key", "string"),
            ("payload_digest", "string"),
        ],
        "recall_handle" => &[
            ("actor", "string"),
            ("issuer", "string"),
            ("touched", "datetime"),
            ("expires", "datetime"),
            ("sealed", "string"),
        ],
        "recall_admission" => &[("sequence", "int")],
        "agent_claim_withdrawal" => &[
            ("source_episode_id", "string"),
            ("subject_key", "string"),
            ("comparison_key_hash", "string"),
            ("reason", "string"),
            ("revision", "int"),
            ("withdrawn_at", "datetime"),
            ("attempt", "string"),
        ],
        "agent_assertion_identity" => &[("public_id", "string"), ("assertion_key", "string")],
        "agent_assertion_projection" => &[("claim_id", "string"), ("public_id", "string")],
        "agent_source_identity" => &[
            ("public_id", "string"),
            ("episode_id", "string"),
            ("withdrawal_revision", "option<int>"),
            ("withdrawal_reason", "option<string>"),
            ("withdrawal_attempt", "option<string>"),
            ("withdrawn_at", "option<datetime>"),
        ],
        "episode" => &[
            ("source_group", "string"),
            ("source_position", "int"),
            ("agent_interpretation", "string"),
            ("declared_origin", "string"),
            ("external_source_ref", "string"),
            ("valid_from_hint", "datetime"),
            ("name_origin", "string"),
            ("identity_name", "string"),
            ("identity_aliases", "array<string>"),
            ("identity_keys", "array<string>"),
            ("t_ref", "option<datetime>"),
        ],
        "fact_access" => &[
            ("source_episode", "string"),
            ("access_count", "int"),
            ("last_accessed", "option<datetime>"),
        ],
        _ => &[],
    }
}

fn schema_definition_matches(
    definition: &Value,
    table: &str,
    index: &str,
    expected_selector: &str,
) -> bool {
    if table == "fact_access"
        || table == "knowledge_revision"
        || table == "agent_source_identity"
        || table == "agent_request"
        || table == "agent_request_item"
        || table == "agent_source_dependency"
        || table == "recall_handle"
        || table == "agent_claim_withdrawal"
        || table == "agent_assertion_identity"
        || table == "agent_assertion_projection"
    {
        // INFO renders the complete column list and appends any non-default
        // index kind before the optional comment.
        let definition = schema_text(definition);
        let statement = definition
            .split_once(" comment ")
            .map_or(definition.as_str(), |(statement, _)| statement);
        return statement == format!("define index {index} on {table} {expected_selector}");
    }
    let actual = compact_schema_text(definition);
    let table_token = format!("ontable{}", compact_schema_token(table));
    let short_table_token = format!("on{}", compact_schema_token(table));
    let index = compact_schema_token(index);
    let expected_selector = compact_schema_token(expected_selector);
    let has_table = actual.contains(&table_token) || actual.contains(&short_table_token);
    has_table && actual.contains(&index) && actual.contains(&expected_selector)
}

fn schema_text(value: &Value) -> String {
    value
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| value.to_string())
        .to_ascii_lowercase()
}

fn required_field_type_matches(definition: &Value, expected_type: &str) -> bool {
    let text = schema_text(definition);
    let mut tokens = text.split_whitespace();
    if tokens.find(|token| *token == "type").is_none() {
        return false;
    }
    // SurrealDB may display option<T> as `none | T`. Compare the entire
    // declared type, excluding field clauses, rather than a substring that
    // could come from an additional union member or an assertion literal.
    let declared: String = tokens
        .take_while(|token| {
            !matches!(
                *token,
                "assert"
                    | "default"
                    | "value"
                    | "readonly"
                    | "reference"
                    | "flexible"
                    | "computed"
                    | "permissions"
                    | "comment"
            )
        })
        .collect();
    if declared == expected_type {
        return true;
    }
    expected_type
        .strip_circumfix("option<", '>')
        .is_some_and(|inner| {
            declared == format!("none|{inner}") || declared == format!("{inner}|none")
        })
}

fn optional_field_type_matches(definition: &Value, inner_type: &str) -> bool {
    let text = schema_text(definition);
    text.contains(&format!("option<{inner_type}>"))
        || compact_schema_token(&text)
            .contains(&format!("typenone{}", compact_schema_token(inner_type)))
}

fn compact_schema_text(value: &Value) -> String {
    compact_schema_token(&schema_text(value))
}

fn compact_schema_token(value: &str) -> String {
    value
        .chars()
        .filter(|character| character.is_ascii_alphanumeric() || matches!(character, '_' | '.'))
        .collect()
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
            client
                .execute_migration_script(&rendered_sql, namespace)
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
            && verify_schema_postconditions(client, namespace)
                .await
                .is_ok()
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

/// The namespace must be offline to older writers during this upgrade. New
/// workers are admitted only after this lease-protected, resumable copy settles.
/// Neither a replay nor a conflicting existing side row overwrites newer heat.
async fn backfill_fact_access(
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
async fn reconcile_fact_access(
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

async fn create_migration_lease(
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
            if super::client::is_record_already_exists_error(&message) =>
        {
            Ok(false)
        }
        Err(error) => Err(error),
    }
}

async fn claim_existing_migration(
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

async fn mark_migration_failed(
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

async fn mark_migration_applied(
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

fn required_schema_fields(table: &str) -> &'static [&'static str] {
    match table {
        "agent_request_item" => &[
            "request_id",
            "item_index",
            "source_id",
            "rejection_code",
            "rejection_message",
            "rejection_field",
        ],
        "agent_request" => &[
            "request_id",
            "owner_id",
            "operation",
            "retry_key",
            "payload_digest",
        ],
        "agent_claim_withdrawal" => &[
            "source_episode_id",
            "subject_key",
            "comparison_key_hash",
            "reason",
            "revision",
            "withdrawn_at",
            "attempt",
        ],
        "agent_assertion_identity" => &["public_id", "assertion_key"],
        "agent_assertion_projection" => &["claim_id", "public_id"],
        "agent_source_identity" => &[
            "public_id",
            "episode_id",
            "withdrawal_revision",
            "withdrawal_attempt",
            "withdrawal_reason",
            "withdrawn_at",
        ],
        "agent_source_dependency" => &["source_id", "target_source_id"],
        "fact_access" => &["source_episode", "access_count", "last_accessed"],
        "episode" => &[
            "episode_id",
            "source_type",
            "source_id",
            "content",
            "t_ref",
            "t_ingested",
            "policy_tags",
        ],
        "entity" => &[
            "entity_id",
            "entity_type",
            "canonical_name",
            "canonical_name_normalized",
            "aliases",
        ],
        "fact" => &[
            "fact_id",
            "fact_type",
            "content",
            "quote",
            "source_episode",
            "t_valid",
            "t_ingested",
            "confidence",
            "entity_links",
            "policy_tags",
            "provenance",
            "index_keys",
            "access_count",
            "last_accessed",
        ],
        "edge" => &[
            "edge_id",
            "in",
            "relation",
            "out",
            "strength",
            "confidence",
            "provenance",
            "t_valid",
            "t_ingested",
            "origin",
        ],
        "community" => &["community_id", "member_entities", "summary", "updated_at"],
        "event_log" => &[
            "ts",
            "op",
            "args",
            "result",
            "access",
            "transport",
            "content_type",
            "session_vars",
        ],
        "task" => &["status", "title", "due_date"],
        "script_migration" => &[
            "script_name",
            "executed_at",
            "checksum",
            "status",
            "owner",
            "lease_expires_at",
            "started_at",
            "last_error",
        ],
        "query_log" => &[
            "query_log_id",
            "logged_at",
            "query",
            "view_mode",
            "result_count",
            "latency_ms",
            "cache_hit",
        ],
        "embedding_state" => &["status", "updated_at"],
        "embedding_job" => &[
            "job_id",
            "status",
            "target_signature",
            "provider",
            "dimension",
            "namespaces",
            "requested_at",
            "total_facts",
            "processed_facts",
            "succeeded_facts",
            "failed_facts",
            "namespace_progress",
        ],
        "triple" => &[
            "namespace",
            "subject",
            "predicate",
            "object",
            "confidence",
            "source_fact_id",
            "t_ingested",
        ],
        "memory_event" => &[
            "event_id",
            "event_kind",
            "task_fingerprint",
            "disposition",
            "trust_class",
            "origin_kind",
            "created_at",
        ],
        "event_projection_job" => &[
            "job_id",
            "event_id",
            "status",
            "attempts",
            "max_attempts",
            "origin_kind",
            "created_at",
            "lease_expires_at",
            "lease_owner",
            "processing_version",
        ],
        "memory_capture_audit" => &[
            "audit_id",
            "event_id",
            "content_hash",
            "content_byte_len",
            "disposition",
            "reason_codes",
            "created_at",
        ],
        "procedure_candidate" => &[
            "candidate_id",
            "namespace",
            "task_fingerprint",
            "normalized_task",
            "status",
            "trust_floor",
            "success_count",
            "failure_count",
            "evidence_count",
            "origin_kind",
            "created_at",
            "updated_at",
        ],
        "claim" => &[
            "corrected_by",
            "claim_id",
            "namespace",
            "source_fact_id",
            "source_episode_id",
            "policy_tags",
            "access_policy_fingerprint",
            "schema_family",
            "schema_version",
            "subject",
            "subject_key",
            "comparison_key",
            "comparison_key_hash",
            "qualifiers",
            "qualifier_hash",
            "slot_fingerprint",
            "value",
            "cardinality",
            "observed_at",
            "validity_source",
            "derivation",
            "extractor_fingerprint",
            "t_ingested",
            "identity_version",
        ],
        "claim_relation" => &[
            "claim_relation_id",
            "left_claim_id",
            "right_claim_id",
            "pair_fingerprint",
            "outcome",
            "schema_family",
            "schema_version",
            "left_fact_id",
            "right_fact_id",
            "reason_code",
            "evidence",
            "evaluator_version",
            "context_fingerprint",
            "evaluated_at",
            "policy_tags",
            "t_ingested",
        ],
        "claim_job" => &[
            "job_id",
            "kind",
            "namespace",
            "extractor_fingerprint",
            "status",
            "cursor",
            "lease_owner",
            "lease_expires_at",
            "processed",
            "succeeded",
            "skipped",
            "failed",
            "retry_count",
            "created_at",
            "updated_at",
        ],
        "claim_key_alias" => &[
            "alias_id",
            "schema_family",
            "canonical_key_hash",
            "alias_key_hash",
            "registry_version",
            "confirmed_by",
            "t_ingested",
        ],
        "claim_policy" => &[
            "policy_id",
            "schema_family",
            "schema_version",
            "policy_fingerprint",
            "definition",
            "t_ingested",
        ],
        "entity_extraction_projection" => &[
            "episode_id",
            "scope",
            "t_ingested",
            "t_created",
            "fingerprint",
            "entity_ids",
        ],
        "inbox_revision" => &[
            "revision_id",
            "lineage",
            "relative_path",
            "content_sha256",
            "source_type",
            "t_ref",
            "prepared_content",
            "state",
            "processing_stage",
            "expected_episode_id",
            "episode_id",
            "attempt_count",
            "failure_count",
            "retry_generation",
            "lease_owner",
            "lease_expires_at",
            "failure_class",
            "last_error",
            "discovered_at",
            "updated_at",
            "processed_at",
        ],
        _ => &[],
    }
}

fn required_schema_indexes(table: &str) -> &'static [&'static str] {
    match table {
        "agent_request_item" => &["agent_request_item_position"],
        "agent_request" => &["agent_request_identity", "agent_request_key"],
        "agent_claim_withdrawal" => &["agent_claim_withdrawal_slot"],
        "agent_assertion_identity" => &["agent_assertion_public", "agent_assertion_key"],
        "agent_assertion_projection" => &[
            "agent_assertion_projection_claim",
            "agent_assertion_projection_public",
        ],
        "agent_source_identity" => &["agent_source_public", "agent_source_episode"],
        "agent_source_dependency" => &[
            "agent_source_dependency_pair",
            "agent_source_dependency_target",
        ],
        "fact_access" => &["fact_access_source_recent"],
        "episode" => &[
            "episode_source_id",
            "episode_project",
            "episode_episode_id",
            "episode_t_ref",
            "episode_content_search",
        ],
        "entity" => &[
            "entity_canonical_name",
            "entity_canonical_name_normalized",
            "entity_aliases",
        ],
        "fact" => &[
            "fact_content_search",
            "fact_embedding_hnsw",
            "fact_index_keys_search",
            "fact_project",
            "fact_project_type",
            "fact_claim_backfill_cursor_idx",
            "fact_source_episode",
            "fact_t_valid",
        ],
        "edge" => &[
            "edge_relation",
            "edge_in",
            "edge_out",
            "edge_from_to_idx",
            "edge_temporal_idx",
            "edge_t_valid",
        ],
        "community" => &["community_summary_search", "community_members"],
        "query_log" => &[
            "query_log_scope_logged_at",
            "query_log_logged_at",
            "query_log_scope_resolved_view_logged_at",
        ],
        "triple" => &[
            "triple_subject_idx",
            "triple_predicate_idx",
            "triple_spo_idx",
        ],
        "memory_event" => &[
            "memory_event_id",
            "memory_event_session_kind",
            "memory_event_disposition",
        ],
        "event_projection_job" => &[
            "event_projection_job_id",
            "event_projection_job_status",
            "event_projection_job_lease",
            "event_projection_job_event",
            "event_projection_job_source_version",
        ],
        "memory_capture_audit" => &[
            "memory_capture_audit_id",
            "memory_capture_audit_event",
            "memory_capture_audit_disposition",
        ],
        "procedure_candidate" => &[
            "procedure_candidate_id",
            "procedure_candidate_scope_project",
            "procedure_candidate_status",
        ],
        "claim" => &["claim_slot_cursor_idx", "claim_source_projection_idx"],
        "claim_relation" => &[
            "claim_relation_left_active_idx",
            "claim_relation_right_active_idx",
            "claim_relation_context_idx",
            "claim_relation_left_fact_active_idx",
            "claim_relation_right_fact_active_idx",
            "claim_relation_schema_outcome_active_idx",
        ],
        "claim_job" => &["claim_job_lease_idx", "claim_job_fact_idx"],
        "claim_key_alias" => &["claim_alias_lookup_idx"],
        "claim_policy" => &["claim_policy_lookup_idx"],
        "entity_extraction_projection" => &[
            "entity_extraction_projection_episode_idx",
            "entity_extraction_projection_ingested_idx",
        ],
        "inbox_revision" => &[
            "inbox_revision_state_lease",
            "inbox_revision_lineage_hash_unique",
            "inbox_revision_relative_path",
        ],
        _ => &[],
    }
}

fn first_info_object<'a>(
    value: &'a Value,
    resource: &str,
) -> Result<&'a serde_json::Map<String, Value>, MemoryError> {
    let object = match value {
        Value::Array(values) => values.first(),
        Value::Object(_) => Some(value),
        _ => None,
    }
    .and_then(Value::as_object)
    .ok_or_else(|| {
        MemoryError::Storage(format!(
            "schema readiness failed: INFO FOR {resource} returned no object"
        ))
    })?;
    Ok(object)
}

fn info_names(
    value: Option<&Value>,
    resource: &str,
) -> Result<std::collections::HashSet<String>, MemoryError> {
    value
        .and_then(Value::as_object)
        .map(|object| object.keys().cloned().collect())
        .ok_or_else(|| {
            MemoryError::Storage(format!(
                "schema readiness failed: INFO FOR {resource} returned no `{resource}` map"
            ))
        })
}

fn migration_record_body(record_id: &str) -> Result<&str, MemoryError> {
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

fn migration_owner() -> String {
    format!(
        "{}:{}",
        std::process::id(),
        std::thread::current().name().unwrap_or("migration")
    )
}

fn migration_status(record: &Value) -> Option<&str> {
    record.get("status").and_then(Value::as_str)
}

fn migration_lease_is_active(record: &Value) -> bool {
    let Some(lease) = record
        .get("lease_expires_at")
        .and_then(Value::as_str)
        .and_then(|value| chrono::DateTime::parse_from_rfc3339(value).ok())
    else {
        return false;
    };
    lease > chrono::Utc::now()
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
mod tests {
    use super::*;

    /// Integration regression: a reclaimed lease must fence the stale runner's
    /// terminal transition even when its backfill found an empty tail.
    #[tokio::test]
    async fn stale_migration_owner_cannot_mark_applied() {
        let namespace = "migration_stale_applied";
        let client = SurrealDbClient::connect_in_memory("memory", namespace, "error")
            .await
            .expect("in-memory migration store");
        ensure_migration_runner_schema(&client, namespace)
            .await
            .expect("runner schema");
        let id = migration_record_id("057_fact_access_isolation.surql");
        create_migration_lease(
            &client,
            &id,
            "057_fact_access_isolation.surql",
            "checksum",
            "old-owner",
            namespace,
        )
        .await
        .expect("initial lease");
        client
            .query(
                "UPDATE script_migration SET owner = 'new-owner' WHERE owner = 'old-owner'",
                None,
                namespace,
            )
            .await
            .expect("deterministic lease takeover");

        let result = mark_migration_applied(
            &client,
            &id,
            "057_fact_access_isolation.surql",
            "checksum",
            "old-owner",
            namespace,
        )
        .await;

        assert!(result.is_err(), "stale runner must not report readiness");
        let ledger = client
            .select_one(&id, namespace)
            .await
            .expect("read ledger")
            .expect("ledger exists");
        assert_eq!(ledger["status"], "applying");
        assert_eq!(ledger["owner"], "new-owner");
    }

    #[tokio::test]
    async fn stale_migration_owner_cannot_mark_failed() {
        let namespace = "migration_stale_failed";
        let client = SurrealDbClient::connect_in_memory("memory", namespace, "error")
            .await
            .expect("in-memory migration store");
        ensure_migration_runner_schema(&client, namespace)
            .await
            .expect("runner schema");
        let id = migration_record_id("057_fact_access_isolation.surql");
        create_migration_lease(
            &client,
            &id,
            "057_fact_access_isolation.surql",
            "checksum",
            "old-owner",
            namespace,
        )
        .await
        .expect("initial lease");
        client
            .query(
                "UPDATE script_migration SET owner = 'new-owner' WHERE owner = 'old-owner'",
                None,
                namespace,
            )
            .await
            .expect("deterministic lease takeover");
        let before = client
            .select_one(&id, namespace)
            .await
            .expect("ledger before");

        let result =
            mark_migration_failed(&client, &id, "old-owner", "stale failure", namespace).await;

        assert!(result.is_err(), "stale failure must report lost ownership");
        assert_eq!(
            client
                .select_one(&id, namespace)
                .await
                .expect("ledger after"),
            before
        );
    }

    #[tokio::test]
    async fn catalog_replay_does_not_recreate_index_during_reembedding() {
        let namespace = "reembed_catalog_replay";
        let client = SurrealDbClient::connect_in_memory("memory", namespace, "error")
            .await
            .expect("connect");
        run_migrations(&client, namespace)
            .await
            .expect("initial catalog");
        client
            .query(
                "CREATE embedding_state:fact SET status = 'rebuilding', updated_at = time::now()",
                None,
                namespace,
            )
            .await
            .expect("maintenance marker");
        client
            .query(
                "REMOVE INDEX fact_embedding_hnsw ON TABLE fact",
                None,
                namespace,
            )
            .await
            .expect("remove index");
        let _result = run_migrations(&client, namespace).await;
        let info = client
            .query("INFO FOR TABLE fact", None, namespace)
            .await
            .expect("index definitions");
        assert!(
            !info.to_string().contains("fact_embedding_hnsw"),
            "catalog must leave index ownership to reembed"
        );
    }

    // Real-store integration cases: IF NOT EXISTS must not make an
    // incompatible pre-existing field definition appear ready.
    macro_rules! incompatible_fact_access_field {
        ($name:ident, $field:literal, $wrong_type:literal) => {
            #[tokio::test]
            async fn $name() {
                let namespace = stringify!($name);
                let client = SurrealDbClient::connect_in_memory("memory", namespace, "error")
                    .await
                    .expect("in-memory migration store");
                run_migrations(&client, namespace)
                    .await
                    .expect("valid schema");
                client
                    .query(
                        concat!(
                            "DEFINE FIELD OVERWRITE ",
                            $field,
                            " ON fact_access TYPE ",
                            $wrong_type
                        ),
                        None,
                        namespace,
                    )
                    .await
                    .expect("install incompatible field");

                let error = verify_schema_postconditions(&client, namespace)
                    .await
                    .expect_err("incompatible field must block readiness");

                assert!(
                    error.to_string().contains(concat!("field `", $field, "`")),
                    "{error}"
                );
            }
        };
    }

    incompatible_fact_access_field!(
        fact_access_readiness_rejects_string_counter,
        "access_count",
        "string"
    );
    incompatible_fact_access_field!(
        fact_access_readiness_rejects_optional_source,
        "source_episode",
        "option<string>"
    );
    incompatible_fact_access_field!(
        fact_access_readiness_rejects_string_timestamp,
        "last_accessed",
        "string"
    );
    incompatible_fact_access_field!(
        fact_access_readiness_rejects_union_timestamp,
        "last_accessed",
        "option<datetime> | string"
    );
    incompatible_fact_access_field!(
        fact_access_readiness_rejects_type_named_in_assertion,
        "last_accessed",
        "string ASSERT $value != 'option<datetime>'"
    );

    #[test]
    fn versioned_migrations_includes_embedding_rebuild_maintenance() {
        assert!(
            versioned_migrations()
                .iter()
                .any(|migration| migration.file_name == "019_embedding_rebuild_maintenance.surql")
        );
        assert!(versioned_migrations().iter().any(|migration| {
            migration.file_name == "020_embedding_job_namespace_progress_flexible.surql"
        }));
        assert!(versioned_migrations().iter().any(|migration| {
            migration.file_name == "021_query_log_retrieval_diagnostics.surql"
        }));
    }

    #[test]
    fn versioned_migrations_includes_026_cyrillic_fts_active() {
        // 025 defines `memory_fts_ru` but binds no index to it; 026 is what
        // actually activates Russian stemming on the FTS indexes. Both must
        // be registered so the schema is query-correct for Cyrillic content.
        assert!(
            versioned_migrations()
                .iter()
                .any(|migration| migration.file_name == "026_cyrillic_fts_active.surql")
        );
    }

    #[test]
    fn versioned_migrations_includes_027_agent_memory_lifecycle() {
        let migrations = versioned_migrations();
        assert!(
            migrations
                .iter()
                .any(|migration| migration.file_name == "027_agent_memory_lifecycle.surql")
        );
    }

    #[test]
    fn versioned_migrations_includes_028_procedural_memory() {
        let migrations = versioned_migrations();
        assert!(
            migrations
                .iter()
                .any(|migration| migration.file_name == "028_procedural_memory.surql")
        );
    }

    #[test]
    fn versioned_migrations_includes_031_entity_extraction_projection() {
        let migrations = versioned_migrations();
        assert!(
            migrations
                .iter()
                .any(|migration| migration.file_name == "031_entity_extraction_projection.surql")
        );
    }

    #[test]
    fn versioned_migrations_includes_032_scope_free_expand() {
        let migrations = versioned_migrations();
        assert!(migrations.iter().any(|migration| {
            migration.file_name == "032_scope_free_active_namespace_expand.surql"
        }));
    }

    #[test]
    fn versioned_migrations_includes_edge_provenance_schema_fix() {
        assert!(
            versioned_migrations()
                .iter()
                .any(|migration| { migration.file_name == "034_edge_provenance_schema_fix.surql" })
        );
    }

    #[tokio::test]
    async fn provenance_migrations_apply_when_both_are_pending_and_when_034_is_applied() {
        let fresh_namespace = "migration_order_fresh";
        let fresh_client = SurrealDbClient::connect_in_memory("memory", fresh_namespace, "error")
            .await
            .expect("connect fresh in-memory SurrealDB");

        run_migrations(&fresh_client, fresh_namespace)
            .await
            .expect("fresh catalog should apply 034 before nested provenance fields in 022");

        let namespace = "migration_resume_partial";
        let client = SurrealDbClient::connect_in_memory("memory", namespace, "error")
            .await
            .expect("connect partially migrated in-memory SurrealDB");
        let initial_schema = render_sql_template(
            include_str!("../../migrations/__Initial.surql"),
            client.migration_embedding_dimension(),
        );
        match client
            .execute_migration_script(&initial_schema, namespace)
            .await
        {
            Ok(()) => {}
            Err(MemoryError::Storage(message)) => assert!(
                is_tolerable_initial_schema_error(&message),
                "initial schema failed for an unexpected reason: {message}"
            ),
            Err(error) => panic!("initial schema failed with an unexpected error: {error}"),
        }
        ensure_migration_runner_schema(&client, namespace)
            .await
            .expect("create migration runner schema");
        let migration_034 = versioned_migrations()
            .iter()
            .find(|migration| migration.file_name == "034_edge_provenance_schema_fix.surql")
            .expect("034 is registered");
        apply_versioned_migration(&client, namespace, migration_034)
            .await
            .expect("apply 034 while 022 remains pending");

        run_migrations(&client, namespace)
            .await
            .expect("pending 022 should apply while already-applied 034 remains skipped");

        let migration_034_id = migration_record_id("034_edge_provenance_schema_fix.surql");
        let migration_022_id = migration_record_id("022_structured_provenance.surql");
        assert!(
            client
                .select_one(&migration_034_id, namespace)
                .await
                .expect("read 034 ledger")
                .is_some()
        );
        assert!(
            client
                .select_one(&migration_022_id, namespace)
                .await
                .expect("read 022 ledger")
                .is_some()
        );
    }

    #[test]
    fn versioned_migrations_includes_optional_claim_legacy_identity() {
        assert!(versioned_migrations().iter().any(|migration| {
            migration.file_name == "035_claim_legacy_identity_optional.surql"
        }));
    }

    #[test]
    fn versioned_migrations_includes_migration_runner_state() {
        assert!(
            versioned_migrations()
                .iter()
                .any(|migration| { migration.file_name == "036_migration_runner_state.surql" })
        );
    }

    #[test]
    fn versioned_migrations_includes_039_filesystem_ingestion() {
        assert!(
            versioned_migrations()
                .iter()
                .any(|migration| { migration.file_name == "039_filesystem_ingestion.surql" })
        );
    }

    #[test]
    fn versioned_migrations_includes_056_knowledge_revisions() {
        let migration = versioned_migrations()
            .iter()
            .find(|migration| migration.file_name == "056_knowledge_revisions.surql")
            .expect("knowledge revisions migration");

        assert!(migration.sql.contains("knowledge_revision_clock"));
        assert!(migration.sql.contains("known_revision ON fact"));
        assert!(migration.sql.contains("closed_revision ON claim_relation"));
    }

    #[test]
    fn versioned_migrations_have_no_duplicate_file_names() {
        let mut names: Vec<&str> = versioned_migrations()
            .iter()
            .map(|migration| migration.file_name)
            .collect();
        names.sort_unstable();
        let initial_len = names.len();
        names.dedup();
        assert_eq!(
            names.len(),
            initial_len,
            "duplicate migration file names detected"
        );
    }

    #[test]
    fn validate_migration_identity_accepts_recoverable_in_progress_records() {
        for status in ["applying", "failed"] {
            let existing = serde_json::json!({
                "script_name": "032_scope_free_active_namespace_expand.surql",
                "checksum": "expected-checksum",
                "status": status
            });

            assert!(
                validate_migration_identity(
                    &existing,
                    "032_scope_free_active_namespace_expand.surql",
                    "expected-checksum"
                )
                .is_ok()
            );
        }
    }

    #[test]
    fn validate_migration_identity_rejects_changed_name_or_checksum() {
        let existing = serde_json::json!({
            "script_name": "032_scope_free_active_namespace_expand.surql",
            "checksum": "expected-checksum",
            "status": "applying"
        });

        let name_error = validate_migration_identity(
            &existing,
            "033_claim_identity_version.surql",
            "expected-checksum",
        )
        .expect_err("a changed migration name must fail closed");
        assert!(name_error.to_string().contains("name mismatch"));

        let checksum_error = validate_migration_identity(
            &existing,
            "032_scope_free_active_namespace_expand.surql",
            "different-checksum",
        )
        .expect_err("a changed migration checksum must fail closed");
        assert!(checksum_error.to_string().contains("modified"));
    }

    #[test]
    fn validate_applied_migration_requires_executed_at() {
        let existing = serde_json::json!({
            "script_name": "032_scope_free_active_namespace_expand.surql",
            "checksum": "expected-checksum",
            "status": "applied"
        });

        let error = validate_applied_migration(
            &existing,
            "032_scope_free_active_namespace_expand.surql",
            "expected-checksum",
        )
        .expect_err("applied records need a valid completion timestamp");
        assert!(error.to_string().contains("executed_at"));
    }

    #[test]
    fn validate_applied_migration_allows_dynamic_embedding_checksum_drift_for_008() {
        let existing = serde_json::json!({
            "script_name": "008_fact_semantic_embeddings.surql",
            "checksum": "checksum-from-384-database",
            "executed_at": "2026-04-30T00:00:00Z"
        });

        let result = validate_applied_migration(
            &existing,
            "008_fact_semantic_embeddings.surql",
            "checksum-from-1536-render",
        );

        assert!(result.is_ok());
    }

    #[test]
    fn migration_compatibility_allows_recovery_without_executed_at() {
        for status in ["applying", "failed"] {
            let existing = serde_json::json!({
                "script_name": "032_scope_free_active_namespace_expand.surql",
                "checksum": "expected-checksum",
                "status": status
            });

            validate_applied_migration_compatibility(
                &existing,
                "032_scope_free_active_namespace_expand.surql",
                "expected-checksum",
            )
            .expect("recoverable migration records do not need executed_at");
        }
    }

    #[test]
    fn migration_compatibility_rejects_changed_recovery_record() {
        let existing = serde_json::json!({
            "script_name": "032_scope_free_active_namespace_expand.surql",
            "checksum": "expected-checksum",
            "status": "failed"
        });

        let error = validate_applied_migration_compatibility(
            &existing,
            "032_scope_free_active_namespace_expand.surql",
            "different-checksum",
        )
        .expect_err("recovery must not bypass checksum validation");
        assert!(error.to_string().contains("modified"));
    }

    #[test]
    fn migration_lease_activity_is_conservative() {
        let future = (chrono::Utc::now() + chrono::Duration::minutes(1)).to_rfc3339();
        let past = (chrono::Utc::now() - chrono::Duration::minutes(1)).to_rfc3339();

        assert!(migration_lease_is_active(&serde_json::json!({
            "lease_expires_at": future
        })));
        assert!(!migration_lease_is_active(&serde_json::json!({
            "lease_expires_at": past
        })));
        assert!(!migration_lease_is_active(&serde_json::json!({
            "lease_expires_at": "not-a-datetime"
        })));
        assert!(!migration_lease_is_active(&serde_json::json!({})));
    }

    #[test]
    fn initial_schema_tolerates_known_idempotent_definition_conflicts() {
        let message = [
            "statement 0: The table 'episode' already exists",
            "statement 1: The field 'episode_id' already exists",
            "statement 2: The analyzer 'memory_fts' already exists",
            "statement 3: The index 'fact_content_search' already exists",
            "statement 4: An error occurred: FLEXIBLE can only be used in SCHEMAFULL tables",
        ]
        .join("\n");
        let message = format!("SurrealDB query statement errors:\n{message}");

        for line in message.lines().skip(1) {
            let error = line.split_once(": ").map_or(line, |(_, error)| error);
            assert!(
                is_tolerable_initial_schema_conflict(error),
                "unexpectedly rejected known conflict: {error:?}"
            );
        }
        assert!(is_tolerable_initial_schema_error(&message));
        assert!(is_tolerable_initial_schema_error(
            "The table 'episode' already exists"
        ));
    }

    #[test]
    fn initial_schema_rejects_unknown_or_mixed_definition_errors() {
        assert!(!is_tolerable_initial_schema_error(
            "SurrealDB query statement errors:\\nstatement 0: The table 'episode' already exists\\nstatement 1: analyzer error"
        ));
        assert!(!is_tolerable_initial_schema_error(
            "The table 'future_table' already exists"
        ));
        assert!(!is_tolerable_initial_schema_error(
            "The field 'future_field' already exists"
        ));
        assert!(!is_tolerable_initial_schema_error(
            "The analyzer 'future_analyzer' already exists"
        ));
        assert!(!is_tolerable_initial_schema_error(
            "The index 'future_index' already exists"
        ));
    }

    #[tokio::test]
    async fn schema_postconditions_reject_missing_required_resources() {
        let client = SurrealDbClient::connect_in_memory("test_db", "test", "warn")
            .await
            .expect("in-memory db");

        client
            .query(
                "DEFINE TABLE episode SCHEMAFULL; DEFINE FIELD episode_id ON episode TYPE string;",
                None,
                "test",
            )
            .await
            .expect("seed partial schema");

        let error = verify_schema_postconditions(&client, "test")
            .await
            .expect_err("partial schema must fail readiness");
        let message = error.to_string();
        assert!(message.contains("missing table"));
        assert!(message.contains("entity"));
    }
}
