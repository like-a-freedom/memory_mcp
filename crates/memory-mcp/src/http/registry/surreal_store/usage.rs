use super::{
    SurrealRegistryStore, is_write_conflict, map_storage_error, record_id_value, required_datetime,
    required_u32, required_u64,
};
use crate::error::MemoryError;
use crate::http::registry::models::Plan;
use crate::http::registry::storage::UsageStore;
use chrono::{DateTime, Utc};
use serde_json::json;

#[async_trait::async_trait]
impl UsageStore for SurrealRegistryStore {
    async fn load_plan(&self, version: u32) -> Result<Plan, MemoryError> {
        let rows = self
            .handle()
            .query_json(
                "SELECT * FROM plan WHERE version = $version LIMIT 1",
                Some(json!({"version": version})),
            )
            .await
            .map_err(|error| map_storage_error("load plan", error))?;
        let Some(row) = rows.into_iter().next() else {
            return Err(MemoryError::NotFound(format!(
                "registry plan version {version} is not provisioned"
            )));
        };
        let id = row
            .get("id")
            .and_then(record_id_value)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| MemoryError::Storage("plan row has no valid id".into()))?;
        let stored_version = required_u32(&row, "version")?;
        if stored_version != version {
            return Err(MemoryError::Storage(format!(
                "plan row version {stored_version} does not match requested version {version}"
            )));
        }
        let limits_value = row
            .get("limits")
            .cloned()
            .ok_or_else(|| MemoryError::Storage("plan row has no limits".into()))?;
        let limits = serde_json::from_value(limits_value)
            .map_err(|error| MemoryError::Storage(format!("decode plan limits: {error}")))?;
        Ok(Plan {
            id,
            version: stored_version,
            limits,
        })
    }

    async fn ensure_plan(&self, plan: &Plan) -> Result<(), MemoryError> {
        self.handle()
            .query_json(
                "IF count(SELECT * FROM plan WHERE version = $version) = 0 { CREATE type::record($table, $id) SET id = $id, version = $version, limits = $limits; }",
                Some(json!({
                    "table": "plan",
                    "id": plan.id,
                    "version": plan.version,
                    "limits": plan.limits,
                })),
            )
            .await
            .map_err(|error| map_storage_error("ensure plan", error))?;
        Ok(())
    }

    async fn load_usage(
        &self,
        tenant_id: &str,
    ) -> Result<crate::operations::quota::UsageCounter, MemoryError> {
        let rows = self
            .handle()
            .query_json(
                "SELECT ingest_window_start, ingest_current_minute, ingested_bytes, episode_count FROM usage WHERE tenant_id = $tenant_id LIMIT 1",
                Some(json!({"tenant_id": tenant_id})),
            )
            .await
            .map_err(|error| map_storage_error("load usage", error))?;
        let Some(row) = rows.into_iter().next() else {
            return Ok(crate::operations::quota::UsageCounter::default());
        };
        Ok(crate::operations::quota::UsageCounter {
            ingest_current_minute: required_u32(&row, "ingest_current_minute")?,
            window_start: required_datetime(&row, "ingest_window_start")?,
            ingested_bytes: required_u64(&row, "ingested_bytes")?,
            episode_count: required_u64(&row, "episode_count")?,
        })
    }

    async fn reserve_ingest_usage(
        &self,
        tenant_id: &str,
        source_bytes: u64,
        episodes: u64,
        plan: &crate::operations::quota::QuotaPlan,
        now: DateTime<Utc>,
    ) -> Result<crate::operations::quota::QuotaDecision, MemoryError> {
        // One hot usage row per Tenant; allow enough attempts that
        // a burst of concurrent ingests each lands one clean write.
        for _attempt in 0..8 {
            // Create the usage row once. The conditional UPDATE below is the
            // admission operation; it increments counters only when every
            // quota predicate still holds at the datastore write point.
            let init = self.handle().query_json(
                    "UPSERT type::record($table, $tenant_id) SET tenant_id = $tenant_id, ingest_window_start = IF ingest_window_start IS NONE THEN type::datetime($now) ELSE ingest_window_start END, ingest_current_minute = IF ingest_current_minute IS NONE THEN 0 ELSE ingest_current_minute END, ingested_bytes = IF ingested_bytes IS NONE THEN 0 ELSE ingested_bytes END, episode_count = IF episode_count IS NONE THEN 0 ELSE episode_count END, open_app_sessions = IF open_app_sessions IS NONE THEN 0 ELSE open_app_sessions END, active_api_keys = IF active_api_keys IS NONE THEN 0 ELSE active_api_keys END, updated_at = time::now()",
                    Some(json!({"table": "usage", "tenant_id": tenant_id, "now": now.to_rfc3339()})),
                )
                .await
                .map_err(|error| map_storage_error("initialize ingest usage", error));
            if let Err(error) = init {
                if is_write_conflict(&error) {
                    tokio::time::sleep(std::time::Duration::from_millis(2)).await;
                    continue;
                }
                return Err(error);
            }
            let reserve = self
                .handle()
                .query_json(
                    "UPDATE type::record($table, $tenant_id) SET ingest_window_start = IF ingest_window_start <= type::datetime($cutoff) THEN type::datetime($now) ELSE ingest_window_start END, ingest_current_minute = IF ingest_window_start <= type::datetime($cutoff) THEN 1 ELSE ingest_current_minute + 1 END, ingested_bytes = ingested_bytes + $bytes, episode_count = episode_count + $episodes, updated_at = time::now() WHERE tenant_id = $tenant_id AND ingested_bytes + $bytes <= $max_bytes AND episode_count + $episodes <= $max_episodes AND $per_minute > 0 AND (ingest_current_minute < $per_minute OR ingest_window_start <= type::datetime($cutoff)) RETURN AFTER",
                    Some(json!({
                        "table": "usage",
                        "tenant_id": tenant_id,
                        "now": now.to_rfc3339(),
                        "cutoff": (now - chrono::Duration::seconds(60)).to_rfc3339(),
                        "bytes": source_bytes,
                        "episodes": episodes,
                        "max_bytes": plan.max_ingested_bytes,
                        "max_episodes": plan.max_episode_count,
                        "per_minute": plan.ingest_per_minute,
                    })),
                )
                .await
                .map_err(|error| map_storage_error("reserve ingest usage", error));
            let rows = match reserve {
                Ok(rows) => rows,
                Err(error) => {
                    if is_write_conflict(&error) {
                        tokio::time::sleep(std::time::Duration::from_millis(2)).await;
                        continue;
                    }
                    return Err(error);
                }
            };
            if !rows.is_empty() {
                return Ok(crate::operations::quota::QuotaDecision::Allow);
            }
            let current = self.load_usage(tenant_id).await?;
            let mut probe = current;
            let decision = crate::operations::quota::enforce_ingest(
                plan,
                &mut probe,
                source_bytes,
                episodes,
                now,
            );
            if decision.is_deny() {
                return Ok(decision);
            }
        }
        Err(MemoryError::Unavailable(
            "ingest quota update contention; retry the request".into(),
        ))
    }

    async fn reconcile_usage(
        &self,
        tenant_id: &str,
        expected: crate::operations::quota::UsageCounter,
    ) -> Result<(), MemoryError> {
        self.handle()
            .query_json(
                "UPSERT type::record($table, $tenant_id) SET tenant_id = $tenant_id, ingest_window_start = type::datetime($window), ingest_current_minute = $count, ingested_bytes = $bytes, episode_count = $episodes, open_app_sessions = IF open_app_sessions IS NONE THEN 0 ELSE open_app_sessions END, active_api_keys = IF active_api_keys IS NONE THEN 0 ELSE active_api_keys END, updated_at = time::now() WHERE (ingest_window_start IS NONE OR ingest_window_start = type::datetime($window)) AND (ingest_current_minute IS NONE OR ingest_current_minute = $count)",
                Some(json!({"table": "usage", "tenant_id": tenant_id, "window": expected.window_start.to_rfc3339(), "count": expected.ingest_current_minute, "bytes": expected.ingested_bytes, "episodes": expected.episode_count})),
            )
            .await
            .map_err(|error| map_storage_error("reconcile usage", error))?;
        Ok(())
    }

    async fn ensure_local_plan(&self, plan: &Plan) -> Result<Plan, MemoryError> {
        if plan.version == 0 {
            return Err(MemoryError::ConfigInvalid(
                "local plan version must be at least 1".into(),
            ));
        }
        let plan_id = format!("local_plan_v{}", plan.version);
        // SurrealDB requires braces around a compound `IF` body and does
        // not accept a nested `IF` directly inside `ELSE`; a single
        // `ELSE IF` keeps the drift check in one statement.
        //
        // The lookup is by **version**, not by id: `idx_plan_version` is
        // unique, and a version created by an earlier OIDC or bootstrap
        // deployment must be reused when its limits agree rather than
        // colliding with a second row.
        //
        // Statement order is BEGIN, LET, IF, LET, IF, SELECT, COMMIT, so
        // the explicit result index below is 5.
        let sql = "
            BEGIN TRANSACTION;
            LET $existing = (SELECT * FROM plan WHERE version = $version LIMIT 1);
            IF array::len($existing) = 0 {
                CREATE type::record('plan', $plan_id) SET
                    id = $plan_id,
                    version = $version,
                    limits = $limits;
            };
            LET $current = (SELECT * FROM plan WHERE version = $version LIMIT 1);
            IF array::len($current) = 0 {
                THROW 'plan_missing';
            } ELSE IF $current[0].limits.max_ingested_bytes != $max_ingested_bytes OR
                      $current[0].limits.max_episode_count != $max_episode_count OR
                      $current[0].limits.ingest_per_minute != $ingest_per_minute OR
                      $current[0].limits.max_open_app_sessions != $max_open_app_sessions OR
                      $current[0].limits.max_active_api_keys != $max_active_api_keys OR
                      $current[0].limits.per_tenant_request_concurrency != $per_tenant_request_concurrency OR
                      $current[0].limits.extraction_concurrency != $extraction_concurrency {
                THROW 'plan_limit_mismatch';
            };
            SELECT * FROM plan WHERE version = $version LIMIT 1;
            COMMIT TRANSACTION;";
        let vars = Some(json!({
            "plan_id": plan_id,
            "version": plan.version,
            "limits": plan.limits,
            "max_ingested_bytes": plan.limits.max_ingested_bytes,
            "max_episode_count": plan.limits.max_episode_count,
            "ingest_per_minute": plan.limits.ingest_per_minute,
            "max_open_app_sessions": plan.limits.max_open_app_sessions,
            "max_active_api_keys": plan.limits.max_active_api_keys,
            "per_tenant_request_concurrency": plan.limits.per_tenant_request_concurrency,
            "extraction_concurrency": plan.limits.extraction_concurrency,
        }));
        let attempt = self.handle().query_json_at(sql, vars.clone(), 5).await;
        let rows = match attempt {
            Ok(rows) => rows,
            Err(error) => {
                // A concurrent replica may have created the version while
                // this transaction was in flight; the unique version index
                // then aborts this attempt. Re-read once: a compatible row
                // means the race was harmless, anything else is real drift.
                self.handle()
                    .query_json_at(sql, vars, 5)
                    .await
                    .map_err(|_| map_storage_error("ensure local plan", error))?
            }
        };
        let Some(row) = rows.into_iter().next() else {
            return Err(MemoryError::Storage(
                "ensure_local_plan returned no rows".into(),
            ));
        };
        let id = row
            .get("id")
            .and_then(record_id_value)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| MemoryError::Storage("plan row has no valid id".into()))?;
        let stored_version = required_u32(&row, "version")?;
        let limits_value = row
            .get("limits")
            .cloned()
            .ok_or_else(|| MemoryError::Storage("plan row has no limits".into()))?;
        let limits = serde_json::from_value(limits_value)
            .map_err(|error| MemoryError::Storage(format!("decode plan limits: {error}")))?;
        Ok(Plan {
            id,
            version: stored_version,
            limits,
        })
    }
}
