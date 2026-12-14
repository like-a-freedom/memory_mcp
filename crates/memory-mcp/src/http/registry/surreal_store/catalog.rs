use super::{SurrealRegistryStore, decode_tenant, is_conflict_error, map_storage_error};
use crate::error::MemoryError;
use crate::http::registry::models::Tenant;
use crate::http::registry::models::{MEMORY_READ_SCOPE, MEMORY_WRITE_SCOPE};
use crate::storage::migrations::migration_checksum;
use crate::storage::v4_maintenance::{
    DatabaseRole, RecoveryAuthorization, ServerCompatibility, V4CatalogIntent,
    preflight_v4_catalog_with_recovery, run_v4_catalog_maintenance_with_intent,
};
use chrono::{DateTime, Utc};
use serde_json::{Value, json};

fn migration_ledger_id(file_name: &str) -> String {
    let safe = file_name
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character
            } else {
                '_'
            }
        })
        .collect::<String>();
    format!("migration_{safe}")
}

fn migration_lease_active(row: &Value) -> Result<bool, MemoryError> {
    let Some(value) = row.get("lease_expires_at") else {
        return Ok(false);
    };
    if value.is_null() {
        return Ok(false);
    }
    let raw = value
        .as_str()
        .or_else(|| value.get("Datetime").and_then(Value::as_str))
        .ok_or_else(|| {
            MemoryError::Storage("migration ledger has an invalid lease expiry".into())
        })?;
    let expiry = DateTime::parse_from_rfc3339(raw).map_err(|error| {
        MemoryError::Storage(format!(
            "migration ledger has an invalid lease expiry: {error}"
        ))
    })?;
    Ok(expiry > chrono::Utc::now())
}

impl SurrealRegistryStore {
    pub(crate) async fn preflight_v4_catalog(
        &self,
        allow_remote_v4_index_rebuild: bool,
    ) -> Result<ServerCompatibility, MemoryError> {
        self.preflight_v4_catalog_with_intent(
            allow_remote_v4_index_rebuild,
            V4CatalogIntent::Startup,
            RecoveryAuthorization::None,
        )
        .await
    }

    pub(crate) async fn preflight_v4_catalog_for_maintenance(
        &self,
        allow_remote_v4_index_rebuild: bool,
        recovery: RecoveryAuthorization,
    ) -> Result<ServerCompatibility, MemoryError> {
        self.preflight_v4_catalog_with_intent(
            allow_remote_v4_index_rebuild,
            V4CatalogIntent::PreStartMaintenance,
            recovery,
        )
        .await
    }

    pub(super) async fn registry_tables(
        &self,
    ) -> Result<serde_json::Map<String, Value>, MemoryError> {
        let rows = self
            .handle()
            .query_json("INFO FOR DB;", None)
            .await
            .map_err(|error| map_storage_error("inspect registry database", error))?;
        let mut info = rows.into_iter().next().ok_or_else(|| {
            MemoryError::Storage("SurrealDB database information returned no result".into())
        })?;
        let tables = info
            .get_mut("tables")
            .and_then(Value::as_object_mut)
            .ok_or_else(|| {
                MemoryError::Storage(
                    "SurrealDB database information did not include a table catalog".into(),
                )
            })?;
        Ok(std::mem::take(tables))
    }

    pub(crate) async fn offline_tenant_page(
        &self,
        cursor: Option<&str>,
    ) -> Result<Vec<Tenant>, MemoryError> {
        let rows=self.handle().query_json(
            "SELECT * FROM tenant WHERE $cursor IS NONE OR id > type::record('tenant',$cursor) ORDER BY id LIMIT 128",
            Some(json!({"cursor":cursor})),
        ).await.map_err(|e|map_storage_error("inspect tenant bindings",e))?;
        rows.iter().map(decode_tenant).collect()
    }

