//! SurrealDB version checks, maintenance claims and index inspection.
use super::{SurrealDbClient, is_missing_table_error, is_record_already_exists_error};
use crate::error::MemoryError;
use async_trait::async_trait;
use serde_json::{Value, json};

use super::super::v4_maintenance::{
    DatabaseIdentity, DatabaseProvenance, IndexBuildState, IndexInspection, MAINTENANCE_REVISION,
    MaintenanceKey, MaintenanceRecord, ManagedIndex, ServerVersion, V4MaintenancePort,
    parse_server_version,
};

#[async_trait]
impl V4MaintenancePort for SurrealDbClient {
    async fn acquire_embedding_catalog_lock(&self, wait: bool) -> Result<String, MemoryError> {
        if wait {
            super::super::coordination::acquire_catalog(self, &self.active_namespace).await
        } else {
            super::super::coordination::acquire(self, &self.active_namespace).await
        }
    }

    async fn release_embedding_catalog_lock(&self, owner: &str) -> Result<(), MemoryError> {
        super::super::coordination::release(self, &self.active_namespace, owner).await
    }

    async fn recover_embedding_catalog_lock(&self) -> Result<(), MemoryError> {
        super::super::coordination::recover(self, &self.active_namespace).await
    }
    async fn server_version(&self) -> Result<ServerVersion, MemoryError> {
        let display = self
            .server_version(&self.active_namespace)
            .await?
            .ok_or_else(|| {
                MemoryError::Storage("SurrealDB version operation returned no version".into())
            })?;
        let raw = display.trim_prefix("SurrealDB ");
        parse_server_version(raw)
    }

    async fn database_identity(&self) -> Result<DatabaseIdentity, MemoryError> {
        let database = self.active_database.clone().ok_or_else(|| {
            MemoryError::ConfigInvalid(
                "SurrealDB maintenance requires a client bound with its database identity".into(),
            )
        })?;
        Ok(DatabaseIdentity {
            namespace: self.active_namespace.clone(),
            database,
        })
    }

    async fn database_is_empty(&self) -> Result<bool, MemoryError> {
        let value = self.maintenance_query("INFO FOR DB;", None).await?;
        let info = first_json_row(value).ok_or_else(|| {
            MemoryError::Storage("SurrealDB database information returned no result".into())
        })?;
        let tables = info
            .get("tables")
            .and_then(Value::as_object)
            .ok_or_else(|| {
                MemoryError::Storage(
                    "SurrealDB database information did not include a table catalog".into(),
                )
            })?;
        Ok(tables
            .keys()
            .all(|name| name == super::super::coordination::LOCK_TABLE))
    }

    async fn read_provenance(&self) -> Result<Option<DatabaseProvenance>, MemoryError> {
        let value = match self
            .maintenance_query(
                "SELECT * FROM memory_v4_maintenance_provenance:current;",
                None,
            )
            .await
        {
            Ok(value) => value,
            Err(MemoryError::Storage(message)) if is_missing_table_error(&message) => {
                return Ok(None);
            }
            Err(error) => return Err(error),
        };
        let Some(row) = first_json_row(value) else {
            return Ok(None);
        };
        let Some(provenance) = row.get("provenance").cloned() else {
            return Err(MemoryError::Storage(
                "SurrealDB maintenance provenance record is malformed".into(),
            ));
        };
        serde_json::from_value(provenance)
            .map(Some)
            .map_err(|error| {
                MemoryError::Storage(format!(
                    "SurrealDB maintenance provenance is invalid: {error}"
                ))
            })
    }

    async fn create_provenance(&self, provenance: DatabaseProvenance) -> Result<bool, MemoryError> {
        let record = json!({"provenance": provenance});
        match self
            .maintenance_query(
                "CREATE ONLY memory_v4_maintenance_provenance:current CONTENT $record;",
                Some(json!({"record": record})),
            )
            .await
        {
            Ok(_) => Ok(true),
            Err(error) if is_record_already_exists_error(&error.to_string()) => Ok(false),
            Err(error) => Err(error),
        }
    }

