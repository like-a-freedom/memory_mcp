//! Ordered scripts and immutable catalog fingerprints.
use crate::MemoryError;
use serde_json::Value;
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Copy)]
pub struct MigrationScript {
    pub file_name: &'static str,
    pub sql: &'static str,
}

pub fn versioned_migrations() -> &'static [MigrationScript] {
    &[
        MigrationScript {
            file_name: "006_simplified_search_redesign.surql",
            sql: include_str!("../../../migrations/006_simplified_search_redesign.surql"),
        },
        MigrationScript {
            file_name: "007_episode_archival_fields.surql",
            sql: include_str!("../../../migrations/007_episode_archival_fields.surql"),
        },
        MigrationScript {
            file_name: "008_fact_semantic_embeddings.surql",
            sql: include_str!("../../../migrations/008_fact_semantic_embeddings.surql"),
        },
        MigrationScript {
            file_name: "009_adaptive_memory_alignment.surql",
            sql: include_str!("../../../migrations/009_adaptive_memory_alignment.surql"),
        },
        MigrationScript {
            file_name: "010_coerce_t_ingested_to_datetime.surql",
            sql: include_str!("../../../migrations/010_coerce_t_ingested_to_datetime.surql"),
        },
        MigrationScript {
            file_name: "016_project_tag.surql",
            sql: include_str!("../../../migrations/016_project_tag.surql"),
        },
        MigrationScript {
            file_name: "017_edge_origin.surql",
            sql: include_str!("../../../migrations/017_edge_origin.surql"),
        },
        MigrationScript {
            file_name: "018_query_log.surql",
            sql: include_str!("../../../migrations/018_query_log.surql"),
        },
        MigrationScript {
            file_name: "019_embedding_rebuild_maintenance.surql",
            sql: include_str!("../../../migrations/019_embedding_rebuild_maintenance.surql"),
        },
        MigrationScript {
            file_name: "020_embedding_job_namespace_progress_flexible.surql",
            sql: include_str!(
                "../../../migrations/020_embedding_job_namespace_progress_flexible.surql"
            ),
        },
        MigrationScript {
            file_name: "021_query_log_retrieval_diagnostics.surql",
            sql: include_str!("../../../migrations/021_query_log_retrieval_diagnostics.surql"),
        },
        // Migration 034 defines edge.provenance, which 022 extends with nested
        // fields. Keep the historical SQL immutable and order the runner by
        // this dependency for fresh SurrealDB 4 catalogs.
        MigrationScript {
            file_name: "034_edge_provenance_schema_fix.surql",
            sql: include_str!("../../../migrations/034_edge_provenance_schema_fix.surql"),
        },
        MigrationScript {
            file_name: "022_structured_provenance.surql",
            sql: include_str!("../../../migrations/022_structured_provenance.surql"),
        },
        MigrationScript {
            file_name: "023_edge_composite_indexes.surql",
            sql: include_str!("../../../migrations/023_edge_composite_indexes.surql"),
        },
        MigrationScript {
            file_name: "024_triples.surql",
            sql: include_str!("../../../migrations/024_triples.surql"),
        },
        MigrationScript {
            file_name: "025_cyrillic_fts.surql",
            sql: include_str!("../../../migrations/025_cyrillic_fts.surql"),
        },
        MigrationScript {
            file_name: "026_cyrillic_fts_active.surql",
            sql: include_str!("../../../migrations/026_cyrillic_fts_active.surql"),
        },
        MigrationScript {
            file_name: "027_agent_memory_lifecycle.surql",
            sql: include_str!("../../../migrations/027_agent_memory_lifecycle.surql"),
        },
        MigrationScript {
            file_name: "028_procedural_memory.surql",
            sql: include_str!("../../../migrations/028_procedural_memory.surql"),
        },
        MigrationScript {
            file_name: "029_claim_reconciliation.surql",
            sql: include_str!("../../../migrations/029_claim_reconciliation.surql"),
        },
        MigrationScript {
            file_name: "030_claim_reconciliation_hardening.surql",
            sql: include_str!("../../../migrations/030_claim_reconciliation_hardening.surql"),
        },
        MigrationScript {
            file_name: "031_entity_extraction_projection.surql",
            sql: include_str!("../../../migrations/031_entity_extraction_projection.surql"),
        },
        MigrationScript {
            file_name: "032_scope_free_active_namespace_expand.surql",
            sql: include_str!("../../../migrations/032_scope_free_active_namespace_expand.surql"),
        },
        MigrationScript {
            file_name: "033_claim_identity_version.surql",
            sql: include_str!("../../../migrations/033_claim_identity_version.surql"),
        },
        MigrationScript {
            file_name: "035_claim_legacy_identity_optional.surql",
            sql: include_str!("../../../migrations/035_claim_legacy_identity_optional.surql"),
        },
        MigrationScript {
            file_name: "036_migration_runner_state.surql",
            sql: include_str!("../../../migrations/036_migration_runner_state.surql"),
        },
        MigrationScript {
            file_name: "037_triple_legacy_namespace_optional.surql",
            sql: include_str!("../../../migrations/037_triple_legacy_namespace_optional.surql"),
        },
        MigrationScript {
            file_name: "038_claim_source_span.surql",
            sql: include_str!("../../../migrations/038_claim_source_span.surql"),
        },
        MigrationScript {
            file_name: "039_filesystem_ingestion.surql",
            sql: include_str!("../../../migrations/039_filesystem_ingestion.surql"),
        },
        // Numbered 053 to sit after the SaaS-only scripts in filename order,
        // but it belongs to the base profile: both the stdio server and every
        // HTTP tenant replay this catalog, so a lookup index the context read
        // path needs must be registered here rather than in the SaaS list.
        MigrationScript {
            file_name: "053_context_lookup_indexes.surql",
            sql: include_str!("../../../migrations/053_context_lookup_indexes.surql"),
        },
        MigrationScript {
            file_name: "054_query_index_coverage.surql",
            sql: include_str!("../../../migrations/054_query_index_coverage.surql"),
        },
        MigrationScript {
            file_name: "055_episode_source_context.surql",
            sql: include_str!("../../../migrations/055_episode_source_context.surql"),
        },
        MigrationScript {
            file_name: "056_knowledge_revisions.surql",
            sql: include_str!("../../../migrations/056_knowledge_revisions.surql"),
        },
        MigrationScript {
            file_name: "057_fact_access_isolation.surql",
            sql: include_str!("../../../migrations/057_fact_access_isolation.surql"),
        },
        MigrationScript {
            file_name: "058_agent_source_identity.surql",
            sql: include_str!("../../../migrations/058_agent_source_identity.surql"),
        },
        MigrationScript {
            file_name: "059_optional_observation_time.surql",
            sql: include_str!("../../../migrations/059_optional_observation_time.surql"),
        },
        MigrationScript {
            file_name: "060_agent_observation_search.surql",
            sql: include_str!("../../../migrations/060_agent_observation_search.surql"),
        },
        MigrationScript {
            file_name: "061_agent_request_reservation.surql",
            sql: include_str!("../../../migrations/061_agent_request_reservation.surql"),
        },
        MigrationScript {
            file_name: "062_agent_request_item.surql",
            sql: include_str!("../../../migrations/062_agent_request_item.surql"),
        },
        MigrationScript {
            file_name: "063_agent_request_outcomes.surql",
            sql: include_str!("../../../migrations/063_agent_request_outcomes.surql"),
        },
        MigrationScript {
            file_name: "064_agent_projection_lease.surql",
            sql: include_str!("../../../migrations/064_agent_projection_lease.surql"),
        },
        MigrationScript {
            file_name: "065_agent_enrichment_job.surql",
            sql: include_str!("../../../migrations/065_agent_enrichment_job.surql"),
        },
        MigrationScript {
            file_name: "066_agent_source_dependency.surql",
            sql: include_str!("../../../migrations/066_agent_source_dependency.surql"),
        },
        MigrationScript {
            file_name: "067_agent_assertion_identity.surql",
            sql: include_str!("../../../migrations/067_agent_assertion_identity.surql"),
        },
        MigrationScript {
            file_name: "068_agent_observation_annotations.surql",
            sql: include_str!("../../../migrations/068_agent_observation_annotations.surql"),
        },
        MigrationScript {
            file_name: "069_agent_identity_bindings.surql",
            sql: include_str!("../../../migrations/069_agent_identity_bindings.surql"),
        },
        MigrationScript {
            file_name: "070_observation_name_origin.surql",
            sql: include_str!("../../../migrations/070_observation_name_origin.surql"),
        },
        MigrationScript {
            file_name: "071_source_withdrawal.surql",
            sql: include_str!("../../../migrations/071_source_withdrawal.surql"),
        },
        MigrationScript {
            file_name: "072_claim_correction.surql",
            sql: include_str!("../../../migrations/072_claim_correction.surql"),
        },
        MigrationScript {
            file_name: "073_claim_withdrawal.surql",
            sql: include_str!("../../../migrations/073_claim_withdrawal.surql"),
        },
        // CLI processes and HTTP replicas both persist sealed continuation state.
        // Keep 074 byte-identical to the original HTTP expansion.
        MigrationScript {
            file_name: "074_recall_handles.surql",
            sql: include_str!("../../../migrations/074_recall_handles.surql"),
        },
        MigrationScript {
            file_name: "075_cyrillic_stemming.surql",
            sql: include_str!("../../../migrations/075_cyrillic_stemming.surql"),
        },
        MigrationScript {
            file_name: "076_episode_fts_length.surql",
            sql: include_str!("../../../migrations/076_episode_fts_length.surql"),
        },
        MigrationScript {
            file_name: "077_agent_lookup_indexes.surql",
            sql: include_str!("../../../migrations/077_agent_lookup_indexes.surql"),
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
    include_str!("../../../migrations/045_tenant_task_kind.surql"),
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
        include_str!("../../../migrations/__Initial.surql"),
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
                | "075_cyrillic_stemming.surql"
                | "076_episode_fts_length.surql"
                | "077_agent_lookup_indexes.surql"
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

pub(super) fn is_dynamic_embedding_migration(file_name: &str) -> bool {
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