    async fn inspect_registry_catalog(&self, resuming: bool) -> Result<Vec<Value>, MemoryError> {
        let tables = self.registry_tables().await?;
        if tables.contains_key("script_migration") {
            return Err(MemoryError::Unavailable(
                "wrong database role for registry migrations".into(),
            ));
        }
        if tables.contains_key("agent_upgrade_journal") != resuming {
            return Err(MemoryError::Unavailable(
                "unfinished offline conversion of HTTP storage".into(),
            ));
        }
        if !tables.contains_key("migration_ledger") {
            return Ok(Vec::new());
        }
        let scripts = crate::http::registry::migrations::REGISTRY_MIGRATIONS;
        let rows = self.handle().query_json(
            "SELECT record::id(id) AS slug, file_name, status, checksum FROM migration_ledger LIMIT $cap",
            Some(json!({"cap":scripts.len()+1})),
        ).await.map_err(|error| map_storage_error("inspect registry migration ledger",error))?;
        let unsupported = || {
            MemoryError::Unavailable(
                "unsupported registry migration ledger; inspect the registry offline".into(),
            )
        };
        if rows.len() > scripts.len() {
            return Err(unsupported());
        }
        for row in &rows {
            let script = scripts
                .iter()
                .find(|script| row["file_name"] == script.file_name)
                .ok_or_else(unsupported)?;
            if row["slug"] != migration_ledger_id(script.file_name)
                || !matches!(
                    row["status"].as_str(),
                    Some("completed" | "applying" | "failed")
                )
            {
                return Err(unsupported());
            }
            if row["checksum"] != migration_checksum(script.sql) {
                return Err(MemoryError::ConfigInvalid(format!(
                    "registry migration {} checksum differs from its durable ledger",
                    script.file_name
                )));
            }
        }
        Ok(rows)
    }

    async fn preflight_v4_catalog_with_intent(
        &self,
        allow_remote_v4_index_rebuild: bool,
        intent: V4CatalogIntent,
        recovery: RecoveryAuthorization,
    ) -> Result<ServerCompatibility, MemoryError> {
        self.inspect_registry_catalog(false).await?;
        preflight_v4_catalog_with_recovery(
            self,
            DatabaseRole::Registry,
            self.db.is_remote(),
            allow_remote_v4_index_rebuild,
            intent,
            recovery,
        )
        .await
    }

    /// Apply the registry catalog only after the v4 version, provenance and
    /// remote-authorization checks have admitted the complete catalog.
    pub async fn apply_migrations(&self) -> Result<Vec<String>, MemoryError> {
        self.apply_migrations_with_v4_maintenance(false, RecoveryAuthorization::None)
            .await
    }

    pub(crate) async fn apply_migrations_with_v4_maintenance(
        &self,
        allow_remote_v4_index_rebuild: bool,
        recovery: RecoveryAuthorization,
    ) -> Result<Vec<String>, MemoryError> {
        self.apply_migrations_with_intent(
            allow_remote_v4_index_rebuild,
            recovery,
            V4CatalogIntent::Startup,
        )
        .await
    }

    pub(crate) async fn apply_migrations_for_v4_maintenance(
        &self,
        allow_remote_v4_index_rebuild: bool,
        recovery: RecoveryAuthorization,
    ) -> Result<Vec<String>, MemoryError> {
        self.apply_migrations_with_intent(
            allow_remote_v4_index_rebuild,
            recovery,
            V4CatalogIntent::PreStartMaintenance,
        )
        .await
    }

    async fn apply_migrations_with_intent(
        &self,
        allow_remote_v4_index_rebuild: bool,
        recovery: RecoveryAuthorization,
        intent: V4CatalogIntent,
    ) -> Result<Vec<String>, MemoryError> {
        self.inspect_registry_catalog(false).await?;
        let mut verified = Vec::new();
        run_v4_catalog_maintenance_with_intent(
            self,
            DatabaseRole::Registry,
            self.db.is_remote(),
            allow_remote_v4_index_rebuild,
            recovery,
            intent,
            || async {
                verified = self.apply_migrations_catalog().await?;
                Ok(())
            },
        )
        .await?;
        Ok(verified)
    }