    async fn read_claim(
        &self,
        key: &MaintenanceKey,
    ) -> Result<Option<MaintenanceRecord>, MemoryError> {
        self.ensure_maintenance_key(key)?;
        let query = format!(
            "SELECT * FROM memory_v4_maintenance_claim:{};",
            key.revision
        );
        let value = match self.maintenance_query(&query, None).await {
            Ok(value) => value,
            Err(MemoryError::Storage(message)) if is_missing_table_error(&message) => {
                return Ok(None);
            }
            Err(error) => return Err(error),
        };
        let Some(row) = first_json_row(value) else {
            return Ok(None);
        };
        let claim: MaintenanceRecord = serde_json::from_value(row).map_err(|error| {
            MemoryError::Storage(format!("SurrealDB maintenance claim is malformed: {error}"))
        })?;
        if claim.key.namespace != key.namespace
            || claim.key.database != key.database
            || claim.key.revision != key.revision
        {
            return Err(MemoryError::Storage(
                "SurrealDB maintenance claim key does not match the active database".into(),
            ));
        }
        Ok(Some(claim))
    }

    async fn create_claim(&self, record: &MaintenanceRecord) -> Result<bool, MemoryError> {
        let key = self.key_for_record(record).await?;
        if key.revision != record.key.revision {
            return Err(MemoryError::ConfigInvalid(
                "SurrealDB maintenance claim revision does not match the active database".into(),
            ));
        }
        let content = serde_json::to_value(record).map_err(|error| {
            MemoryError::Storage(format!(
                "could not serialize SurrealDB maintenance claim: {error}"
            ))
        })?;
        let query = format!(
            "CREATE ONLY memory_v4_maintenance_claim:{} CONTENT $record;",
            key.revision
        );
        match self
            .maintenance_query(&query, Some(json!({"record": content})))
            .await
        {
            Ok(_) => Ok(true),
            Err(error) if is_record_already_exists_error(&error.to_string()) => Ok(false),
            Err(error) => Err(error),
        }
    }

    async fn replace_claim(
        &self,
        expected_attempt_id: &str,
        record: &MaintenanceRecord,
    ) -> Result<bool, MemoryError> {
        self.update_claim(expected_attempt_id, record).await
    }

    async fn save_claim(
        &self,
        expected_attempt_id: &str,
        record: &MaintenanceRecord,
    ) -> Result<bool, MemoryError> {
        self.update_claim(expected_attempt_id, record).await
    }

    async fn inspect_index(&self, index: ManagedIndex) -> Result<IndexInspection, MemoryError> {
        let table_query = format!("INFO FOR TABLE {};", index.table);
        let table_info = self.maintenance_query(&table_query, None).await?;
        let table_info = first_json_row(table_info);
        let actual_definition = table_info
            .as_ref()
            .and_then(Value::as_object)
            .and_then(|info| info.get("indexes"))
            .and_then(Value::as_object)
            .and_then(|indexes| indexes.get(index.name))
            .and_then(Value::as_str);
        let definition_matches = index_info_matches(actual_definition, index);
        if !definition_matches {
            return Ok(IndexInspection {
                definition_matches: false,
                state: IndexBuildState::Missing,
            });
        }

        let index_query = format!("INFO FOR INDEX {} ON TABLE {};", index.name, index.table);
        let index_info = self.maintenance_query(&index_query, None).await?;
        let index_info = first_json_row(index_info);
        let state = index_build_state(index_info.as_ref().and_then(Value::as_object));
        Ok(IndexInspection {
            definition_matches,
            state,
        })
    }

    async fn rebuild_index(&self, index: ManagedIndex) -> Result<(), MemoryError> {
        let query = format!("REBUILD INDEX {} ON TABLE {};", index.name, index.table);
        self.maintenance_query(&query, None).await?;
        Ok(())
    }
}

impl SurrealDbClient {
    fn ensure_maintenance_key(&self, key: &MaintenanceKey) -> Result<(), MemoryError> {
        let identity = self.active_database.as_deref().ok_or_else(|| {
            MemoryError::ConfigInvalid(
                "SurrealDB maintenance requires a client bound with its database identity".into(),
            )
        })?;
        if key.namespace != self.active_namespace
            || key.database != identity
            || key.revision != MAINTENANCE_REVISION
        {
            return Err(MemoryError::ConfigInvalid(
                "SurrealDB maintenance key does not match the active database".into(),
            ));
        }
        Ok(())
    }

    async fn key_for_record(
        &self,
        record: &MaintenanceRecord,
    ) -> Result<MaintenanceKey, MemoryError> {
        let identity = self.database_identity().await?;
        let key = MaintenanceKey {
            namespace: identity.namespace,
            database: identity.database,
            revision: MAINTENANCE_REVISION,
        };
        self.ensure_maintenance_key(&key)?;
        if record.key.namespace != key.namespace || record.key.database != key.database {
            return Err(MemoryError::ConfigInvalid(
                "SurrealDB maintenance claim does not match the active database".into(),
            ));
        }
        Ok(key)
    }

