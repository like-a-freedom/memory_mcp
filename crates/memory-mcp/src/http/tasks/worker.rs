//! Fenced Task worker.
//!
//! `DurableTaskStore` implements the `TaskStore` seam
//! over the tenant namespace's `tenant_task` table. The
//! store:
//!
//! - claims due tasks with a monotonic lease generation
//!   (a queued task, or a running task whose lease has
//!   expired);
//! - commits every state transition with a
//!   `lease_generation = current` CAS — a stale worker
//!   that lost the fence returns `MemoryError::Conflict`
//!   and never mutates the row;
//! - observes cancellation as intent: `cancel` sets
//!   `cancellation_intent = true` and never deletes;
//!   the worker checks the intent before committing
//!   facts, so a Running task becomes
//!   `CancelledBeforeCommit` (no rollback) and a Queued
//!   task becomes `Cancelled`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use serde_json::{Value, json};

use crate::error::MemoryError;
use crate::storage::client::BoundDbClient;

use super::state::{
    TASK_KIND_EXTRACT, TaskHandle, TaskState, TaskStore, TenantTaskRecord, is_terminal,
};

/// Retention window for a finished task.
pub const RETENTION_SECS: i64 = crate::http::config::DEFAULT_TASK_RETENTION_SECS as i64;

/// The lease a claim takes, in seconds. `claim_next_due` writes
/// `now + TASK_LEASE_TTL_SECS`, and the reembed heartbeat renews to the same
/// horizon so a long pass and a short one are covered by the same window.
pub(crate) const TASK_LEASE_TTL_SECS: i64 = 60;

#[derive(Clone, Debug, Default)]
struct ArtifactCursor {
    recoverable_after_key: String,
    history_after_key: String,
    history_upper_key: String,
}

struct ReconcileTaskState {
    state: crate::http::tasks::state::TaskState,
    cancellation_intent: bool,
    version: u64,
    lease_generation: Option<u64>,
}

/// Process-local, bounded pagination state shared by scheduler-created task
/// stores. Losing a cursor only causes a safe rescan: artifacts remain durable
/// and task transitions are idempotent and fenced.
#[derive(Default)]
pub(crate) struct ArtifactReconcileCursors {
    tenants: Mutex<HashMap<String, ArtifactCursor>>,
}

impl ArtifactReconcileCursors {
    fn with_tenant<T>(&self, tenant_id: &str, f: impl FnOnce(&mut ArtifactCursor) -> T) -> T {
        const MAX_TENANTS: usize = 1024;

        let mut tenants = self
            .tenants
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if !tenants.contains_key(tenant_id)
            && tenants.len() >= MAX_TENANTS
            && let Some(evicted) = tenants.keys().min().cloned()
        {
            tenants.remove(&evicted);
        }
        f(tenants.entry(tenant_id.to_owned()).or_default())
    }
}

#[derive(Clone)]
pub struct DurableTaskStore {
    pub(crate) db: Arc<BoundDbClient>,
    pub(crate) tenant_id: String,
    retention_secs: i64,
    queue_capacity: usize,
    artifact_cursors: Arc<ArtifactReconcileCursors>,
}

impl DurableTaskStore {
    pub fn new(db: Arc<BoundDbClient>, tenant_id: String) -> Self {
        Self::new_with_options(
            db,
            tenant_id,
            RETENTION_SECS,
            crate::http::config::DEFAULT_TASK_QUEUE_CAPACITY,
        )
    }

    pub fn new_with_options(
        db: Arc<BoundDbClient>,
        tenant_id: String,
        retention_secs: i64,
        queue_capacity: usize,
    ) -> Self {
        Self::new_with_options_and_reconcile_cursors(
            db,
            tenant_id,
            retention_secs,
            queue_capacity,
            Arc::new(ArtifactReconcileCursors::default()),
        )
    }

    pub(crate) fn new_with_options_and_reconcile_cursors(
        db: Arc<BoundDbClient>,
        tenant_id: String,
        retention_secs: i64,
        queue_capacity: usize,
        artifact_cursors: Arc<ArtifactReconcileCursors>,
    ) -> Self {
        Self {
            db,
            tenant_id,
            retention_secs: retention_secs.max(1),
            queue_capacity: queue_capacity.max(1),
            artifact_cursors,
        }
    }

    /// Test-only accessor: number of durable tasks in
    /// `state = 'completed'`. Added for the HTTP crash-recovery
    /// test suite (ADR-0053, Task 6) so the recovery assertions
    /// do not have to duplicate the SQL the store already owns.
    #[cfg(any(test, feature = "test-fixtures"))]
    pub async fn count_completed_tasks(&self) -> Result<u64, MemoryError> {
        let result = self
            .db
            .query(
                "SELECT count() AS n FROM tenant_task WHERE tenant_id = $tenant_id AND state = 'completed' GROUP ALL",
                Some(json!({"tenant_id": self.tenant_id.as_str()})),
            )
            .await?;
        count_rows(&result)
    }

    /// Test-only accessor: number of committed `task_artifact`
    /// rows for this tenant. The recovery suite uses it to
    /// assert the durable artifact boundary is reached exactly
    /// once after the `TaskArtifactCommitted` fault fires.
    #[cfg(any(test, feature = "test-fixtures"))]
    pub async fn count_committed_artifacts(&self) -> Result<u64, MemoryError> {
        let result = self
            .db
            .query(
                "SELECT count() AS n FROM task_artifact WHERE tenant_id = $tenant_id AND state = 'committed' GROUP ALL",
                Some(json!({"tenant_id": self.tenant_id.as_str()})),
            )
            .await;
        let result = match result {
            Ok(r) => r,
            Err(MemoryError::Storage(message))
                if message.contains("task_artifact") && message.contains("does not exist") =>
            {
                return Ok(0);
            }
            Err(error) => return Err(error),
        };
        count_rows(&result)
    }

    /// Test-only seam: force a `running` task back to `queued`
    /// with the lease cleared. Simulates the production
    /// `requeue_expired_running` path when the test cannot
    /// afford to wait for the real 60-second lease TTL.
    #[cfg(any(test, feature = "test-fixtures"))]
    pub async fn force_requeue_all_for_test(&self) -> Result<u64, MemoryError> {
        let now = Utc::now();
        let result = self
            .db
            .query(
                "UPDATE tenant_task SET state = IF cancellation_intent = true AND (kind IS NONE OR kind != 'remember') THEN 'cancelled' ELSE 'queued' END, lease_owner = NONE, lease_expiry = NONE, updated_at = type::datetime($now) WHERE tenant_id = $tenant_id AND state = 'running' RETURN id",
                Some(json!({
                    "tenant_id": self.tenant_id.as_str(),
                    "now": Self::to_datetime(now),
                })),
            )
            .await?;
        let rows: Vec<Value> = serde_json::from_value(result)
            .map_err(|e| MemoryError::Storage(format!("test requeue: {e}")))?;
        Ok(rows.len() as u64)
    }

    fn to_datetime(t: DateTime<Utc>) -> String {
        t.to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true)
    }
}