    /// Apply the control-plane migration catalog with a durable ledger.
    ///
    /// The ledger is bootstrapped with idempotent DDL, then each migration is
    /// claimed by a short datastore-time lease. An expired `applying` claim is
    /// recoverable; a completed row is never silently re-executed with a
    /// different checksum. Every statement error is surfaced by `query_json`,
    /// and the final table postconditions fail startup if the control schema is
    /// incomplete.
    async fn apply_migrations_catalog(&self) -> Result<Vec<String>, MemoryError> {
        self.handle()
            .query_json(
                "DEFINE TABLE IF NOT EXISTS migration_ledger SCHEMAFULL; \
                 DEFINE FIELD IF NOT EXISTS file_name ON migration_ledger TYPE string; \
                 DEFINE FIELD IF NOT EXISTS checksum ON migration_ledger TYPE string; \
                 DEFINE FIELD IF NOT EXISTS status ON migration_ledger TYPE string; \
                 DEFINE FIELD IF NOT EXISTS started_at ON migration_ledger TYPE datetime; \
                 DEFINE FIELD IF NOT EXISTS completed_at ON migration_ledger TYPE option<datetime>; \
                 DEFINE FIELD IF NOT EXISTS error ON migration_ledger TYPE option<string>; \
                 DEFINE FIELD IF NOT EXISTS owner ON migration_ledger TYPE option<string>; \
                 DEFINE FIELD IF NOT EXISTS lease_expires_at ON migration_ledger TYPE option<datetime>; \
                 DEFINE INDEX IF NOT EXISTS idx_migration_ledger_file ON migration_ledger FIELDS file_name UNIQUE;",
                None,
            )
            .await
            .map_err(|err| map_storage_error("bootstrap registry migration ledger", err))?;

        let mut verified = Vec::new();
        'catalog: for script in crate::http::registry::migrations::REGISTRY_MIGRATIONS {
            let file_name = script.file_name;
            let checksum = migration_checksum(script.sql);
            let record_id = migration_ledger_id(file_name);
            let owner = format!("pid:{}:{}", std::process::id(), uuid::Uuid::new_v4());
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);

            loop {
                let rows = self
                    .handle()
                    .query_json(
                        "SELECT * FROM type::table($table) WHERE file_name = $file LIMIT 1",
                        Some(json!({"table": "migration_ledger", "file": file_name})),
                    )
                    .await
                    .map_err(|err| map_storage_error("read registry migration ledger", err))?;

                if let Some(row) = rows.into_iter().next() {
                    let stored_checksum = row.get("checksum").and_then(Value::as_str);
                    if stored_checksum != Some(checksum.as_str()) {
                        return Err(MemoryError::ConfigInvalid(format!(
                            "registry migration {file_name} checksum differs from its durable ledger"
                        )));
                    }
                    match row.get("status").and_then(Value::as_str) {
                        Some("completed") => {
                            verified.push(file_name.to_owned());
                            // Already applied by an earlier connect: skip both the
                            // DDL and the fenced completion update. This replica
                            // does not own the row, so re-running the completion
                            // would always fail its owner fence.
                            continue 'catalog;
                        }
                        Some("failed") | Some("applying") => {
                            if migration_lease_active(&row)? {
                                if std::time::Instant::now() >= deadline {
                                    return Err(MemoryError::Unavailable(format!(
                                        "registry migration {file_name} is being applied by another replica"
                                    )));
                                }
                                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                                continue;
                            }
                            let claimed = self
                                .handle()
                                .query_json(
                                    "UPDATE type::record($table, $id) SET status = 'applying', owner = $owner, lease_expires_at = type::datetime($expiry), started_at = time::now(), completed_at = NONE, error = NONE WHERE (status = 'failed' OR status = 'applying') AND (lease_expires_at IS NONE OR lease_expires_at <= time::now()) RETURN AFTER",
                                    Some(json!({
                                        "table": "migration_ledger",
                                        "id": record_id,
                                        "owner": owner,
                                        "expiry": (Utc::now() + chrono::Duration::seconds(30)).to_rfc3339(),
                                    })),
                                )
                                .await
                                .map_err(|err| map_storage_error("claim registry migration", err))?;
                            if claimed.is_empty() {
                                continue;
                            }
                            break;
                        }
                        Some(status) => {
                            return Err(MemoryError::Storage(format!(
                                "registry migration {file_name} has unsupported status {status}"
                            )));
                        }
                        None => {
                            return Err(MemoryError::Storage(format!(
                                "registry migration {file_name} ledger row has no status"
                            )));
                        }
                    }
                } else {
                    let created = self
                        .handle()
                        .query_json(
                            "CREATE type::record($table, $id) SET file_name = $file, checksum = $checksum, status = 'applying', owner = $owner, lease_expires_at = type::datetime($expiry), started_at = time::now() RETURN AFTER",
                            Some(json!({
                                "table": "migration_ledger",
                                "id": record_id,
                                "file": file_name,
                                "checksum": checksum,
                                "owner": owner,
                                "expiry": (Utc::now() + chrono::Duration::seconds(30)).to_rfc3339(),
                            })),
                        )
                        .await;
                    match created {
                        Ok(_) => break,
                        Err(error) if is_conflict_error(&error) => continue,
                        Err(error) => {
                            return Err(map_storage_error("reserve registry migration", error));
                        }
                    }
                }
            }

