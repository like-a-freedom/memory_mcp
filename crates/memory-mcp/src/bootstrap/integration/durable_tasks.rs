use std::sync::Arc;

use crate::MemoryError;
use crate::http::tasks::state::{TASK_KIND_EXTRACT, TaskState, TaskStore};
use crate::provisioning::api::{DurableTaskPort, TaskView};

pub(crate) struct DurableTaskAdapter {
    store: Arc<dyn TaskStore>,
    owner: String,
}

impl DurableTaskAdapter {
    pub(crate) fn new(store: Arc<dyn TaskStore>, owner: String) -> Self {
        Self { store, owner }
    }

    fn owns(&self, record: &crate::http::tasks::state::TenantTaskRecord) -> bool {
        record.kind == TASK_KIND_EXTRACT
            && record
                .params
                .get("owner")
                .and_then(serde_json::Value::as_str)
                == Some(self.owner.as_str())
    }
}

#[async_trait::async_trait]
impl DurableTaskPort for DurableTaskAdapter {
    async fn enqueue(
        &self,
        fingerprint: String,
        params: serde_json::Value,
    ) -> Result<String, MemoryError> {
        // Every durable task reachable through the MCP surface is an
        // extraction; the operator-triggered reembed arrives on its own
        // control-plane path (Task 4), so the `DurableTaskPort` signature
        // stays unchanged and no MCP-visible behaviour moves.
        self.store
            .enqueue(
                TASK_KIND_EXTRACT,
                &format!("{}:{fingerprint}", self.owner),
                serde_json::json!({"owner":self.owner,"arguments":params}),
            )
            .await
    }

    async fn load(&self, task_id: &str) -> Result<Option<TaskView>, MemoryError> {
        Ok(self
            .store
            .load(task_id)
            .await?
            .filter(|record| self.owns(record))
            .map(|record| TaskView {
                task_id: record.id,
                state: task_state(record.state),
                created_at: record.created_at,
                updated_at: record.updated_at,
                retention_expiry: record.retention_expiry,
                progress: record.progress,
                result: record.result,
                error: record.error,
            }))
    }

    async fn set_cancellation_intent(&self, task_id: &str) -> Result<(), MemoryError> {
        if self
            .store
            .load(task_id)
            .await?
            .is_none_or(|record| !self.owns(&record))
        {
            return Err(MemoryError::NotFound(format!("task {task_id} not found")));
        }
        self.store.set_cancellation_intent(task_id).await
    }
}

fn task_state(state: TaskState) -> crate::provisioning::api::TaskState {
    match state {
        TaskState::Queued => crate::provisioning::api::TaskState::Queued,
        TaskState::Running => crate::provisioning::api::TaskState::Running,
        TaskState::Completed => crate::provisioning::api::TaskState::Completed,
        TaskState::CompletedBeforeCancel => {
            crate::provisioning::api::TaskState::CompletedBeforeCancel
        }
        TaskState::CancelRequested => crate::provisioning::api::TaskState::CancelRequested,
        TaskState::Cancelled => crate::provisioning::api::TaskState::Cancelled,
        TaskState::CancelledBeforeCommit => {
            crate::provisioning::api::TaskState::CancelledBeforeCommit
        }
        TaskState::Failed => crate::provisioning::api::TaskState::Failed,
    }
}