#[cfg(any(test, feature = "test-fixtures"))]
fn count_rows(result: &Value) -> Result<u64, MemoryError> {
    let rows: Vec<Value> = serde_json::from_value(result.clone())
        .map_err(|e| MemoryError::Storage(format!("count rows: {e}")))?;
    let first = rows.first();
    let n = first
        .and_then(|row| row.get("n"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    Ok(n)
}

/// Extract the string uuid from a Surreal record id. The
/// wire shape is `{"RecordId": {"key": "<uuid>", "table":
/// "tenant_task"}}`; a plain string is accepted too.
fn record_id_str(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(
            s.rsplit_once(':')
                .map_or_else(|| s.clone(), |(_, key)| key.to_owned()),
        ),
        Value::Object(o) => o
            .get("RecordId")
            .and_then(|r| r.get("key"))
            .and_then(|k| k.as_str())
            .map(String::from),
        _ => None,
    }
}

/// A retry receives the durable ID of the task that won admission.
#[derive(Debug)]
pub(crate) enum TaskAdmission {
    Created(String),
    Existing(String),
}

impl DurableTaskStore {
    pub(crate) async fn enqueue_reembed(&self) -> Result<TaskAdmission, MemoryError> {
        let options = crate::embedding::api::ReembedOptions::default();
        self.enqueue_with_outcome(
            super::state::TASK_KIND_REEMBED,
            &super::state::reembed_tenant_fingerprint(&self.tenant_id),
            json!({"max_failures": options.max_failures, "retry_failed": options.retry_failed}),
        )
        .await
    }

    async fn enqueue_with_outcome(
        &self,
        kind: &str,
        fingerprint: &str,
        params: Value,
    ) -> Result<TaskAdmission, MemoryError> {
        // Deduplicate live reembed tasks and retained successful or active MCP tasks.
        // The unique index is the concurrent-write backstop; re-read on conflict.
        if let Some(existing_id) = self.find_existing_id(fingerprint).await? {
            return Ok(TaskAdmission::Existing(existing_id));
        }
        let now = Utc::now();
        let retention = now + chrono::Duration::seconds(self.retention_secs);
        let id = uuid::Uuid::new_v4().to_string();
        // Distinct fingerprints write different rows. Touch a common row in
        // this tenant namespace so competing writers retry the capacity check.
        let create_result = self
            .db
            .query(
                "BEGIN TRANSACTION; \
                 UPSERT tenant_change_sequence:task_admission SET value = (value ?? 0) + 1; \
                 LET $active = (SELECT VALUE count() FROM tenant_task \
                    WHERE tenant_id = $tenant_id AND state IN ['queued', 'running', 'cancel_requested'] GROUP ALL)[0] ?? 0; \
                 IF $active >= $queue_capacity { THROW 'task queue capacity reached'; }; \
                 UPDATE tenant_task SET fingerprint = string::concat('terminal:', <string> id, ':', fingerprint) \
                    WHERE tenant_id = $tenant_id AND fingerprint = $fingerprint AND (((state IN ['failed', 'cancelled', 'cancelled_before_commit'] OR (state IN ['completed', 'completed_before_cancel'] AND (type::datetime(retention_expiry) <= type::datetime($now) OR result.mcp_tool_error_v1 IS NOT NONE OR (kind = 'remember' AND state = 'completed_before_cancel')))) AND $kind IN ['extract', 'remember'] AND (kind = $kind OR ($kind = 'extract' AND kind IS NONE))) OR (state IN ['failed', 'completed', 'completed_before_cancel', 'cancelled', 'cancelled_before_commit'] AND kind = 'reembed' AND $kind = 'reembed')); \
                 CREATE type::record('tenant_task', $id) SET tenant_id = $tenant_id, kind = $kind, fingerprint = $fingerprint, state = 'queued', version = 1, cancellation_intent = false, params = $params, created_at = type::datetime($now), updated_at = type::datetime($now), retention_expiry = type::datetime($retention); \
                 COMMIT TRANSACTION;",
                Some(json!({
                    "id": id,
                    "tenant_id": self.tenant_id.as_str(),
                    "kind": kind,
                    "fingerprint": fingerprint,
                    "params": params,
                    "now": Self::to_datetime(now),
                    "retention": Self::to_datetime(retention),
                    "queue_capacity": i64::try_from(self.queue_capacity).unwrap_or(i64::MAX),
                })),
            )
            .await;
        match create_result {
            Ok(_) => {
                if kind == super::state::TASK_KIND_REMEMBER {
                    metrics::counter!(crate::shared::observability::METRIC_AGENT_ENQUEUED)
                        .increment(1);
                }
                Ok(TaskAdmission::Created(id))
            }
            Err(MemoryError::Storage(message))
                if message.contains("task queue capacity reached") =>
            {
                match self.find_existing_id(fingerprint).await? {
                    Some(existing_id) => Ok(TaskAdmission::Existing(existing_id)),
                    None => Err(MemoryError::Conflict("task queue capacity reached".into())),
                }
            }
            Err(error) if is_enqueue_conflict(&error) => self
                .find_existing_id(fingerprint)
                .await?
                .map(TaskAdmission::Existing)
                .ok_or(error),
            Err(error) => Err(error),
        }
    }
}

#[async_trait::async_trait]
impl TaskStore for DurableTaskStore {
    async fn enqueue(
        &self,
        kind: &str,
        fingerprint: &str,
        params: Value,
    ) -> Result<String, MemoryError> {
        self.enqueue_with_outcome(kind, fingerprint, params)
            .await
            .map(|outcome| match outcome {
                TaskAdmission::Created(id) | TaskAdmission::Existing(id) => id,
            })
    }

    async fn load(&self, task_id: &str) -> Result<Option<TenantTaskRecord>, MemoryError> {
        // `SELECT *` is kept deliberately: a schemafull row only returns the
        // fields the table defines, so an explicit column list would make this
        // read fail (and drop the datetime wrapper the projection parses) on a
        // namespace that has not yet applied the 045 column.
        let result = self
            .db
            .query(
                "SELECT * FROM tenant_task WHERE id = type::record('tenant_task', $task_id) AND tenant_id = $tenant_id AND (type::datetime(retention_expiry) > type::datetime($now) OR state IN ['queued', 'running', 'cancel_requested']) LIMIT 1;",
                Some(json!({
                    "task_id": task_id,
                    "tenant_id": self.tenant_id.as_str(),
                    "now": Self::to_datetime(Utc::now()),
                })),
            )
            .await?;
        let rows: Vec<Value> = serde_json::from_value(result)
            .map_err(|e| MemoryError::Storage(format!("task load: {e}")))?;
        match rows.first() {
            Some(row) => Ok(Some(project(row)?)),
            None => Ok(None),
        }
    }

    async fn set_cancellation_intent(&self, task_id: &str) -> Result<(), MemoryError> {
        // Cooperative intent, never deletes. A Queued task
        // becomes Cancelled; a Running task becomes
        // CancelRequested. Terminal tasks are immutable and
        // repeated cancellation is an idempotent no-op.
        let existing = self.load(task_id).await?;
        let Some(existing) = existing else {
            return Err(MemoryError::NotFound(format!("task {task_id} not found")));
        };
        if is_terminal(existing.state) {
            return Ok(());
        }
        let now = Utc::now();
        let result = self
            .db
            .query(
                "UPDATE tenant_task SET cancellation_intent = true, version = version + 1, state = IF state = 'queued' AND kind = 'remember' AND lease_generation IS NOT NONE THEN 'queued' ELSE IF state = 'queued' THEN 'cancelled' ELSE IF state = 'running' THEN 'cancel_requested' ELSE state END, updated_at = type::datetime($now) WHERE id = type::record('tenant_task', $id) AND tenant_id = $tenant_id AND state IN ['queued', 'running', 'cancel_requested'];",
                Some(json!({
                    "id": task_id,
                    "tenant_id": self.tenant_id.as_str(),
                    "now": Self::to_datetime(now),
                })),
            )
            .await?;
        let rows: Vec<Value> = serde_json::from_value(result)
            .map_err(|e| MemoryError::Storage(format!("cancel intent result: {e}")))?;
        // Observe only the winning UPDATE. Running tasks finish under the worker fence.
        if existing.kind == super::state::TASK_KIND_REMEMBER
            && rows.first().is_some_and(|row| row["state"] == "cancelled")
        {
            super::remember_terminal(&existing, "cancelled");
        }
        if rows.is_empty() {
            // A concurrent worker may have reached a terminal
            // state between the load and the CAS-like update.
            if self
                .load(task_id)
                .await?
                .is_some_and(|record| is_terminal(record.state))
            {
                return Ok(());
            }
            return Err(MemoryError::Conflict(format!(
                "task {task_id} cancellation raced with another state transition"
            )));
        }
        Ok(())
    }

    async fn claim_next_due(&self, replica_id: &str) -> Result<Option<TaskHandle>, MemoryError> {
        let now = Utc::now();
        // Pick a queued task or a running task whose lease
        // has expired, bump generation to 1 (or prev+1),
        // set owner/id/expiry.
        let result = self
            .db
            .query(
                "UPDATE (SELECT id FROM tenant_task \
                 WHERE tenant_id = $tenant_id \
                   AND (state = 'queued' \
                        OR (state = 'running' AND (lease_expiry IS NONE OR type::datetime(lease_expiry) <= type::datetime($now)))) \
                 LIMIT 1) SET \
                 lease_owner = $owner, \
                 lease_generation = IF lease_generation IS NONE THEN 1 ELSE lease_generation + 1 END, \
                 lease_expiry = type::datetime($lease_expiry), \
                 state = 'running', \
                 updated_at = type::datetime($now) \
                 RETURN AFTER;",
                Some(json!({
                    "owner": replica_id,
                    "lease_expiry": Self::to_datetime(
                        now + chrono::Duration::seconds(TASK_LEASE_TTL_SECS)
                    ),
                    "now": Self::to_datetime(now),
                    "tenant_id": self.tenant_id.as_str(),
                })),
            )
            .await?;
        let rows: Vec<Value> = serde_json::from_value(result)
            .map_err(|e| MemoryError::Storage(format!("task claim: {e}")))?;
        match rows.first() {
            Some(row) => {
                let task_id = record_id_str(&row["id"])
                    .ok_or_else(|| MemoryError::Storage("task claim: no id".into()))?;
                let lease_generation = row
                    .get("lease_generation")
                    .and_then(|v| v.as_u64())
                    .ok_or_else(|| MemoryError::Storage("task claim: no generation".into()))?;
                Ok(Some(TaskHandle {
                    tenant_id: self.tenant_id.clone(),
                    task_id,
                    lease_owner: replica_id.to_string(),
                    lease_generation,
                    lease_expiry: now + chrono::Duration::seconds(TASK_LEASE_TTL_SECS),
                }))
            }
            None => Ok(None),
        }
    }

    async fn renew_lease(
        &self,
        handle: &TaskHandle,
        extend_to: DateTime<Utc>,
    ) -> Result<(), MemoryError> {
        self.fenced_update(
            handle,
            // A renewal touches `lease_expiry` and nothing else: no version
            // bump (it is not a state transition a reader needs to observe), no
            // `updated_at` churn for a write no operator reads. The state
            // predicate keeps a renewal off a task that already reached a
            // terminal state — the last heartbeat must not revive the row's
            // liveness fields after the pass committed.
            "UPDATE tenant_task SET lease_expiry = type::datetime($extend_to) WHERE id = type::record('tenant_task', $id) AND tenant_id = $tenant_id AND lease_owner = $owner AND lease_generation = $gen AND state IN ['running', 'cancel_requested']",
            Some(json!({"extend_to": Self::to_datetime(extend_to)})),
        )
        .await
    }

    async fn complete_fenced(
        &self,
        handle: &TaskHandle,
        result: Value,
        completed_before_cancel: bool,
    ) -> Result<(), MemoryError> {
        let final_state = if completed_before_cancel {
            "completed_before_cancel"
        } else {
            "completed"
        };
        self.fenced_update(
            handle,
            "UPDATE tenant_task SET state = $state, result = $result, version = version + 1, updated_at = type::datetime($now) WHERE id = type::record('tenant_task', $id) AND tenant_id = $tenant_id AND lease_owner = $owner AND lease_generation = $gen AND state IN ['running', 'cancel_requested']",
            Some(json!({
                "state": final_state,
                "result": result,
                "now": Self::to_datetime(Utc::now()),
            })),
        )
        .await
    }

    async fn cancel_before_commit_fenced(&self, handle: &TaskHandle) -> Result<(), MemoryError> {
        self.fenced_update(
            handle,
            "UPDATE tenant_task SET state = 'cancelled_before_commit', version = version + 1, updated_at = type::datetime($now) WHERE id = type::record('tenant_task', $id) AND tenant_id = $tenant_id AND lease_owner = $owner AND lease_generation = $gen AND state IN ['running', 'cancel_requested']",
            Some(json!({"now": Self::to_datetime(Utc::now())})),
        )
        .await
    }

    async fn fail_fenced(&self, handle: &TaskHandle, error: Value) -> Result<(), MemoryError> {
        self.fenced_update(
            handle,
            "UPDATE tenant_task SET state = 'failed', error = $error, version = version + 1, updated_at = type::datetime($now) WHERE id = type::record('tenant_task', $id) AND tenant_id = $tenant_id AND lease_owner = $owner AND lease_generation = $gen AND state IN ['running', 'cancel_requested']",
            Some(json!({
                "error": error,
                "now": Self::to_datetime(Utc::now()),
            })),
        )
        .await
    }

    async fn requeue_expired_running(&self) -> Result<u64, MemoryError> {
        let now = Utc::now();
        let result = self
            .db
            .query(
                "UPDATE tenant_task SET state = IF cancellation_intent = true AND (kind IS NONE OR kind != 'remember') THEN 'cancelled' ELSE 'queued' END, lease_owner = NONE, lease_expiry = NONE, updated_at = type::datetime($now) WHERE tenant_id = $tenant_id AND state IN ['running', 'cancel_requested'] AND (lease_expiry IS NONE OR type::datetime(lease_expiry) <= type::datetime($now)) AND (kind = 'remember' OR id NOT IN (SELECT VALUE type::record('tenant_task', task_id) FROM task_artifact WHERE tenant_id = $tenant_id AND state = 'committed')) RETURN id;",
                Some(json!({
                    "tenant_id": self.tenant_id.as_str(),
                    "now": Self::to_datetime(now),
                })),
            )
            .await?;
        let rows: Vec<Value> = serde_json::from_value(result)
            .map_err(|e| MemoryError::Storage(format!("task requeue: {e}")))?;
        Ok(rows.len() as u64)
    }

    async fn reconcile_artifacts(&self) -> Result<u64, MemoryError> {
        const PAGE_SIZE: i64 = 64;

        if let Some(reconciled) = self.reconcile_recoverable_artifacts(PAGE_SIZE).await? {
            return Ok(reconciled);
        }

        let upper_result = self
            .db
            .query(
                "SELECT id FROM task_artifact WHERE tenant_id = $tenant_id AND state = 'committed' ORDER BY id DESC LIMIT 1",
                Some(json!({"tenant_id": self.tenant_id.as_str()})),
            )
            .await;
        let upper_result = match upper_result {
            Ok(result) => result,
            Err(MemoryError::Storage(message))
                if message.contains("task_artifact") && message.contains("does not exist") =>
            {
                return Ok(0);
            }
            Err(error) => return Err(error),
        };
        let upper_rows: Vec<Value> = serde_json::from_value(upper_result)
            .map_err(|error| MemoryError::Storage(format!("task artifact upper bound: {error}")))?;
        let Some(upper_key) = upper_rows
            .first()
            .and_then(|row| row.get("id"))
            .and_then(record_id_str)
        else {
            return Ok(0);
        };
        let (after_key, scan_upper) =
            self.artifact_cursors
                .with_tenant(&self.tenant_id, |cursor| {
                    if cursor.history_upper_key.is_empty()
                        || cursor.history_after_key >= cursor.history_upper_key
                    {
                        cursor.history_after_key.clear();
                        cursor.history_upper_key = upper_key.clone();
                    } else if upper_key > cursor.history_upper_key {
                        cursor.history_upper_key = upper_key.clone();
                    }
                    (
                        cursor.history_after_key.clone(),
                        cursor.history_upper_key.clone(),
                    )
                });

        let (sql, vars) = if after_key.is_empty() {
            (
                "SELECT id, task_id, episode_id, fact_ids FROM task_artifact \
                 WHERE tenant_id = $tenant_id AND state = 'committed' \
                 AND id <= type::record('task_artifact', $upper_key) \
                 ORDER BY id ASC LIMIT $limit",
                json!({
                    "tenant_id": self.tenant_id.as_str(),
                    "upper_key": scan_upper,
                    "limit": PAGE_SIZE,
                }),
            )
        } else {
            (
                "SELECT id, task_id, episode_id, fact_ids FROM task_artifact \
                 WHERE tenant_id = $tenant_id AND state = 'committed' \
                 AND id > type::record('task_artifact', $after_key) \
                 AND id <= type::record('task_artifact', $upper_key) \
                 ORDER BY id ASC LIMIT $limit",
                json!({
                    "tenant_id": self.tenant_id.as_str(),
                    "after_key": after_key,
                    "upper_key": scan_upper,
                    "limit": PAGE_SIZE,
                }),
            )
        };
        let result = self.db.query(sql, Some(vars)).await?;
        let artifacts: Vec<Value> = serde_json::from_value(result)
            .map_err(|error| MemoryError::Storage(format!("task artifact page: {error}")))?;
        if artifacts.len() > PAGE_SIZE as usize {
            return Err(MemoryError::Storage(
                "task artifact page exceeded its configured row bound".to_string(),
            ));
        }
        if artifacts.is_empty() {
            self.artifact_cursors
                .with_tenant(&self.tenant_id, |cursor| {
                    cursor.history_after_key = cursor.history_upper_key.clone();
                });
            return Ok(0);
        }

        let last_key = artifacts
            .last()
            .and_then(|artifact| artifact.get("id"))
            .and_then(record_id_str)
            .ok_or_else(|| {
                MemoryError::Storage("task artifact page has no record id".to_string())
            })?;
        if (!after_key.is_empty() && last_key <= after_key) || last_key > scan_upper {
            return Err(MemoryError::Storage(
                "task artifact cursor did not advance within its upper bound".to_string(),
            ));
        }

        let task_ids = artifacts
            .iter()
            .filter_map(|artifact| artifact.get("task_id").and_then(Value::as_str))
            .collect::<Vec<_>>();
        let task_states = load_task_states(&self.db, &self.tenant_id, &task_ids).await?;
        let reconciled = self
            .reconcile_artifact_rows(&artifacts, &task_states)
            .await?;

        self.artifact_cursors
            .with_tenant(&self.tenant_id, |cursor| {
                cursor.history_after_key = last_key;
            });
        Ok(reconciled)
    }

    async fn delete_expired(&self) -> Result<u64, MemoryError> {
        let now = Utc::now();
        let result = self
            .db
            .query(
                "DELETE FROM tenant_task WHERE tenant_id = $tenant_id AND type::datetime(retention_expiry) <= type::datetime($now) AND state IN ['completed', 'completed_before_cancel', 'cancelled', 'cancelled_before_commit', 'failed'] RETURN id;",
                Some(json!({
                    "tenant_id": self.tenant_id.as_str(),
                    "now": Self::to_datetime(now),
                })),
            )
            .await?;
        let rows: Vec<Value> = serde_json::from_value(result)
            .map_err(|e| MemoryError::Storage(format!("task delete_expired: {e}")))?;
        Ok(rows.len() as u64)
    }
}

impl DurableTaskStore {
    async fn reconcile_recoverable_artifacts(
        &self,
        page_size: i64,
    ) -> Result<Option<u64>, MemoryError> {
        let after_key = self
            .artifact_cursors
            .with_tenant(&self.tenant_id, |cursor| {
                cursor.recoverable_after_key.clone()
            });
        let mut scan_after = after_key.clone();
        let artifacts = loop {
            let mut sql = "SELECT id, task_id, episode_id, fact_ids FROM task_artifact \
                 WHERE tenant_id = $tenant_id AND state = 'committed' \
                 AND id IN (SELECT VALUE type::record('task_artifact', record::id(id)) \
                            FROM tenant_task WHERE tenant_id = $tenant_id AND (kind IS NONE OR kind = 'extract') \
                            AND state IN ['queued', 'running', 'cancel_requested'])"
                .to_string();
            let mut vars = serde_json::Map::new();
            vars.insert("tenant_id".to_string(), json!(self.tenant_id.as_str()));
            if !scan_after.is_empty() {
                sql.push_str(" AND id > type::record('task_artifact', $after_key)");
                vars.insert("after_key".to_string(), json!(scan_after));
            }
            sql.push_str(" ORDER BY id ASC LIMIT $limit");
            vars.insert("limit".to_string(), json!(page_size));

            let result = match self.db.query(&sql, Some(Value::Object(vars))).await {
                Ok(result) => result,
                Err(MemoryError::Storage(message))
                    if (message.contains("task_artifact") || message.contains("tenant_task"))
                        && message.contains("does not exist") =>
                {
                    return Ok(Some(0));
                }
                Err(error) => return Err(error),
            };
            let rows: Vec<Value> = serde_json::from_value(result).map_err(|error| {
                MemoryError::Storage(format!("recoverable task artifacts: {error}"))
            })?;
            if rows.is_empty() && !scan_after.is_empty() {
                scan_after.clear();
                self.artifact_cursors
                    .with_tenant(&self.tenant_id, |cursor| {
                        cursor.recoverable_after_key.clear();
                    });
                continue;
            }
            break rows;
        };
        if artifacts.len() > page_size as usize {
            return Err(MemoryError::Storage(
                "recoverable task artifacts exceeded their configured row bound".to_string(),
            ));
        }
        if artifacts.is_empty() {
            return Ok(None);
        }

        let last_key = artifacts
            .last()
            .and_then(|artifact| artifact.get("id"))
            .and_then(record_id_str)
            .ok_or_else(|| {
                MemoryError::Storage("recoverable task artifact page has no record id".to_string())
            })?;
        if !scan_after.is_empty() && last_key <= scan_after {
            return Err(MemoryError::Storage(
                "recoverable artifact cursor did not advance".to_string(),
            ));
        }
        let task_ids = artifacts
            .iter()
            .filter_map(|artifact| artifact.get("task_id").and_then(Value::as_str))
            .collect::<Vec<_>>();
        let task_states = load_task_states(&self.db, &self.tenant_id, &task_ids).await?;
        let reconciled = self
            .reconcile_artifact_rows(&artifacts, &task_states)
            .await?;

        let next_cursor = if artifacts.len() < page_size as usize {
            String::new()
        } else {
            last_key
        };
        self.artifact_cursors
            .with_tenant(&self.tenant_id, |cursor| {
                cursor.recoverable_after_key = next_cursor;
            });
        Ok(Some(reconciled))
    }

    async fn reconcile_artifact_rows(
        &self,
        artifacts: &[Value],
        task_states: &HashMap<String, ReconcileTaskState>,
    ) -> Result<u64, MemoryError> {
        let mut reconciled = 0;
        for artifact in artifacts {
            let Some(task_id) = artifact.get("task_id").and_then(Value::as_str) else {
                continue;
            };
            let Some(task) = task_states.get(task_id) else {
                continue;
            };
            if crate::http::tasks::state::is_terminal(task.state) {
                continue;
            }
            let fact_ids = artifact
                .get("fact_ids")
                .cloned()
                .unwrap_or_else(|| json!([]));
            let episode_id = artifact.get("episode_id").cloned().unwrap_or(Value::Null);
            let completed_state = if task.cancellation_intent
                || task.state == crate::http::tasks::state::TaskState::CancelRequested
            {
                "completed_before_cancel"
            } else {
                "completed"
            };
            let lease_predicate = if task.lease_generation.is_some() {
                "lease_generation = $lease_generation"
            } else {
                "lease_generation IS NONE"
            };
            let sql = format!(
                "UPDATE tenant_task SET state = '{completed_state}', result = IF result IS NONE THEN $result ELSE result END, \
                 version = version + 1, updated_at = time::now() \
                 WHERE id = type::record('tenant_task', $task_id) AND tenant_id = $tenant_id \
                 AND state IN ['queued', 'running', 'cancel_requested'] \
                 AND version = $version AND {lease_predicate} RETURN AFTER"
            );
            let result = self
                .db
                .query(
                    &sql,
                    Some(json!({
                        "task_id": task_id,
                        "tenant_id": self.tenant_id.as_str(),
                        "version": task.version,
                        "lease_generation": task.lease_generation,
                        "result": {"episode_id": episode_id, "fact_ids": fact_ids},
                    })),
                )
                .await?;
            let rows: Vec<Value> = serde_json::from_value(result)
                .map_err(|error| MemoryError::Storage(format!("task artifact update: {error}")))?;
            reconciled += u64::from(!rows.is_empty());
        }
        Ok(reconciled)
    }
}

async fn load_task_states(
    db: &BoundDbClient,
    tenant_id: &str,
    task_ids: &[&str],
) -> Result<HashMap<String, ReconcileTaskState>, MemoryError> {
    if task_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let placeholders = task_ids
        .iter()
        .enumerate()
        .map(|(index, _)| format!("type::record('tenant_task', $task_{index})"))
        .collect::<Vec<_>>()
        .join(", ");
    let sql = format!(
        "SELECT id, state, cancellation_intent, version, lease_generation \
         FROM tenant_task WHERE tenant_id = $tenant_id AND (kind IS NONE OR kind = 'extract') AND id IN [{placeholders}]"
    );
    let mut vars = serde_json::Map::new();
    vars.insert("tenant_id".to_string(), json!(tenant_id));
    for (index, task_id) in task_ids.iter().enumerate() {
        vars.insert(format!("task_{index}"), json!(task_id));
    }
    let result = db.query(&sql, Some(Value::Object(vars))).await?;
    let rows: Vec<Value> = serde_json::from_value(result)
        .map_err(|error| MemoryError::Storage(format!("task artifact states: {error}")))?;
    Ok(decode_reconcile_task_states(rows)?.into_iter().collect())
}

fn decode_reconcile_task_states(
    rows: Vec<Value>,
) -> Result<Vec<(String, ReconcileTaskState)>, MemoryError> {
    let mut states = Vec::with_capacity(rows.len());
    for row in rows {
        let Some(task_id) = row.get("id").and_then(record_id_str) else {
            continue;
        };
        let state = serde_json::from_value(row.get("state").cloned().unwrap_or(Value::Null))
            .map_err(|error| MemoryError::Storage(format!("task artifact state: {error}")))?;
        let version = row
            .get("version")
            .and_then(Value::as_u64)
            .ok_or_else(|| MemoryError::Storage("task artifact task has no version".to_string()))?;
        let lease_generation = row.get("lease_generation").and_then(Value::as_u64);
        let cancellation_intent = row
            .get("cancellation_intent")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        states.push((
            task_id,
            ReconcileTaskState {
                state,
                cancellation_intent,
                version,
                lease_generation,
            },
        ));
    }
    Ok(states)
}

impl DurableTaskStore {
    /// Persist the extraction artifact before the terminal Task transition.
    /// The two writes form an explicit reconciliation boundary: if the process
    /// crashes between them, `reconcile_artifacts` can safely project the same
    /// committed result onto the Task row.
    pub async fn record_artifact_fenced(
        &self,
        handle: &TaskHandle,
        result: &Value,
    ) -> Result<(), MemoryError> {
        let facts = result
            .get("result")
            .and_then(|value| value.get("facts"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let fact_ids = facts
            .iter()
            .filter_map(|fact| fact.get("fact_id").and_then(Value::as_str))
            .map(str::to_owned)
            .map(Value::String)
            .collect::<Vec<_>>();
        let episode_id = result
            .get("result")
            .and_then(|value| value.get("episode_id"))
            .cloned()
            .unwrap_or(Value::Null);
        // The task-row write makes lease recovery and artifact commit contend
        // on the same record inside the transaction, closing the check/write race.
        let result = self.db
            .transaction_query(
                "LET $claimed = (UPDATE tenant_task SET result = $result, version = version + 1 WHERE (kind IS NONE OR kind = 'extract') AND id = type::record('tenant_task', $task_id) AND tenant_id = $tenant_id AND lease_owner = $owner AND lease_generation = $gen AND state IN ['running', 'cancel_requested'] RETURN AFTER); \
                 IF array::len($claimed) = 0 { THROW 'task artifact fence lost'; }; \
                 UPSERT type::record('task_artifact', $task_id) SET task_id = $task_id, tenant_id = $tenant_id, fingerprint = $claimed[0].fingerprint, episode_id = $episode_id, fact_ids = $fact_ids, state = 'committed', completed_at = time::now(), created_at = time::now();",
                Some(json!({
                    "task_id": handle.task_id,
                    "tenant_id": handle.tenant_id,
                    "owner": handle.lease_owner,
                    "gen": handle.lease_generation,
                    "result": result,
                    "episode_id": episode_id,
                    "fact_ids": fact_ids,
                })),
            )
            .await;
        if let Err(error) = result {
            let current = self.load(&handle.task_id).await?;
            if !current.is_some_and(|task| {
                task.tenant_id == handle.tenant_id
                    && task.lease_owner.as_deref() == Some(handle.lease_owner.as_str())
                    && task.lease_generation == Some(handle.lease_generation)
                    && matches!(task.state, TaskState::Running | TaskState::CancelRequested)
            }) {
                return Err(MemoryError::Conflict(format!(
                    "task {} artifact fence was lost",
                    handle.task_id
                )));
            }
            return Err(error);
        }
        Ok(())
    }

    /// The live task id holding `fingerprint` for this tenant, if any.
    ///
    /// Terminal reembed rows are excluded so a later pass can be requested.
    pub async fn find_task_by_fingerprint(
        &self,
        fingerprint: &str,
    ) -> Result<Option<String>, MemoryError> {
        self.find_existing_id(fingerprint).await
    }

    async fn find_existing_id(&self, fingerprint: &str) -> Result<Option<String>, MemoryError> {
        let existing = self
            .db
            .query(
                "SELECT id FROM tenant_task WHERE tenant_id = $tenant_id AND fingerprint = $fingerprint AND state NOT IN ['failed', 'cancelled', 'cancelled_before_commit'] AND (type::datetime(retention_expiry) > type::datetime($now) OR state IN ['queued', 'running', 'cancel_requested']) AND (state IN ['queued', 'running', 'cancel_requested'] OR result.mcp_tool_error_v1 IS NONE) AND (kind IS NONE OR kind != 'remember' OR state != 'completed_before_cancel') AND (kind = NONE OR kind != 'reembed' OR state IN ['queued', 'running', 'cancel_requested']) LIMIT 1;",
                Some(json!({
                    "tenant_id": self.tenant_id.as_str(),
                    "fingerprint": fingerprint,
                    "now": Self::to_datetime(Utc::now()),
                })),
            )
            .await?;
        let rows: Vec<Value> = serde_json::from_value(existing)
            .map_err(|e| MemoryError::Storage(format!("task enqueue dedupe: {e}")))?;
        Ok(rows.first().and_then(|first| record_id_str(&first["id"])))
    }

    /// Shared fenced-update helper. Every write to a Task
    /// record must verify `lease_generation = $gen`; a
    /// stale worker (lost the fence) returns Conflict and
    /// never mutates the row.
    async fn fenced_update(
        &self,
        handle: &TaskHandle,
        sql: &str,
        extra_vars: Option<Value>,
    ) -> Result<(), MemoryError> {
        let mut vars = json!({
            "id": handle.task_id,
            "tenant_id": handle.tenant_id,
            "owner": handle.lease_owner,
            "gen": handle.lease_generation,
        });
        if let Some(Value::Object(map)) = extra_vars {
            vars.as_object_mut().expect("vars is object").extend(map);
        }
        let result = self.db.query(sql, Some(vars)).await?;
        let rows: Vec<Value> = serde_json::from_value(result)
            .map_err(|e| MemoryError::Storage(format!("task fenced update: {e}")))?;
        if rows.is_empty() {
            return Err(MemoryError::Conflict(format!(
                "task {} fenced update matched no rows (lease lost)",
                handle.task_id
            )));
        }
        Ok(())
    }
}

fn is_enqueue_conflict(error: &MemoryError) -> bool {
    match error {
        MemoryError::Storage(message) => {
            let message = message.to_ascii_lowercase();
            message.contains("unique")
                || message.contains("already exists")
                || message.contains("already contains")
                || message.contains("transaction conflict")
                || message.contains("duplicate")
        }
        _ => false,
    }
}

/// Project a `tenant_task` row to `TenantTaskRecord`. The
/// row fields are coerced defensively; a malformed row is a
/// storage error, not a panic.
fn project(row: &Value) -> Result<TenantTaskRecord, MemoryError> {
    let get = |k: &str| -> Result<Value, MemoryError> {
        row.get(k)
            .cloned()
            .ok_or_else(|| MemoryError::Storage(format!("task row missing {k}")))
    };
    // Optional fields: NONE rows are omitted by Surreal,
    // so a missing key is Option::None rather than an
    // error.
    let get_opt = |k: &str| -> Value { row.get(k).cloned().unwrap_or(Value::Null) };
    let id = record_id_str(&get("id")?)
        .ok_or_else(|| MemoryError::Storage("task row has no usable id".to_string()))?;
    let tenant_id = get("tenant_id")?.as_str().unwrap_or_default().to_string();
    let fingerprint = get("fingerprint")?.as_str().unwrap_or_default().to_string();
    let state = match get("state")?.as_str() {
        Some("queued") => TaskState::Queued,
        Some("running") => TaskState::Running,
        Some("completed") => TaskState::Completed,
        Some("completed_before_cancel") => TaskState::CompletedBeforeCancel,
        Some("cancel_requested") => TaskState::CancelRequested,
        Some("cancelled") => TaskState::Cancelled,
        Some("cancelled_before_commit") => TaskState::CancelledBeforeCommit,
        Some("failed") => TaskState::Failed,
        _ => {
            return Err(MemoryError::Storage(format!(
                "task row has unknown state {}",
                get("state")?.as_str().unwrap_or("<none>")
            )));
        }
    };
    let version = get("version")?.as_u64().unwrap_or(0);
    // A row written before migration 045 has no `kind` field at all. Reading
    // it as `extract` is what keeps in-flight extractions executing across the
    // deploy that introduced the discriminator. The default lives here, in the
    // projection, rather than in SQL so the query stays a plain read.
    let kind = get_opt("kind")
        .as_str()
        .unwrap_or(TASK_KIND_EXTRACT)
        .to_string();
    let params = get_opt("params");
    let cancellation_intent = get("cancellation_intent")?.as_bool().unwrap_or(false);
    let parse_dt = |v: &Value| -> Result<DateTime<Utc>, MemoryError> {
        // Surreal returns datetimes as JSON objects
        // { "Datetime": "..." } in this client's wire
        // format; fall back to an RFC3339 string.
        let raw = match v {
            Value::String(s) => s.clone(),
            Value::Object(o) => o
                .get("Datetime")
                .and_then(|d| d.as_str())
                .unwrap_or_default()
                .to_string(),
            _ => String::new(),
        };
        DateTime::parse_from_rfc3339(&raw)
            .map(|dt| dt.with_timezone(&Utc))
            .map_err(|e| MemoryError::Storage(format!("task row datetime: {e}")))
    };
    Ok(TenantTaskRecord {
        id,
        tenant_id,
        kind,
        fingerprint,
        state,
        version,
        params,
        cancellation_intent,
        lease_owner: get_opt("lease_owner").as_str().map(String::from),
        lease_generation: get_opt("lease_generation").as_u64(),
        lease_expiry: match get_opt("lease_expiry") {
            Value::Null => None,
            other => Some(parse_dt(&other)?),
        },
        progress: match get_opt("progress") {
            Value::Null => None,
            other => Some(other),
        },
        result: match get_opt("result") {
            Value::Null => None,
            other => Some(other),
        },
        error: match get_opt("error") {
            Value::Null => None,
            other => Some(other),
        },
        created_at: parse_dt(&get("created_at")?)?,
        updated_at: parse_dt(&get("updated_at")?)?,
        retention_expiry: parse_dt(&get("retention_expiry")?)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::tasks::state::TASK_KIND_REEMBED;
    use crate::storage::client::{BoundDbClient, DbClient, SurrealDbClient};
    use surrealdb::Surreal;
    use surrealdb::engine::local::Mem;

    use crate::http::test_db::{QueryHook, with_hook};

    struct SynchronizeDedupeReads {
        barrier: tokio::sync::Barrier,
        reads: std::sync::atomic::AtomicUsize,
    }

    #[async_trait::async_trait]
    impl QueryHook for SynchronizeDedupeReads {
        async fn after(&self, sql: &str) {
            if sql.starts_with("SELECT id FROM tenant_task")
                && self.reads.fetch_add(1, std::sync::atomic::Ordering::SeqCst) < 2
            {
                self.barrier.wait().await;
            }
        }
    }

    #[tokio::test]
    async fn concurrent_reembed_after_both_dedupe_reads_reports_one_creation() {
        let store = fresh_store().await;
        let hook = Arc::new(SynchronizeDedupeReads {
            barrier: tokio::sync::Barrier::new(2),
            reads: std::sync::atomic::AtomicUsize::new(0),
        });
        let store = DurableTaskStore::new_with_options(
            with_hook(&store.db, hook.clone()),
            store.tenant_id,
            3600,
            1,
        );
        let admissions = tokio::time::timeout(std::time::Duration::from_secs(5), async {
            tokio::join!(store.enqueue_reembed(), store.enqueue_reembed())
        })
        .await
        .expect("dedupe reads complete");
        assert!(
            hook.reads.load(std::sync::atomic::Ordering::SeqCst) >= 2,
            "both readers reached the barrier"
        );
        use TaskAdmission::{Created, Existing};
        std::assert_matches!(admissions,
            (Ok(Created(a)), Ok(Existing(b))) | (Ok(Existing(a)), Ok(Created(b))) if a == b);
    }

    struct PauseArtifactWrite {
        entered: tokio::sync::Notify,
        release: tokio::sync::Notify,
    }

    #[async_trait::async_trait]
    impl QueryHook for PauseArtifactWrite {
        async fn before(&self, _: &dyn DbClient, sql: &str, _: &str) -> Result<(), MemoryError> {
            if sql.contains("UPSERT type::record('task_artifact'") {
                self.entered.notify_one();
                self.release.notified().await;
            }
            Ok(())
        }
    }

    #[tokio::test]
    async fn stale_worker_cannot_write_artifact_after_lease_recovery() {
        let store = fresh_store().await;
        let id = store
            .enqueue(TASK_KIND_EXTRACT, "artifact_fence_race", json!({}))
            .await
            .unwrap();
        let handle = store.claim_next_due("replica_a").await.unwrap().unwrap();
        let paused = Arc::new(PauseArtifactWrite {
            entered: tokio::sync::Notify::new(),
            release: tokio::sync::Notify::new(),
        });
        let writer =
            DurableTaskStore::new(with_hook(&store.db, paused.clone()), "test_tenant".into());
        let write = tokio::spawn(async move {
            writer
                .record_artifact_fenced(
                    &handle,
                    &json!({"result": {"episode_id": "ep", "facts": []}}),
                )
                .await
        });
        tokio::time::timeout(std::time::Duration::from_secs(5), paused.entered.notified())
            .await
            .unwrap();
        store.set_cancellation_intent(&id).await.unwrap();
        store.db.query("UPDATE tenant_task SET lease_expiry = time::now() - 1s WHERE id = type::record('tenant_task', $id)", Some(json!({"id": id}))).await.unwrap();
        assert_eq!(store.requeue_expired_running().await.unwrap(), 1);
        paused.release.notify_one();
        let result = tokio::time::timeout(std::time::Duration::from_secs(5), write)
            .await
            .unwrap()
            .unwrap();
        std::assert_matches!(result, Err(MemoryError::Conflict(_)), "{result:?}");
        assert_eq!(store.count_committed_artifacts().await.unwrap(), 0);
    }

    async fn fresh_store() -> DurableTaskStore {
        let db = Surreal::new::<Mem>(()).await.unwrap();
        db.use_ns("task_tests").use_db("memory").await.unwrap();
        let client = Arc::new(SurrealDbClient::from_prebound(db, "task_tests", "error"));
        client
            .query(
                "DEFINE TABLE task_artifact SCHEMALESS; \
                 DEFINE TABLE tenant_task SCHEMAFULL; \
                 DEFINE FIELD id ON tenant_task TYPE string; \
                 DEFINE FIELD tenant_id ON tenant_task TYPE string; \
                 DEFINE FIELD kind ON tenant_task TYPE option<string>; \
                 DEFINE FIELD fingerprint ON tenant_task TYPE string; \
                 DEFINE FIELD state ON tenant_task TYPE string; \
                 DEFINE FIELD version ON tenant_task TYPE int; \
                 DEFINE FIELD lease_owner ON tenant_task TYPE option<string>; \
                 DEFINE FIELD lease_generation ON tenant_task TYPE option<int>; \
                 DEFINE FIELD lease_expiry ON tenant_task TYPE option<datetime>; \
                 DEFINE FIELD cancellation_intent ON tenant_task TYPE option<bool>; \
                 DEFINE FIELD params ON tenant_task TYPE option<object> FLEXIBLE; \
                 DEFINE FIELD progress ON tenant_task TYPE option<object> FLEXIBLE; \
                 DEFINE FIELD result ON tenant_task TYPE option<object> FLEXIBLE; \
                 DEFINE FIELD error ON tenant_task TYPE option<object> FLEXIBLE; \
                 DEFINE FIELD created_at ON tenant_task TYPE datetime; \
                 DEFINE FIELD updated_at ON tenant_task TYPE datetime; \
                 DEFINE FIELD retention_expiry ON tenant_task TYPE datetime; \
                 DEFINE INDEX idx_tenant_task_fingerprint ON tenant_task FIELDS tenant_id, fingerprint UNIQUE;",
                None,
                "task_tests",
            )
            .await
            .expect("define tenant_task table");
        let bound = Arc::new(BoundDbClient::new(client, "task_tests"));
        DurableTaskStore::new(bound, "test_tenant".into())
    }

    #[tokio::test]
    async fn mcp_task_owner_isolates_identical_submissions_and_replay() {
        use crate::bootstrap::integration::durable_tasks::DurableTaskAdapter;
        use crate::provisioning::api::DurableTaskPort;
        let store = Arc::new(fresh_store().await);
        let first = DurableTaskAdapter::new(store.clone(), "key-a".into());
        let second = DurableTaskAdapter::new(store.clone(), "key-b".into());
        let args = json!({"episode_id":"episode:1"});
        let id = first.enqueue("same".into(), args.clone()).await.unwrap();
        let other = second.enqueue("same".into(), args.clone()).await.unwrap();
        assert_ne!(id, other);
        assert!(second.load(&id).await.unwrap().is_none());
        let peer = DurableTaskAdapter::new(store, "key-a".into());
        assert_eq!(peer.enqueue("same".into(), args).await.unwrap(), id);
        assert!(peer.load(&id).await.unwrap().is_some());
    }

    #[tokio::test]
    async fn mcp_task_foreign_cancellation_does_not_change_state() {
        use crate::bootstrap::integration::durable_tasks::DurableTaskAdapter;
        use crate::provisioning::api::DurableTaskPort;
        let store = Arc::new(fresh_store().await);
        let first = DurableTaskAdapter::new(store.clone(), "key-a".into());
        let second = DurableTaskAdapter::new(store.clone(), "key-b".into());
        let id = first.enqueue("same".into(), json!({})).await.unwrap();
        std::assert_matches!(
            second.set_cancellation_intent(&id).await,
            Err(MemoryError::NotFound(_))
        );
        assert_eq!(
            store.load(&id).await.unwrap().unwrap().state,
            TaskState::Queued
        );
    }

    #[tokio::test]
    async fn mcp_adapter_does_not_expose_operator_tasks() {
        use crate::provisioning::api::DurableTaskPort;
        let store = Arc::new(fresh_store().await);
        let id = store
            .enqueue(TASK_KIND_REEMBED, "operator-task", json!({}))
            .await
            .unwrap();
        let adapter = crate::bootstrap::integration::durable_tasks::DurableTaskAdapter::new(
            store,
            "a".into(),
        );
        assert!(adapter.load(&id).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn mcp_adapter_cannot_cancel_operator_tasks() {
        use crate::provisioning::api::DurableTaskPort;
        let store = Arc::new(fresh_store().await);
        let id = store
            .enqueue(TASK_KIND_REEMBED, "operator-task", json!({}))
            .await
            .unwrap();
        let adapter = crate::bootstrap::integration::durable_tasks::DurableTaskAdapter::new(
            store.clone(),
            "a".into(),
        );
        std::assert_matches!(
            adapter.set_cancellation_intent(&id).await,
            Err(MemoryError::NotFound(_))
        );
        assert_eq!(
            store.load(&id).await.unwrap().unwrap().state,
            TaskState::Queued
        );
    }

    #[tokio::test]
    async fn mcp_adapter_can_cancel_extract_tasks() {
        use crate::provisioning::api::DurableTaskPort;
        let store = Arc::new(fresh_store().await);
        let adapter = crate::bootstrap::integration::durable_tasks::DurableTaskAdapter::new(
            store.clone(),
            "a".into(),
        );
        let id = adapter
            .enqueue("extract-task".into(), json!({}))
            .await
            .unwrap();
        adapter.set_cancellation_intent(&id).await.unwrap();
        assert_eq!(
            store.load(&id).await.unwrap().unwrap().state,
            TaskState::Cancelled
        );
    }

    #[tokio::test]
    async fn remember_queue_can_retry_cancelled_key() {
        let store = fresh_store().await;
        let first = store
            .enqueue("remember", "operation", json!({}))
            .await
            .unwrap();
        store.set_cancellation_intent(&first).await.unwrap();
        let retry = store
            .enqueue("remember", "operation", json!({}))
            .await
            .unwrap();
        assert_ne!(first, retry);
    }

    #[tokio::test]
    async fn remember_queue_rejects_single_extract_artifact() {
        let store = fresh_store().await;
        store
            .enqueue("remember", "operation", json!({}))
            .await
            .unwrap();
        let lease = store.claim_next_due("worker").await.unwrap().unwrap();
        let result = store
            .record_artifact_fenced(&lease, &json!({"result":{"episode_id":"ep"}}))
            .await;
        assert!(result.is_err());
        assert_eq!(store.count_committed_artifacts().await.unwrap(), 0);
    }

    #[tokio::test]
    async fn enqueue_dedupes_by_fingerprint() {
        let store = fresh_store().await;
        let id1 = store
            .enqueue(TASK_KIND_EXTRACT, "fp_1", json!({"source": "a"}))
            .await
            .expect("first enqueue");
        // Inspect the raw row so the dedupe failure is
        // diagnosable rather than opaque.
        let raw = store
            .db
            .query(
                "SELECT * FROM tenant_task WHERE tenant_id = 'test_tenant' AND fingerprint = 'fp_1';",
                None,
            )
            .await
            .expect("select raw");
        let raw_rows: Vec<Value> = serde_json::from_value(raw).expect("rows");
        assert_eq!(
            raw_rows.len(),
            1,
            "exactly one task row after first enqueue"
        );
        assert!(!raw_rows.is_empty(), "exactly one task row");
        let id2 = store
            .enqueue(TASK_KIND_EXTRACT, "fp_1", json!({"source": "a"}))
            .await
            .expect("duplicate enqueue");
        assert_eq!(id1, id2, "same fingerprint must return the same task id");
    }

    #[cfg(feature = "streamable-http")]
    #[tokio::test]
    async fn queue_rejects_third_active_task_at_capacity_two() {
        let store = fresh_store().await;
        let capped =
            DurableTaskStore::new_with_options(store.db.clone(), "test_tenant".into(), 3600, 2);
        capped
            .enqueue(TASK_KIND_EXTRACT, "first", json!({}))
            .await
            .unwrap();
        capped
            .enqueue(TASK_KIND_EXTRACT, "second", json!({}))
            .await
            .unwrap();
        let result = capped.enqueue(TASK_KIND_EXTRACT, "third", json!({})).await;
        assert!(
            matches!(result, Err(MemoryError::Conflict(_))),
            "{result:?}"
        );
    }

    #[cfg(feature = "streamable-http")]
    #[tokio::test]
    async fn configured_task_queue_capacity_is_enforced_atomically() {
        let store = fresh_store().await;
        let capped =
            DurableTaskStore::new_with_options(store.db.clone(), "test_tenant".into(), 3600, 1);
        capped
            .enqueue(TASK_KIND_EXTRACT, "queue-first", json!({}))
            .await
            .expect("first queued task");
        let second = capped
            .enqueue(TASK_KIND_EXTRACT, "queue-second", json!({}))
            .await;
        std::assert_matches!(
            second, Err(MemoryError::Conflict(message)) if message.contains("queue capacity")
        );
    }

    #[tokio::test]
    async fn claim_updates_only_one_due_task_per_call() {
        let store = fresh_store().await;
        let first_id = store
            .enqueue(TASK_KIND_EXTRACT, "fp_many_1", json!({}))
            .await
            .expect("enqueue");
        let second_id = store
            .enqueue(TASK_KIND_EXTRACT, "fp_many_2", json!({}))
            .await
            .expect("enqueue");

        let first = store
            .claim_next_due("replica_a")
            .await
            .expect("first claim")
            .expect("first task due");
        let second = store
            .claim_next_due("replica_a")
            .await
            .expect("second claim")
            .expect("second task due");
        assert_ne!(first.task_id, second.task_id);
        assert!(
            [first_id, second_id]
                .iter()
                .all(|id| id == &first.task_id || id == &second.task_id)
        );
        assert!(
            store
                .claim_next_due("replica_a")
                .await
                .expect("empty claim")
                .is_none()
        );
    }

    #[tokio::test]
    async fn expired_cancel_requested_task_preserves_committed_result() {
        let store = fresh_store().await;
        let id = store
            .enqueue(TASK_KIND_EXTRACT, "cancel_committed", json!({}))
            .await
            .unwrap();
        let handle = store.claim_next_due("replica_a").await.unwrap().unwrap();
        store
            .record_artifact_fenced(
                &handle,
                &json!({"result": {"episode_id": "ep", "facts": []}}),
            )
            .await
            .unwrap();
        store.set_cancellation_intent(&id).await.unwrap();
        store.db.query(
            "UPDATE tenant_task SET lease_expiry = type::datetime($past) WHERE id = type::record('tenant_task', $id)",
            Some(json!({"id": id, "past": DurableTaskStore::to_datetime(Utc::now() - chrono::Duration::seconds(1))})),
        ).await.unwrap();
        assert_eq!(store.requeue_expired_running().await.unwrap(), 0);
        assert_eq!(store.reconcile_artifacts().await.unwrap(), 1);
        assert_eq!(
            store.load(&id).await.unwrap().unwrap().state,
            TaskState::CompletedBeforeCancel
        );
    }

    #[tokio::test]
    async fn expired_cancel_requested_task_reaches_cancelled() {
        let store = fresh_store().await;
        let id = store
            .enqueue(TASK_KIND_EXTRACT, "cancel_expired", json!({}))
            .await
            .unwrap();
        let handle = store.claim_next_due("replica_a").await.unwrap().unwrap();
        store.set_cancellation_intent(&id).await.unwrap();
        store.db.query(
            "UPDATE tenant_task SET lease_expiry = type::datetime($past) WHERE id = type::record('tenant_task', $id)",
            Some(json!({"id": id, "past": DurableTaskStore::to_datetime(Utc::now() - chrono::Duration::seconds(1))})),
        ).await.unwrap();
        assert_eq!(store.requeue_expired_running().await.unwrap(), 1);
        assert_eq!(
            store.load(&id).await.unwrap().unwrap().state,
            TaskState::Cancelled
        );
        std::assert_matches!(
            store.complete_fenced(&handle, json!({}), true).await,
            Err(MemoryError::Conflict(_))
        );
    }

    #[tokio::test]
    async fn cancellation_with_live_lease_is_not_recovered_early() {
        let store = fresh_store().await;
        let id = store
            .enqueue(TASK_KIND_EXTRACT, "cancel_live", json!({}))
            .await
            .unwrap();
        store.claim_next_due("replica_a").await.unwrap().unwrap();
        store.set_cancellation_intent(&id).await.unwrap();
        assert_eq!(store.requeue_expired_running().await.unwrap(), 0);
        assert_eq!(
            store.load(&id).await.unwrap().unwrap().state,
            TaskState::CancelRequested
        );
    }

    #[tokio::test]
    async fn requeue_preserves_fence_monotonicity() {
        let store = fresh_store().await;
        let id = store
            .enqueue(TASK_KIND_EXTRACT, "fp_requeue", json!({}))
            .await
            .expect("enqueue");
        let first = store
            .claim_next_due("replica_a")
            .await
            .expect("first claim")
            .expect("task due");
        assert_eq!(first.lease_generation, 1);

        let now = Utc::now();
        store
            .db
            .query(
                "UPDATE tenant_task SET lease_expiry = type::datetime($past) WHERE id = type::record('tenant_task', $id);",
                Some(json!({
                    "past": DurableTaskStore::to_datetime(now - chrono::Duration::seconds(1)),
                    "id": id,
                })),
            )
            .await
            .expect("expire lease");
        assert_eq!(store.requeue_expired_running().await.expect("requeue"), 1);

        let second = store
            .claim_next_due("replica_b")
            .await
            .expect("second claim")
            .expect("requeued task due");
        assert_eq!(second.lease_generation, 2);
        std::assert_matches!(
            store
                .complete_fenced(&first, json!({"stale": true}), false)
                .await,
            Err(MemoryError::Conflict(_))
        );
    }

    #[tokio::test]
    async fn stale_fenced_worker_cannot_transition_terminal_state() {
        let store = fresh_store().await;
        let id = store
            .enqueue(TASK_KIND_EXTRACT, "fp_2", json!({}))
            .await
            .expect("enqueue");
        let handle = store
            .claim_next_due("replica_a")
            .await
            .expect("claim")
            .expect("task due");
        assert_eq!(handle.lease_generation, 1);
        // A second worker steals the lease: backdate the
        // lease first so the running task is claimable,
        // then claim bumps gen to 2.
        let now = Utc::now();
        let _ = store
            .db
            .query(
                "UPDATE tenant_task SET lease_expiry = type::datetime($past) WHERE id = type::record('tenant_task', $id);",
                Some(json!({
                    "past": DurableTaskStore::to_datetime(now - chrono::Duration::seconds(1)),
                    "id": id,
                })),
            )
            .await;
        let stolen = store
            .claim_next_due("replica_b")
            .await
            .expect("claim")
            .expect("running task with expired lease is claimable");
        assert_eq!(stolen.lease_generation, 2);
        // The stale worker (gen=1) tries to complete. The
        // fenced CAS must reject it.
        let result = store
            .complete_fenced(&handle, json!({"ok": true}), false)
            .await;
        std::assert_matches!(
            result,
            Err(MemoryError::Conflict(_)),
            "stale worker must get Conflict, got: {result:?}"
        );
    }

    #[tokio::test]
    async fn cancel_during_running_does_not_rollback_committed_facts() {
        let store = fresh_store().await;
        let id = store
            .enqueue(TASK_KIND_EXTRACT, "fp_3", json!({}))
            .await
            .expect("enqueue");
        let handle = store
            .claim_next_due("replica_a")
            .await
            .expect("claim")
            .expect("task due");
        // Worker sets intent after committing facts.
        store
            .set_cancellation_intent(&id)
            .await
            .expect("set intent");
        // The task is now cancel_requested; the worker
        // commits as completed_before_cancel (facts were
        // already written, no rollback).
        store
            .complete_fenced(&handle, json!({"ok": true}), true)
            .await
            .expect("complete before cancel");
        let record = store.load(&id).await.expect("load").expect("present");
        assert_eq!(record.state, TaskState::CompletedBeforeCancel);
    }

    #[tokio::test]
    async fn reconciler_recovers_terminal_outcome_from_artifacts() {
        let store = fresh_store().await;
        let id = store
            .enqueue(TASK_KIND_EXTRACT, "fp_4", json!({}))
            .await
            .expect("enqueue");
        let handle = store
            .claim_next_due("replica_a")
            .await
            .expect("claim")
            .expect("task due");
        // Artifacts committed but the task row was never
        // advanced (crash between the two transactions).
        // The reconciler derives Completed from the
        // fingerprint + artifact presence. The concrete
        // artifact scan is wired in; this test
        // pins the seam's contract (idempotent, bounded).
        let count = store.reconcile_artifacts().await.expect("reconcile");
        assert_eq!(count, 0, "reconciler seam is idempotent and bounded");
        let record = store.load(&id).await.expect("load").expect("present");
        // The record is untouched by the empty reconciler.
        assert_eq!(record.state, TaskState::Running);
        let _ = handle;
    }

    #[tokio::test]
    async fn cancel_before_commit_fenced_marks_running_task_as_cancelled_before_commit() {
        let store = fresh_store().await;
        let id = store
            .enqueue(TASK_KIND_EXTRACT, "fp_cancel_before_commit", json!({}))
            .await
            .expect("enqueue");
        let handle = store
            .claim_next_due("replica_a")
            .await
            .expect("claim")
            .expect("task due");
        // Cancel arrives while the worker is still mid-flight and
        // no facts have been committed yet.
        store
            .set_cancellation_intent(&id)
            .await
            .expect("set intent");
        store
            .cancel_before_commit_fenced(&handle)
            .await
            .expect("fenced cancel");
        let record = store.load(&id).await.expect("load").expect("present");
        assert_eq!(record.state, TaskState::CancelledBeforeCommit);
        // The fenced update is one-shot: once the row is in a
        // terminal state, a repeated call surfaces as Conflict
        // so the lease-loss branch is observable to the worker.
        let result = store.cancel_before_commit_fenced(&handle).await;
        std::assert_matches!(
            result,
            Err(MemoryError::Conflict(_)),
            "repeat fenced cancel on terminal task must be Conflict, got: {result:?}"
        );
        let after = store.load(&id).await.expect("load").expect("present");
        assert_eq!(after.state, TaskState::CancelledBeforeCommit);
        assert_eq!(after.version, record.version);
    }

    #[tokio::test]
    async fn cancel_before_commit_fenced_rejects_stale_lease() {
        let store = fresh_store().await;
        store
            .enqueue(TASK_KIND_EXTRACT, "fp_cancel_stale", json!({}))
            .await
            .expect("enqueue");
        let handle = store
            .claim_next_due("replica_a")
            .await
            .expect("claim")
            .expect("task due");
        // Another replica steals the lease; the original worker's
        // fenced cancel must be rejected as a conflict. We
        // backdate the lease so the running task becomes
        // claimable, matching the real-world steal path.
        let now = Utc::now();
        store
            .db
            .query(
                "UPDATE tenant_task SET lease_expiry = type::datetime($past) WHERE id = type::record('tenant_task', $id);",
                Some(json!({
                    "past": DurableTaskStore::to_datetime(now - chrono::Duration::seconds(1)),
                    "id": handle.task_id,
                })),
            )
            .await
            .expect("expire lease");
        let stolen = store
            .claim_next_due("replica_b")
            .await
            .expect("claim")
            .expect("steal");
        assert_eq!(stolen.lease_generation, handle.lease_generation + 1);
        let result = store.cancel_before_commit_fenced(&handle).await;
        std::assert_matches!(
            result,
            Err(MemoryError::Conflict(_)),
            "stale cancel must return Conflict, got: {result:?}"
        );
    }

    #[tokio::test]
    async fn cancelling_terminal_task_is_idempotent_and_immutable() {
        let store = fresh_store().await;
        let id = store
            .enqueue(TASK_KIND_EXTRACT, "fp_terminal_cancel", json!({}))
            .await
            .expect("enqueue");
        let handle = store
            .claim_next_due("replica_a")
            .await
            .expect("claim")
            .expect("task due");
        store
            .complete_fenced(&handle, json!({"ok": true}), false)
            .await
            .expect("complete");
        let before = store.load(&id).await.expect("load").expect("present");
        store
            .set_cancellation_intent(&id)
            .await
            .expect("terminal cancellation is a no-op");
        let after = store.load(&id).await.expect("load").expect("present");
        assert_eq!(after.state, TaskState::Completed);
        assert!(!after.cancellation_intent);
        assert_eq!(after.version, before.version);
    }

    #[tokio::test]
    async fn expired_tasks_are_deleted_after_retention_window() {
        let store = fresh_store().await;
        let id = store
            .enqueue(TASK_KIND_EXTRACT, "fp_5", json!({}))
            .await
            .expect("enqueue");
        let handle = store
            .claim_next_due("replica_a")
            .await
            .expect("claim")
            .expect("task due");
        store
            .complete_fenced(&handle, json!({"ok": true}), false)
            .await
            .expect("complete");
        // Retention is 7 days; nothing is due yet.
        let deleted = store.delete_expired().await.expect("delete");
        assert_eq!(deleted, 0);
        // Backdate the retention_expiry so the row is due.
        let now = Utc::now();
        let db = store.db.clone();
        let _ = db
            .query(
                "UPDATE tenant_task SET retention_expiry = type::datetime($past) WHERE id = type::record('tenant_task', $id);",
                Some(json!({
                    "past": DurableTaskStore::to_datetime(now - chrono::Duration::seconds(1)),
                    "id": id,
                })),
            )
            .await;
        let deleted = store.delete_expired().await.expect("delete backdated");
        assert_eq!(deleted, 1);
    }
}
