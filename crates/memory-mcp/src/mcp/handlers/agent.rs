//! Agent catalog and per-connection authorization.
use super::{CallToolResult, ErrorData, MemoryMcp, Parameters, RecallParams};
use crate::MemoryError;
use crate::logging::recall::RecallStage;
use crate::memory::api::{PolicyTagVisibility, RememberAuthority, RememberBatch, RetractAuthority};
use crate::memory::episode_store::EpisodeStoreClient;
use crate::tools::agent::{
    self, AgentError, AgentOutput, Receipts, WithdrawalReceipt, WriteReceipt,
};
use rmcp::handler::server::common::schema_for_output;
use rmcp::{handler::server::common::schema_for_type, tool, tool_router};
use serde_json::Value;

use crate::memory::api::SubmittedBatch;
use crate::tools::params::{Position, RetractParams, parse_remember};
use rmcp::model::{CallToolResponse, CreateTaskResult};
use rmcp::task_manager::{TaskContext, TaskOptions};

fn invalid(field: &str, message: &str) -> CallToolResult {
    response::<()>(Err(AgentError::invalid(field, message)))
}

impl MemoryMcp {
    pub(super) fn remember_tasks(&self) -> bool {
        if !self.permitted("remember") {
            return false;
        }
        #[cfg(feature = "streamable-http")]
        if self.tenant.is_some() {
            return self.durable_tasks.is_some();
        }
        !self.modern_protocol_only
    }

    fn sync_limit(&self) -> usize {
        #[cfg(feature = "streamable-http")]
        {
            self.task_sync_max_bytes
        }
        #[cfg(not(feature = "streamable-http"))]
        {
            1024 * 1024
        }
    }

    pub(super) async fn negotiated_remember(
        &self,
        raw: Value,
        client_supports_tasks: bool,
    ) -> Result<CallToolResponse, ErrorData> {
        let (batch, encoded) =
            match parse_remember(raw, self.sync_limit().max(agent::MAX_ARGUMENT_BYTES)) {
                Ok(parsed) => parsed,
                Err((field, message)) => return Ok(invalid(field, message).into()),
            };
        if encoded.len() <= self.sync_limit() {
            return Ok(execute_remember(self.service.as_ref(), self, &batch)
                .await
                .into());
        }
        if !client_supports_tasks {
            return Err(ErrorData::missing_required_client_capability(
                rmcp::model::ClientCapabilities::builder()
                    .enable_tasks()
                    .build(),
            ));
        }
        #[cfg(feature = "streamable-http")]
        if let Some(store) = self.durable_tasks.as_deref() {
            if let Err(error) = self.require("remember").await {
                return Ok(failure(error).into());
            }
            let args = Value::String(encoded);
            let fingerprint = if batch.idempotency_key.is_some() {
                super::durable_task_fingerprint("remember", &args)
            } else {
                format!("remember:{}", uuid::Uuid::new_v4())
            };
            // Keep malformed positions, explicit nulls and numeric types intact.
            return super::enqueue_durable(store, fingerprint, args).await;
        }
        let server = self.clone();
        let task = self.tasks.spawn(TaskOptions::new(), move |context| {
            Box::pin(async move {
                let actor = LocalTask {
                    server: &server,
                    context: &context,
                };
                Ok(execute_remember(server.service.as_ref(), &actor, &batch).await)
            })
        });
        Ok(CallToolResponse::Task(CreateTaskResult::new(task)))
    }

    pub(super) async fn authorize_task(&self) -> Result<(), rmcp::ErrorData> {
        if !self.remember_tasks() || self.require("remember").await.is_err() {
            return Err(rmcp::ErrorData::invalid_request(
                "Operation unavailable",
                None,
            ));
        }
        Ok(())
    }

    pub(super) async fn skill_catalog(
        &self,
    ) -> Result<crate::mcp::skills::Catalog, rmcp::ErrorData> {
        use crate::mcp::skills::Catalog;
        self.require("recall")
            .await
            .map_err(crate::mcp::mcp_error)?;
        Ok(Catalog::for_grants(|tool| self.permitted(tool)))
    }

    pub(super) fn permitted(&self, tool: &str) -> bool {
        let routed = self.tool_router.has_route(tool);
        #[cfg(feature = "streamable-http")]
        if self.tenant.is_some() {
            return routed
                && self
                    .request
                    .as_ref()
                    .is_some_and(|access| access.permits(tool));
        }
        routed
    }

    pub(super) async fn require(&self, tool: &str) -> Result<(), MemoryError> {
        if self.permitted(tool) {
            #[cfg(feature = "streamable-http")]
            if let Some(access) = &self.request
                && !access.is_current().await
            {
                return Err(MemoryError::Auth("Credential unavailable".into()));
            }
            return Ok(());
        }
        Err(MemoryError::Auth("Operation unavailable".into()))
    }
}

async fn execute_remember(
    writer: &impl crate::memory::api::BatchWriter,
    actor: &dyn RememberAuthority,
    batch: &SubmittedBatch<Position>,
) -> CallToolResult {
    let outcome = agent::remember(writer, actor, batch).await;
    if let Ok(receipts) = &outcome {
        tracing::info!(
            op = "knowledge.remember",
            positions = receipts.results.len()
        );
    }
    remember_response(outcome)
}