    async fn update_claim(
        &self,
        expected_attempt_id: &str,
        record: &MaintenanceRecord,
    ) -> Result<bool, MemoryError> {
        let key = self.key_for_record(record).await?;
        let content = serde_json::to_value(record).map_err(|error| {
            MemoryError::Storage(format!(
                "could not serialize SurrealDB maintenance claim: {error}"
            ))
        })?;
        let query = format!(
            "UPDATE memory_v4_maintenance_claim:{} CONTENT $record WHERE attempt_id = $expected_attempt_id RETURN AFTER;",
            key.revision
        );
        let value = self
            .maintenance_query(
                &query,
                Some(json!({
                    "record": content,
                    "expected_attempt_id": expected_attempt_id,
                })),
            )
            .await?;
        Ok(match value {
            Value::Array(rows) => !rows.is_empty(),
            Value::Object(_) => true,
            _ => false,
        })
    }
}

fn first_json_row(value: Value) -> Option<Value> {
    match value {
        Value::Array(rows) => rows.into_iter().next(),
        Value::Object(_) => Some(value),
        _ => None,
    }
}

fn index_info_matches(actual_definition: Option<&str>, index: ManagedIndex) -> bool {
    let expected_definition = if index.definition.contains("__FACT_EMBEDDING_DIMENSION__") {
        let Some(definition) = actual_definition else {
            return false;
        };
        let tokens = tokenize_sql(definition);
        let Some(dimension) = tokens.array_windows::<2>().find_map(|pair| {
            (pair[0] == "dimension")
                .then(|| pair[1].parse::<usize>().ok())
                .flatten()
                .filter(|dimension| *dimension > 0)
        }) else {
            return false;
        };
        index
            .definition
            .replace("__FACT_EMBEDDING_DIMENSION__", &dimension.to_string())
    } else {
        index.definition.to_owned()
    };
    actual_definition
        .is_some_and(|definition| normalize_sql(definition) == normalize_sql(&expected_definition))
}

fn normalize_sql(sql: &str) -> String {
    let mut tokens = tokenize_sql(sql);
    if tokens.last().is_some_and(|token| token == ";") {
        tokens.pop();
    }

    if tokens.len() >= 5
        && tokens[0] == "define"
        && tokens[1] == "index"
        && tokens[2] == "if"
        && tokens[3] == "not"
        && tokens[4] == "exists"
    {
        tokens.drain(2..5);
    }

    let mut normalized = Vec::with_capacity(tokens.len());
    let mut position = 0;
    while position < tokens.len() {
        if tokens[position] == "on"
            && tokens
                .get(position + 1)
                .is_some_and(|token| token == "table")
            && tokens
                .get(position + 3)
                .is_some_and(|token| matches!(token.as_str(), "fields" | "columns"))
        {
            normalized.push("on".to_owned());
            position += 2;
            continue;
        }

        normalized.push(if tokens[position] == "columns" {
            "fields".to_owned()
        } else {
            tokens[position].clone()
        });
        position += 1;
    }

    normalized.join(" ")
}

fn tokenize_sql(sql: &str) -> Vec<String> {
    let characters = sql.chars().collect::<Vec<_>>();
    let mut tokens = Vec::new();
    let mut position = 0;

    while position < characters.len() {
        let character = characters[position];
        if character.is_whitespace() {
            position += 1;
            continue;
        }

        if matches!(character, '\'' | '"' | '`') {
            let quote = character;
            let start = position;
            position += 1;
            while position < characters.len() {
                if characters[position] == '\\' && position + 1 < characters.len() {
                    position += 2;
                    continue;
                }
                if characters[position] == quote {
                    if characters.get(position + 1) == Some(&quote) {
                        position += 2;
                        continue;
                    }
                    position += 1;
                    break;
                }
                position += 1;
            }
            let quoted = characters[start..position].iter().collect::<String>();
            if quote == '`' && quoted.ends_with('`') {
                let identifier = &quoted[1..quoted.len() - 1];
                if !identifier.is_empty()
                    && identifier.chars().all(|character| {
                        character.is_ascii_alphanumeric() || matches!(character, '_' | '$')
                    })
                {
                    tokens.push(identifier.to_ascii_lowercase());
                } else {
                    tokens.push(quoted);
                }
            } else {
                tokens.push(quoted);
            }
            continue;
        }

        if character.is_ascii_alphanumeric() || matches!(character, '_' | '$') {
            let start = position;
            position += 1;
            while position < characters.len()
                && (characters[position].is_ascii_alphanumeric()
                    || matches!(characters[position], '_' | '$'))
            {
                position += 1;
            }
            tokens.push(
                characters[start..position]
                    .iter()
                    .collect::<String>()
                    .to_ascii_lowercase(),
            );
            continue;
        }

        tokens.push(character.to_string());
        position += 1;
    }

    tokens
}

