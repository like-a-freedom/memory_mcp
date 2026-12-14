use rmcp::{
    ErrorData,
    model::{CallToolResponse, CreateTaskResult},
};
use sha2::{Digest, Sha256};

pub(super) async fn enqueue_durable(
    store: &dyn crate::provisioning::api::DurableTaskPort,
    fingerprint: String,
    params: serde_json::Value,
) -> Result<CallToolResponse, ErrorData> {
    use crate::provisioning::api::{EnqueueTaskCommand, enqueue_task, task_view};
    let id = enqueue_task(
        store,
        EnqueueTaskCommand {
            fingerprint,
            params,
        },
    )
    .await
    .map_err(|_| ErrorData::internal_error("failed to enqueue task", None))?;
    let record = task_view(store, &id)
        .await
        .ok()
        .flatten()
        .ok_or_else(|| ErrorData::internal_error("enqueued task unavailable", None))?;
    Ok(CallToolResponse::Task(CreateTaskResult::new(
        durable_task_descriptor(&record),
    )))
}

pub(super) fn durable_task_fingerprint(tool_name: &str, params: &serde_json::Value) -> String {
    let mut hasher = Sha256::new();
    hasher.update(tool_name.as_bytes());
    hasher.update([0]);
    hasher.update(serde_json::to_vec(params).unwrap_or_default());
    format!("{tool_name}:{}", hex::encode(hasher.finalize()))
}

pub(super) fn durable_task_descriptor(
    record: &crate::provisioning::api::TaskView,
) -> rmcp::model::Task {
    let status = match record.status() {
        "completed" => rmcp::model::TaskStatus::Completed,
        "failed" => rmcp::model::TaskStatus::Failed,
        "cancelled" => rmcp::model::TaskStatus::Cancelled,
        _ => rmcp::model::TaskStatus::Working,
    };
    rmcp::model::Task::new(
        record.task_id.clone(),
        status,
        record.created_at.to_rfc3339(),
        record.updated_at.to_rfc3339(),
    )
    .with_ttl_ms(
        u64::try_from((record.retention_expiry - record.created_at).num_milliseconds())
            .unwrap_or(0),
    )
}