pub(crate) fn remember_response(
    outcome: Result<Receipts<WriteReceipt>, MemoryError>,
) -> CallToolResult {
    response(outcome.map_err(AgentError::from))
}

struct LocalTask<'a> {
    server: &'a MemoryMcp,
    context: &'a TaskContext,
}

#[async_trait::async_trait]
impl RememberAuthority for LocalTask<'_> {
    fn owner(&self) -> &str {
        self.server.owner()
    }
    fn reference_tags(&self) -> Option<&[String]> {
        self.server.reference_tags()
    }
    fn task_id(&self) -> Option<&str> {
        Some(self.context.task_id())
    }
    fn cancellation_requested(&self) -> bool {
        self.context.is_cancel_requested()
    }
    async fn authorize(&self) -> Result<(), MemoryError> {
        self.server.authorize().await
    }
}

#[async_trait::async_trait]
impl RememberAuthority for MemoryMcp {
    fn owner(&self) -> &str {
        #[cfg(feature = "streamable-http")]
        if let Some(access) = &self.request {
            return &access.owner;
        }
        "local"
    }
    fn reference_tags(&self) -> Option<&[String]> {
        self.permitted("recall").then_some(&[])
    }
    async fn authorize(&self) -> Result<(), MemoryError> {
        self.require("remember").await
    }
}
#[async_trait::async_trait]
impl RetractAuthority for MemoryMcp {
    async fn withdrawal_tags(&self) -> Result<Vec<String>, MemoryError> {
        self.require("retract").await?;
        Ok(vec![])
    }
}

fn response<T: serde::Serialize>(result: Result<T, AgentError>) -> CallToolResult {
    match result {
        Ok(value) => CallToolResult::structured(serde_json::json!(AgentOutput::Success(value))),
        Err(error) => {
            CallToolResult::structured_error(serde_json::json!(AgentOutput::<()>::Failure(error)))
        }
    }
}

pub(super) fn failure(error: MemoryError) -> CallToolResult {
    response::<()>(Err(error.into()))
}

#[tool_router(router=agent_router,vis="pub(super)")]
impl MemoryMcp {
    #[tool(
        title = "Save observations",
        description = "Store 1–64 literal observations. Check each receipt for rejections and warnings. After a lost reply, retry only with the original idempotency_key and identical input. Use a fresh key after editing. Cite only evidence the observation depends on.",
        input_schema = schema_for_type::<RememberBatch>(),
        output_schema = schema_for_output::<AgentOutput<Receipts<WriteReceipt>>>(),
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn remember(
        &self,
        Parameters(raw): Parameters<Value>,
    ) -> Result<CallToolResult, ErrorData> {
        let batch = match parse_remember(raw, self.sync_limit()) {
            Ok((batch, _)) => batch,
            Err((field, message)) => return Ok(invalid(field, message)),
        };
        Ok(execute_remember(self.service.as_ref(), self, &batch).await)
    }

    #[tool(
        title = "Recall evidence",
        description = "Check prior decisions, preferences, exceptions and corrections before acting. Current state may omit them. Supply hints as one string of clues about one subject. Put required terms or exact codes in query. You can combine both. Verify partial_match leads against the source. Keep the same snapshot and window for follow-ups. A different window can change who an alias identifies. Compare sources with detail=overview, optionally setting page_size. Verify selected ids with detail=full. Send cursor alone to continue.",
        input_schema = schema_for_type::<RecallParams>(),
        output_schema = schema_for_output::<AgentOutput<crate::memory::api::RecallPayload<'static>>>(),
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn recall(
        &self,
        Parameters(raw): Parameters<Value>,
    ) -> Result<CallToolResult, ErrorData> {
        let request = match RecallParams::parse_input(raw) {
            Ok(request) => request,
            Err((field, message)) => return Ok(invalid(field, message)),
        };
        // Snapshot, search, continuation and grant checks share a DB budget.
        // A stalled prerequisite must not trigger a second 30s attempt.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        let result = crate::platform::request_budget::scope(deadline, async {
            RecallStage::GrantCheck
                .measure(self.require("recall"))
                .await?;
            let page = self
                .recall
                .recall_page(self.owner(), &PolicyTagVisibility::new(vec![]), request)
                .await;
            RecallStage::GrantRecheck
                .measure(self.require("recall"))
                .await?;
            crate::mcp::recall_payload(&page?)
        })
        .await;
        Ok(result.map_or_else(failure, CallToolResult::structured))
    }

    #[tool(
        title = "Withdraw evidence",
        description = "Withdraw explicitly authorized sources or claims by ID. Give a reason and check each receipt. Dependent evidence can become unavailable even on older snapshots. History is preserved. Repeating a withdrawal adds no further change.",
        input_schema = schema_for_type::<RetractParams>(),
        output_schema = schema_for_output::<AgentOutput<Receipts<WithdrawalReceipt>>>(),
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn retract(
        &self,
        Parameters(raw): Parameters<Value>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(response(
            agent::withdraw(&EpisodeStoreClient::from(self.service.as_ref()), self, raw).await,
        ))
    }
}