fn index_build_state(info: Option<&serde_json::Map<String, Value>>) -> IndexBuildState {
    crate::storage::v4_maintenance::index_build_state_from_info(info)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stored_embedding_index_dimension_can_differ_from_runtime_dimension() {
        let index = crate::storage::v4_maintenance::managed_indexes_for_role(
            crate::storage::v4_maintenance::DatabaseRole::HttpTenant,
        )
        .iter()
        .copied()
        .find(|index| index.name == "fact_embedding_hnsw")
        .expect("managed vector index");
        let stored_definition = "DEFINE INDEX fact_embedding_hnsw ON TABLE fact FIELDS embedding HNSW DIMENSION 17 DIST EUCLIDEAN TYPE F32 EFC 150 M 12 M0 24 LM 0.40242960438184466f";

        assert!(index_info_matches(Some(stored_definition), index));
        let wrong_metric = stored_definition.replace("EUCLIDEAN", "COSINE");
        assert!(!index_info_matches(Some(&wrong_metric), index));
    }

    #[test]
    fn index_definition_normalization_preserves_predicate_negation() {
        let with_negation =
            normalize_sql("DEFINE INDEX idx ON TABLE fact FIELDS state WHERE state IS NOT NONE;");
        let without_negation =
            normalize_sql("DEFINE INDEX idx ON TABLE fact FIELDS state WHERE state IS NONE;");

        assert_ne!(with_negation, without_negation);
    }

    #[test]
    fn index_definition_normalization_preserves_string_literal_case() {
        let uppercase =
            normalize_sql("DEFINE INDEX idx ON TABLE fact FIELDS label WHERE label = 'A';");
        let lowercase =
            normalize_sql("DEFINE INDEX idx ON TABLE fact FIELDS label WHERE label = 'a';");

        assert_ne!(uppercase, lowercase);
    }

    #[test]
    fn index_definition_normalization_accepts_only_known_catalog_syntax_variants() {
        let authored =
            normalize_sql("DEFINE INDEX IF NOT EXISTS idx ON TABLE fact COLUMNS `label`;");
        let canonical = normalize_sql("DEFINE INDEX idx ON fact FIELDS label;");

        assert_eq!(authored, canonical);
    }

    fn index_info(value: serde_json::Value) -> serde_json::Map<String, Value> {
        value.as_object().cloned().expect("index info object")
    }

    #[test]
    fn index_build_state_reports_aborted_as_failed() {
        // SurrealDB 4 spells an interrupted local builder `aborted`, and a
        // failed durable build `error`. Both must be actionable failures
        // rather than an unknown state that blocks recovery forever.
        for status in ["aborted", "error"] {
            let info = index_info(serde_json::json!({
                "building": {"status": status, "active": false, "compacting": false, "queued": false}
            }));
            assert_eq!(
                index_build_state(Some(&info)),
                IndexBuildState::Failed,
                "status `{status}` is a failed index build"
            );
        }
    }

    #[test]
    fn index_build_state_reports_in_progress_statuses_as_building() {
        for status in ["started", "cleaning", "indexing"] {
            let info = index_info(serde_json::json!({
                "building": {"status": status, "active": false}
            }));
            assert_eq!(
                index_build_state(Some(&info)),
                IndexBuildState::Building,
                "status `{status}` is a durable build in progress"
            );
        }
    }

    #[test]
    fn index_build_state_ignores_caller_local_compaction() {
        // SurrealDB 4 reports `active` for the caller's own compaction pass,
        // not for durable build state, so it must not be read as a build.
        let info = index_info(serde_json::json!({
            "building": {"status": "ready", "active": true}
        }));
        assert_eq!(index_build_state(Some(&info)), IndexBuildState::Ready);
    }
}
