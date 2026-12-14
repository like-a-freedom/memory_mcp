use super::{DurableTaskStore, MemoryError, TaskExecutionContext, TaskStore};
use crate::http::principal::auth::GrantBinding;
use crate::http::registry::storage::{AccountStore, ApiKeyStore};
use crate::http::tasks::state::{TaskHandle, TenantTaskRecord};
use crate::http::tasks::{remember_age, remember_terminal};
use crate::memory::api::{RememberAuthority, RememberLease};
use crate::shared::observability::{METRIC_AGENT_ATTEMPTS, METRIC_AGENT_WAIT};
use std::sync::Arc;

struct Authority<'a> {
    owner: &'a str,
    handle: &'a TaskHandle,
    grant: GrantBinding,
    cancelled: bool,
    references: bool,
    accounts: Arc<dyn AccountStore>,
    keys: Arc<dyn ApiKeyStore>,
}

#[async_trait::async_trait]
impl RememberAuthority for Authority<'_> {
    fn owner(&self) -> &str {
        self.owner
    }
    fn reference_tags(&self) -> Option<&[String]> {
        self.references.then_some(&[])
    }
    fn cancellation_requested(&self) -> bool {
        self.cancelled
    }
    fn lease(&self) -> Option<RememberLease<'_>> {
        Some(RememberLease {
            task_id: &self.handle.task_id,
            tenant_id: &self.handle.tenant_id,
            worker: &self.handle.lease_owner,
            generation: self.handle.lease_generation,
            actor: self.owner,
        })
    }
    async fn authorize(&self) -> Result<(), MemoryError> {
        if self
            .grant
            .current(
                self.accounts.as_ref(),
                self.keys.as_ref(),
                &self.handle.tenant_id,
                Some(crate::http::principal::MEMORY_WRITE_SCOPE),
            )
            .await
        {
            Ok(())
        } else {
            Err(MemoryError::Auth("Credential unavailable".into()))
        }
    }
}

pub(super) async fn execute(
    store: &DurableTaskStore,
    handle: &TaskHandle,
    record: &TenantTaskRecord,
    execution: TaskExecutionContext<'_>,
) -> Result<(), MemoryError> {
    let attempt = if handle.lease_generation > 1 {
        "retry"
    } else {
        "initial"
    };
    metrics::counter!(METRIC_AGENT_ATTEMPTS,"attempt"=>attempt).increment(1);
    metrics::histogram!(METRIC_AGENT_WAIT).record(remember_age(record));
    let Some(registry) = execution.registry else {
        return Err(MemoryError::Auth("Grant stores unavailable".into()));
    };
    let params = &record.params;
    let args = params["arguments"]
        .as_str()
        .and_then(|raw| serde_json::from_str(raw).ok());
    let (Some(owner), Ok(grant), Some((batch, _))) = (
        params["owner"].as_str(),
        serde_json::from_value(params["grant"].clone()),
        args.and_then(|args| crate::tools::params::parse_remember(args, usize::MAX).ok()),
    ) else {
        store
            .fail_fenced(
                handle,
                serde_json::json!({"message":"invalid remember task"}),
            )
            .await?;
        remember_terminal(record, "failed");
        return Ok(());
    };
    let accounts = registry.accounts();
    let keys = registry.api_keys();
    let grant: GrantBinding = grant;
    let references=batch.items.iter().any(|item| matches!(item,crate::tools::params::Position::Observation(value) if value.based_on.is_some() || value.corrects.is_some()))
        && grant.current(accounts.as_ref(),keys.as_ref(),&handle.tenant_id,Some(crate::http::principal::MEMORY_READ_SCOPE)).await;
    let mut actor = Authority {
        references,
        cancelled: record.cancellation_intent,
        owner,
        handle,
        grant,
        accounts,
        keys,
    };
    let writer = crate::memory::ingestion::IngestionService::new(
        execution.db,
        execution.namespace.into(),
        crate::logging::StdoutLogger::new(&crate::logging::StdoutLogger::directives_from_env()),
        Arc::new(crate::platform::rate_limiter::RateLimiter::new(100, 100)),
    )
    .with_outbox();
    let mut result = super::run_task_heartbeated(
        Arc::new(store.clone()),
        handle.clone(),
        crate::http::tasks::worker::TASK_LEASE_TTL_SECS,
        tokio_util::sync::CancellationToken::new(),
        async { Ok(crate::tools::agent::remember(&writer, &actor, &batch).await) },
    )
    .await?;
    // Cancellation can race with the item transaction. Replay only the ledger
    // under current authority when the transaction was fenced by that intent.
    if !actor.cancelled
        && result.is_err()
        && store
            .load(&handle.task_id)
            .await?
            .is_some_and(|row| row.cancellation_intent)
    {
        actor.cancelled = true;
        result = crate::tools::agent::remember(&writer, &actor, &batch).await;
    }
    if let Err(error) = &result
        && !crate::memory::api::is_retry_conflict(error)
    {
        store
            .fail_fenced(
                handle,
                serde_json::json!({"message":"remember unavailable"}),
            )
            .await?;
        remember_terminal(record, "failed");
        return Ok(());
    }
    let response = crate::mcp::handlers::remember_response(result);
    let value =
        serde_json::to_value(&response).map_err(|error| MemoryError::Storage(error.to_string()))?;
    store
        .complete_fenced(handle, value, actor.cancelled)
        .await?;
    remember_terminal(
        record,
        if actor.cancelled {
            "completed_before_cancel"
        } else if response.is_error == Some(true) {
            "rejected"
        } else {
            "completed"
        },
    );
    if let Some(body) = response.structured_content.as_ref() {
        crate::mcp::handlers::telemetry::record_receipts(body, "remember");
    }
    Ok(())
}
