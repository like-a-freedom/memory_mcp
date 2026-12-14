use super::{SurrealRegistryStore, map_storage_error};
use crate::error::MemoryError;
use crate::storage::v4_maintenance::{
    DatabaseIdentity, DatabaseProvenance, DatabaseRole, IndexBuildState, IndexInspection,
    MaintenanceKey, MaintenanceKeyRecord, MaintenanceRecord, ManagedIndex, ServerVersion,
    V4MaintenancePort, managed_indexes_for_role, parse_server_version,
};
use async_trait::async_trait;
use serde_json::{Value, json};

impl SurrealRegistryStore {
    fn ensure_registry_maintenance_key(&self, key: &MaintenanceKey) -> Result<(), MemoryError> {
        if key.namespace != self.namespace
            || key.database != self.database
            || key.revision != crate::storage::v4_maintenance::MAINTENANCE_REVISION
        {
            return Err(MemoryError::ConfigInvalid(
                "SurrealDB maintenance key does not match the active registry database".into(),
            ));
        }
        Ok(())
    }

    fn ensure_registry_maintenance_record_key(
        &self,
        key: &MaintenanceKeyRecord,
    ) -> Result<(), MemoryError> {
        if key.namespace != self.namespace
            || key.database != self.database
            || key.revision != crate::storage::v4_maintenance::MAINTENANCE_REVISION
        {
            return Err(MemoryError::ConfigInvalid(
                "SurrealDB maintenance record does not match the active registry database".into(),
            ));
        }
        Ok(())
    }

    async fn update_registry_maintenance_claim(
        &self,
        expected_attempt_id: &str,
        record: &MaintenanceRecord,
    ) -> Result<bool, MemoryError> {
        self.ensure_registry_maintenance_record_key(&record.key)?;
        let content = serde_json::to_value(record).map_err(|error| {
            MemoryError::Storage(format!(
                "could not serialize SurrealDB maintenance claim: {error}"
            ))
        })?;
        let query = format!(
            "UPDATE memory_v4_maintenance_claim:{} CONTENT $record WHERE attempt_id = $expected_attempt_id RETURN AFTER;",
            record.key.revision
        );
        let rows = self
            .handle()
            .query_json(
                &query,
                Some(json!({
                    "record": content,
                    "expected_attempt_id": expected_attempt_id,
                })),
            )
            .await
            .map_err(|error| map_storage_error("update registry v4 maintenance claim", error))?;
        Ok(!rows.is_empty())
    }
}
#[async_trait]
impl V4MaintenancePort for SurrealRegistryStore {
    async fn server_version(&self) -> Result<ServerVersion, MemoryError> {
        let display = self.handle().server_version().await?;
        let raw = display.trim_prefix("SurrealDB ");
        parse_server_version(raw)
    }

    async fn database_identity(&self) -> Result<DatabaseIdentity, MemoryError> {
        Ok(DatabaseIdentity {
            namespace: self.namespace.clone(),
            database: self.database.clone(),
        })
    }

    async fn database_is_empty(&self) -> Result<bool, MemoryError> {
        Ok(self.registry_tables().await?.is_empty())
    }

    async fn read_provenance(&self) -> Result<Option<DatabaseProvenance>, MemoryError> {
        let rows = match self
            .handle()
            .query_json(
                "SELECT * FROM memory_v4_maintenance_provenance:current;",
                None,
            )
            .await
        {
            Ok(rows) => rows,
            Err(MemoryError::Storage(message))
                if crate::storage::helpers::is_missing_table_error(&message) =>
            {
                return Ok(None);
            }
            Err(error) => return Err(map_storage_error("read registry v4 provenance", error)),
        };
        let Some(row) = rows.into_iter().next() else {
            return Ok(None);
        };
        let provenance = row.get("provenance").cloned().ok_or_else(|| {
            MemoryError::Storage("SurrealDB maintenance provenance record is malformed".into())
        })?;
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
            .handle()
            .query_json(
                "CREATE ONLY memory_v4_maintenance_provenance:current CONTENT $record;",
                Some(json!({"record": record})),
            )
            .await
        {
            Ok(_) => Ok(true),
            Err(error) if crate::storage::is_record_already_exists_error(&error.to_string()) => {
                Ok(false)
            }
            Err(error) => Err(map_storage_error("record registry v4 provenance", error)),
        }
    }