            crate::logging::upgrade::phase(file_name);
            let execution = async {
                if file_name == "060_api_key_grants.surql" {
                    self.verify_grant_backfill_basis().await?;
                }
                self.handle()
                    .query_json(script.sql, None)
                    .await
                    .map_err(|error| map_storage_error("apply registry migration", error))
            }
            .await;
            if let Err(error) = execution {
                if let Err(marker_error) = self
                    .handle()
                    .query_json(
                        "UPDATE type::record($table, $id) SET status = 'failed', error = $error, owner = NONE, lease_expires_at = NONE WHERE owner = $owner RETURN AFTER",
                        Some(json!({
                            "table": "migration_ledger",
                            "id": record_id,
                            "owner": owner,
                            "error": error.to_string(),
                        })),
                    )
                    .await
                {
                    crate::logging::emit_best_effort_failure(
                        "db.migration_mark_failed",
                        &marker_error,
                    );
                }
                return Err(error);
            }
            let completed = self
                .handle()
                .query_json(
                    "UPDATE type::record($table, $id) SET status = 'completed', completed_at = time::now(), owner = NONE, lease_expires_at = NONE, error = NONE WHERE status = 'applying' AND owner = $owner RETURN AFTER",
                    Some(json!({"table": "migration_ledger", "id": record_id, "owner": owner})),
                )
                .await
                .map_err(|err| map_storage_error("complete registry migration", err))?;
            if completed.is_empty() {
                return Err(MemoryError::Conflict(format!(
                    "registry migration {file_name} lease was lost before completion"
                )));
            }
            verified.push(file_name.to_owned());
        }
        crate::logging::upgrade::phase("registry_postconditions");
        self.verify_registry_schema().await?;
        Ok(verified)
    }

    // A missing grant is evidence of an old key only before the grants field exists.
    // After DDL, a missing marker could also mean a damaged post-upgrade registry.
    async fn verify_grant_backfill_basis(&self) -> Result<bool, MemoryError> {
        let info = self
            .handle()
            .query_json("INFO FOR TABLE api_key", None)
            .await
            .map_err(|error| map_storage_error("inspect api key schema", error))?;
        let fields = info
            .first()
            .and_then(|row| row.get("fields"))
            .and_then(Value::as_object)
            .ok_or_else(|| MemoryError::Storage("missing api key field metadata".into()))?;
        let legacy = !fields.contains_key("grants");
        if !legacy {
            self.require_grant_upgrade_marker().await?;
        }
        Ok(legacy)
    }

    pub(crate) async fn upgrade_offline_grants(&self) -> Result<(), MemoryError> {
        let ledger = self.inspect_registry_catalog(false).await?;
        for script in crate::http::registry::migrations::REGISTRY_MIGRATIONS {
            if !ledger
                .iter()
                .any(|row| row["file_name"] == script.file_name)
                && !matches!(
                    script.file_name,
                    "060_api_key_grants.surql"
                        | "061_oidc_auth_time_upgrade.surql"
                        | "062_api_key_authority.surql"
                        | "063_api_key_withdrawal_policy.surql"
                )
            {
                return Err(MemoryError::Unavailable(
                    "registry upgrade outside the credential policy".into(),
                ));
            }
        }
        self.apply_migrations().await?;
        self.verify_registry_schema().await
    }

    /// Compute the only permitted credential delta for 060. No raw key,
    /// verifier or account identifier is included in the exported manifest.
    pub(crate) async fn offline_grant_manifest(
        &self,
        resuming: bool,
    ) -> Result<Value, MemoryError> {
        use sha2::{Digest, Sha256};
        let ledger = self.inspect_registry_catalog(resuming).await?;
        if ledger.is_empty() || ledger.iter().any(|row| row["status"] != "completed") {
            return Err(MemoryError::Unavailable(
                "unfinished registry ledger".into(),
            ));
        }
        let applied = |name: &str| ledger.iter().any(|row| row["file_name"] == name);
        let current_catalog =
            ledger.len() == crate::http::registry::migrations::REGISTRY_MIGRATIONS.len();
        let legacy = self.verify_grant_backfill_basis().await?;
        if legacy == applied("060_api_key_grants.surql") {
            return Err(MemoryError::Unavailable(
                "inconsistent grant migration state".into(),
            ));
        }
        let reset_sessions = !applied("061_oidc_auth_time_upgrade.surql");
        let tables = self.registry_tables().await?;
        if tables.contains_key("api_key_authority") != applied("062_api_key_authority.surql") {
            return Err(MemoryError::Unavailable(
                "inconsistent authority migration state".into(),
            ));
        }
        if tables.contains_key("oidc_auth_time_upgrade") == reset_sessions {
            return Err(MemoryError::Unavailable(
                "inconsistent OIDC reset marker".into(),
            ));
        }
        if !reset_sessions {
            self.require_auth_reset_marker().await?;
        }
        let mut current = Sha256::new();
        let mut expected = Sha256::new();
        let mut reissue = Vec::new();
        let mut cursor = None::<String>;
        loop {
            let rows=self.handle().query_json(
                "SELECT *, record::id(id) AS __key, (status='active' AND (expires_at IS NONE OR expires_at > time::now())) AS __eligible
                    FROM api_key WHERE $cursor IS NONE OR id>type::record('api_key',$cursor) ORDER BY id LIMIT 128",
                Some(json!({"cursor":cursor}))
            ).await.map_err(|_|MemoryError::Storage("cannot inventory credential grants".into()))?;
            let done = rows.len() < 128;
            for mut row in rows {
                let invalid = || MemoryError::Unavailable("invalid grant inventory".into());
                let fields = row.as_object_mut().ok_or_else(invalid)?;
                let key = fields
                    .remove("__key")
                    .and_then(|v| v.as_str().map(str::to_owned))
                    .ok_or_else(invalid)?;
                let eligible = fields
                    .remove("__eligible")
                    .and_then(|v| v.as_bool())
                    .ok_or_else(invalid)?;
                current.update(Sha256::digest(row.to_string()));
                if legacy && eligible {
                    if row.get("grants").is_some() {
                        return Err(invalid());
                    }
                    row["grants"] = json!([MEMORY_READ_SCOPE, MEMORY_WRITE_SCOPE]);
                    reissue.push(hex::encode(Sha256::digest(key.as_bytes())));
                }
                expected.update(Sha256::digest(row.to_string()));
                cursor = Some(key);
            }
            if done {
                break;
            }
        }
        Ok(
            json!({"policy":"060-063-credentials-v2","current_catalog":current_catalog,"reset_sessions":reset_sessions,"legacy":legacy,"current_sha256":hex::encode(current.finalize()),
            "expected_sha256":hex::encode(expected.finalize()),"withdrawal_reissue":reissue}),
        )
    }

    async fn require_grant_upgrade_marker(&self) -> Result<(), MemoryError> {
        let marker = self
            .handle()
            .query_json(
                "SELECT id FROM api_key_grant_upgrade:legacy WHERE completed_at IS NOT NONE",
                None,
            )
            .await
            .map_err(|error| map_storage_error("verify api key grant upgrade", error))?;
        if marker.is_empty() {
            return Err(MemoryError::Storage(
                "api key grant upgrade marker is missing".into(),
            ));
        }
        Ok(())
    }

    pub(crate) async fn verify_registry_schema(&self) -> Result<(), MemoryError> {
        const REQUIRED: &[(&str, &[&str], &[&str])] = &[
            (
                "account",
                &[
                    "id",
                    "status",
                    "tenant_id",
                    "created_at",
                    "deletion_challenge_id",
                    "deletion_started_at",
                    "deletion_completed_at",
                ],
                &["idx_account_tenant"],
            ),
            (
                "tenant",
                &[
                    "id",
                    "status",
                    "plan_version",
                    "schema_version",
                    "retry_stage",
                    "provisioning_lease",
                    "provisioning_lease.owner_id",
                    "provisioning_lease.lease_id",
                    "provisioning_lease.expires_at",
                    "provisioning_lease.fencing_generation",
                    "provisioning_lease.heartbeat_at",
                    "version",
                    "created_at",
                    "namespace_binding",
                    "namespace_binding.namespace",
                    "namespace_binding.database",
                    "deletion_started_at",
                    "deletion_completed_at",
                ],
                &["idx_tenant_namespace_binding"],
            ),
            (
                "api_key",
                &[
                    "id",
                    "account_id",
                    "name",
                    "verifier",
                    "status",
                    "created_at",
                    "expires_at",
                    "last_used_at",
                    "version",
                    "grants",
                ],
                &[],
            ),
            ("api_key_grant_upgrade", &["completed_at"], &[]),
            ("api_key_authority", &["revision", "allow_retract"], &[]),
            ("oidc_auth_time_upgrade", &["completed_at"], &[]),
            (
                "external_identity",
                &[
                    "id",
                    "issuer",
                    "subject_verifier",
                    "account_id",
                    "created_at",
                ],
                &["idx_external_identity_issuer_subject"],
            ),
            (
                "provisioning_event",
                &["tenant_id", "stage", "created_at"],
                &[],
            ),
            (
                "plan",
                &[
                    "id",
                    "version",
                    "limits",
                    "limits.max_ingested_bytes",
                    "limits.max_episode_count",
                    "limits.ingest_per_minute",
                    "limits.max_open_app_sessions",
                    "limits.max_active_api_keys",
                    "limits.per_tenant_request_concurrency",
                    "limits.extraction_concurrency",
                ],
                &["idx_plan_version"],
            ),
            (
                "deletion_challenge",
                &[
                    "id",
                    "verifier",
                    "account_id",
                    "session_id",
                    "expires_at",
                    "consumed_at",
                    "created_at",
                ],
                &["idx_deletion_challenge_verifier"],
            ),
            (
                "usage",
                &[
                    "tenant_id",
                    "ingested_bytes",
                    "episode_count",
                    "open_app_sessions",
                    "active_api_keys",
                    "ingest_window_start",
                    "ingest_current_minute",
                    "updated_at",
                ],
                &["idx_usage_tenant"],
            ),
            (
                "control_plane_session",
                &[
                    "id",
                    "cookie_hash",
                    "account_id",
                    "auth_time",
                    "idle_expiry",
                    "absolute_expiry",
                ],
                &[
                    "idx_control_plane_session_cookie",
                    "idx_control_plane_session_account",
                ],
            ),
            (
                "oidc_request",
                &[
                    "state_hash",
                    "sealed_payload",
                    "aead_nonce",
                    "expires_at",
                    "created_at",
                ],
                &["idx_oidc_request_state"],
            ),
            (
                "audit_event",
                &[
                    "account_id",
                    "actor_kind",
                    "actor_principal",
                    "action",
                    "occurred_at",
                    "correlation_id",
                ],
                &[
                    "idx_audit_event_account",
                    "idx_audit_event_action_correlation",
                ],
            ),
            (
                "migration_ledger",
                &[
                    "file_name",
                    "checksum",
                    "status",
                    "started_at",
                    "completed_at",
                    "error",
                    "owner",
                    "lease_expires_at",
                ],
                &["idx_migration_ledger_file"],
            ),
        ];

        for (table, required_fields, required_indexes) in REQUIRED {
            let rows = self
                .handle()
                .query_json(&format!("INFO FOR TABLE {table}"), None)
                .await
                .map_err(|err| map_storage_error("verify registry schema", err))?;
            let info = rows.into_iter().next().ok_or_else(|| {
                MemoryError::Storage(format!("registry schema has no info for table {table}"))
            })?;
            if *table == "api_key_authority"
                && info.pointer("/events/revoke_withdrawal_keys").is_none()
            {
                return Err(MemoryError::Storage(
                    "registry schema is missing event revoke_withdrawal_keys on api_key_authority"
                        .into(),
                ));
            }
            let fields = info
                .get("fields")
                .and_then(Value::as_object)
                .ok_or_else(|| {
                    MemoryError::Storage(format!(
                        "registry schema has no field metadata for {table}"
                    ))
                })?;
            for field in *required_fields {
                if !fields.contains_key(*field) {
                    return Err(MemoryError::Storage(format!(
                        "registry schema is missing field {field} on table {table}"
                    )));
                }
            }
            let indexes = info
                .get("indexes")
                .and_then(Value::as_object)
                .ok_or_else(|| {
                    MemoryError::Storage(format!(
                        "registry schema has no index metadata for {table}"
                    ))
                })?;
            for index in *required_indexes {
                if !indexes.contains_key(*index) {
                    return Err(MemoryError::Storage(format!(
                        "registry schema is missing index {index} on table {table}"
                    )));
                }
            }
        }
        self.require_grant_upgrade_marker().await?;
        self.require_auth_reset_marker().await
    }

    async fn require_auth_reset_marker(&self) -> Result<(), MemoryError> {
        let marker = self
            .handle()
            .query_json(
                "SELECT id FROM oidc_auth_time_upgrade:legacy WHERE completed_at IS NOT NONE",
                None,
            )
            .await
            .map_err(|error| map_storage_error("verify OIDC auth time upgrade", error))?;
        if marker.is_empty() {
            return Err(MemoryError::Storage(
                "OIDC auth time upgrade marker is missing".into(),
            ));
        }
        Ok(())
    }
}
