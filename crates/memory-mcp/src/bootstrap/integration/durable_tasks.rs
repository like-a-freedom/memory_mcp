use std::sync::Arc;

use crate::MemoryError;
use crate::http::tasks::state::{TASK_KIND_EXTRACT, TASK_KIND_REMEMBER, TaskState, TaskStore};
use crate::provisioning::api::{DurableTaskPort, TaskView};

pub(crate) struct DurableTaskAdapter {
    store: Arc<dyn TaskStore>,
    owner: String,
    grant: Option<crate::http::principal::auth::GrantBinding>,
}

impl DurableTaskAdapter {
    pub(crate) fn new(store: Arc<dyn TaskStore>, owner: String) -> Self {
        Self {
            store,
            owner,
            grant: None,
        }
    }

    pub(crate) fn for_remember(
        mut self,
        principal: &crate::http::principal::AuthenticatedPrincipal,
    ) -> Self {
        self.grant = Some(principal.into());
        self
    }

    fn kind(&self) -> &'static str {
        if self.grant.is_some() {
            TASK_KIND_REMEMBER
        } else {
            TASK_KIND_EXTRACT
        }
    }

    fn owns(&self, record: &crate::http::tasks::state::TenantTaskRecord) -> bool {
        let terminal = crate::http::tasks::state::is_terminal(record.state);
        // Only retained terminal results cross the catalog transition.
        let retained_extract = terminal && record.kind == TASK_KIND_EXTRACT;
        let bound = match &self.grant {
            Some(grant) => {
                record.kind == TASK_KIND_REMEMBER && grant.matches_task(&record.params["grant"])
            }
            None => record.kind == TASK_KIND_EXTRACT,
        };
        (bound || retained_extract)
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
        let mut envelope = serde_json::json!({"owner":self.owner,"arguments":params});
        let scoped = if let Some(grant) = &self.grant {
            envelope["grant"] = serde_json::json!(grant);
            format!("{}:{}:{fingerprint}", self.owner, grant.task_scope())
        } else {
            format!("{}:{fingerprint}", self.owner)
        };
        self.store.enqueue(self.kind(), &scoped, envelope).await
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
                result: if record.kind == TASK_KIND_REMEMBER {
                    record
                        .result
                        .map(|result| serde_json::json!({"mcp_remember_v1":result}))
                } else {
                    record.result
                },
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