    async fn read_claim(
        &self,
        key: &MaintenanceKey,
    ) -> Result<Option<MaintenanceRecord>, MemoryError> {
        self.ensure_registry_maintenance_key(key)?;
        let query = format!(
            "SELECT * FROM memory_v4_maintenance_claim:{};",
            key.revision
        );
        let rows = match self.handle().query_json(&query, None).await {
            Ok(rows) => rows,
            Err(MemoryError::Storage(message))
                if crate::storage::helpers::is_missing_table_error(&message) =>
            {
                return Ok(None);
            }
            Err(error) => {
                return Err(map_storage_error(
                    "read registry v4 maintenance claim",
                    error,
                ));
            }
        };
        let Some(row) = rows.into_iter().next() else {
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
                "SurrealDB maintenance claim key does not match the active registry database"
                    .into(),
            ));
        }
        Ok(Some(claim))
    }

    async fn create_claim(&self, record: &MaintenanceRecord) -> Result<bool, MemoryError> {
        self.ensure_registry_maintenance_record_key(&record.key)?;
        let content = serde_json::to_value(record).map_err(|error| {
            MemoryError::Storage(format!(
                "could not serialize SurrealDB maintenance claim: {error}"
            ))
        })?;
        let query = format!(
            "CREATE ONLY memory_v4_maintenance_claim:{} CONTENT $record;",
            record.key.revision
        );
        match self
            .handle()
            .query_json(&query, Some(json!({"record": content})))
            .await
        {
            Ok(_) => Ok(true),
            Err(error) if crate::storage::is_record_already_exists_error(&error.to_string()) => {
                Ok(false)
            }
            Err(error) => Err(map_storage_error(
                "create registry v4 maintenance claim",
                error,
            )),
        }
    }

    async fn replace_claim(
        &self,
        expected_attempt_id: &str,
        record: &MaintenanceRecord,
    ) -> Result<bool, MemoryError> {
        self.update_registry_maintenance_claim(expected_attempt_id, record)
            .await
    }

    async fn save_claim(
        &self,
        expected_attempt_id: &str,
        record: &MaintenanceRecord,
    ) -> Result<bool, MemoryError> {
        self.update_registry_maintenance_claim(expected_attempt_id, record)
            .await
    }

    async fn inspect_index(&self, index: ManagedIndex) -> Result<IndexInspection, MemoryError> {
        if !managed_indexes_for_role(DatabaseRole::Registry).contains(&index) {
            return Err(MemoryError::ConfigInvalid(format!(
                "index `{}` is not managed for the registry database role",
                index.name
            )));
        }
        let table_rows = self
            .handle()
            .query_json(&format!("INFO FOR TABLE {};", index.table), None)
            .await
            .map_err(|error| map_storage_error("inspect registry index table", error))?;
        let definition = table_rows
            .first()
            .and_then(|info| info.get("indexes"))
            .and_then(Value::as_object)
            .and_then(|indexes| indexes.get(index.name))
            .and_then(Value::as_str);
        let definition_matches = definition.is_some_and(|actual| {
            normalize_index_definition(actual) == normalize_index_definition(index.definition)
        });
        if !definition_matches {
            return Ok(IndexInspection {
                definition_matches: false,
                state: IndexBuildState::Missing,
            });
        }
        let rows = self
            .handle()
            .query_json(
                &format!("INFO FOR INDEX {} ON TABLE {};", index.name, index.table),
                None,
            )
            .await
            .map_err(|error| map_storage_error("inspect registry index build", error))?;
        Ok(IndexInspection {
            definition_matches,
            state: registry_index_build_state(rows.first()),
        })
    }

    async fn rebuild_index(&self, index: ManagedIndex) -> Result<(), MemoryError> {
        if !managed_indexes_for_role(DatabaseRole::Registry).contains(&index) {
            return Err(MemoryError::ConfigInvalid(format!(
                "index `{}` is not managed for the registry database role",
                index.name
            )));
        }
        self.handle()
            .query_json(
                &format!("REBUILD INDEX {} ON TABLE {};", index.name, index.table),
                None,
            )
            .await
            .map_err(|error| map_storage_error("rebuild registry index", error))?;
        Ok(())
    }
}

fn normalize_index_definition(definition: &str) -> String {
    definition
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_end_matches(';')
        .to_ascii_lowercase()
}

fn registry_index_build_state(info: Option<&Value>) -> IndexBuildState {
    crate::storage::v4_maintenance::index_build_state_from_info(info.and_then(Value::as_object))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn registry_index_build_state_matches_the_surrealdb_4_report() {
        // The registry reads the same `INFO FOR INDEX` shape as the primary
        // store: `aborted`/`error` are failures, in-progress phases are
        // builds, and `active` is only the caller's compaction state.
        let aborted = serde_json::json!({"building": {"status": "aborted"}});
        assert_eq!(
            registry_index_build_state(Some(&aborted)),
            IndexBuildState::Failed
        );

        let indexing = serde_json::json!({"building": {"status": "indexing"}});
        assert_eq!(
            registry_index_build_state(Some(&indexing)),
            IndexBuildState::Building
        );

        let compacting = serde_json::json!({"building": {"status": "ready", "active": true}});
        assert_eq!(
            registry_index_build_state(Some(&compacting)),
            IndexBuildState::Ready
        );
    }
}
