//! Readiness and recovery checks against native schema metadata.
use super::requirements::*;
use super::{
    DbClient, MemoryError, SurrealDbClient, Value, migration_checksum, migration_record_id,
    migration_status, render_sql_template, validate_applied_migration_compatibility,
    versioned_migrations,
};

pub(crate) async fn verify_schema_postconditions(
    client: &SurrealDbClient,
    namespace: &str,
) -> Result<(), MemoryError> {
    verify_schema_postconditions_inner(client, namespace, Check::Ready).await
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
    verify_schema_postconditions_inner(client, namespace, Check::Reembed).await?;
    Ok(true)
}

enum Check {
    Ready,
    Reembed,
    Replay055,
}

/// A replay of 055 can precede both the analyzer upgrade (075) and the
/// scalar lookups (077). Check those once the migration loop finishes.
pub(super) async fn verify_replayed_ddl(
    client: &SurrealDbClient,
    namespace: &str,
) -> Result<(), MemoryError> {
    verify_schema_postconditions_inner(client, namespace, Check::Replay055).await
}

async fn verify_schema_postconditions_inner(
    client: &SurrealDbClient,
    namespace: &str,
    check: Check,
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

    let final_catalog = !matches!(check, Check::Replay055);
    if final_catalog
        && db_info["analyzers"]["memory_fts"].as_str() != Some(super::MEMORY_FTS_ANALYZER)
    {
        return Err(MemoryError::Storage(format!(
            "schema readiness failed in namespace `{namespace}`: incompatible memory_fts analyzer"
        )));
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
            if matches!(check, Check::Reembed)
                && *table == "fact"
                && *index == "fact_embedding_hnsw"
            {
                continue;
            }
            if !indexes.contains(*index) {
                return Err(MemoryError::Storage(format!(
                    "schema readiness failed in namespace `{namespace}`: missing index `{index}` on table `{table}`"
                )));
            }
        }
        let lookup = if final_catalog {
            agent_lookup_index(table)
        } else {
            None
        };
        for (index, expected) in required_context_index_definitions(table)
            .iter()
            .copied()
            .chain(lookup)
        {
            let actual = table_info
                .get("indexes")
                .and_then(Value::as_object)
                .and_then(|definitions| definitions.get(index))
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
            (
                "fact_content_search",
                "fields content fulltext analyzer memory_fts",
            ),
            (
                "fact_index_keys_search",
                "fields index_keys fulltext analyzer memory_fts",
            ),
            ("fact_source_episode", "fields source_episode"),
            ("fact_t_valid", "fields t_valid"),
        ],
        "edge" => &[("edge_t_valid", "fields t_valid")],
        "entity" => &[("entity_aliases", "fields aliases.*")],
        "community" => &[
            ("community_members", "fields member_entities.*"),
            (
                "community_summary_search",
                "fields summary fulltext analyzer memory_fts",
            ),
        ],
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
    if expected_selector.contains(" fulltext analyzer ") {
        // Match whole tokens. Another analyzer can share the memory_fts prefix.
        let expected = format!("define index {index} on {table} {expected_selector}");
        let actual = schema_text(definition);
        return actual
            .strip_prefix(&expected)
            .is_some_and(|tail| tail.is_empty() || tail.starts_with(' '));
    }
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

pub(super) fn first_info_object<'a>(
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

pub(super) fn info_names(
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
