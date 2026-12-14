//! Candidate catalog. Selection is immutable for the life of the artifact.
use super::{CallToolResult, ErrorData, MemoryMcp, Parameters, RecallParams};
use crate::MemoryError;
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
        if !Self::candidate() || !self.permitted("remember") {
            return false;
        }
        #[cfg(feature = "streamable-http")]
        if self.tenant_id.is_some() || self.durable_tasks.is_some() {
            return self.tenant_id.is_some() && self.durable_tasks.is_some();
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

    pub(crate) fn candidate() -> bool {
        cfg!(feature = "test-fixtures")
            && option_env!("MEMORY_MCP_AGENT_CATALOG") == Some("candidate")
    }

    #[cfg(feature = "streamable-http")]
    pub(crate) fn with_memory_actor(mut self, actor: String) -> Self {
        #[cfg(feature = "mcp-apps")]
        if self.operator_catalog()
            && let Some(store) = &self.durable_app_sessions
        {
            self.durable_app_sessions = Some(std::sync::Arc::new(store.for_operator(&actor)));
        }
        self.memory_actor = Some(actor);
        self
    }

    pub(super) async fn skill_catalog(
        &self,
    ) -> Result<crate::mcp::skills::Catalog, rmcp::ErrorData> {
        use crate::mcp::skills::Catalog;
        if !Self::candidate() {
            return Ok(Catalog::control());
        }
        self.require("recall")
            .await
            .map_err(crate::mcp::mcp_error)?;
        Ok(Catalog::candidate(|tool| self.permitted(tool)))
    }

    pub(super) fn permitted(&self, tool: &str) -> bool {
        let routed = self.tool_router.has_route(tool);
        #[cfg(feature = "streamable-http")]
        if self.tenant_id.is_some() || self.subscription_principal.is_some() {
            return routed
                && self.subscription_principal.as_ref().is_some_and(|p| {
                    Some(&p.account().tenant_id) == self.tenant_id.as_ref()
                        && self.memory_actor.is_some()
                        && crate::mcp::access::tool_scope(tool)
                            .is_some_and(|scope| p.permits(scope))
                });
        }
        routed
    }

    pub(super) async fn require(&self, tool: &str) -> Result<(), MemoryError> {
        if self.permitted(tool) {
            #[cfg(feature = "streamable-http")]
            if let Some(p) = &self.subscription_principal {
                if let Some(auth) = &self.subscription_authenticator
                    && auth.is_current(p).await
                {
                    return Ok(());
                }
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
    remember_response(agent::remember(writer, actor, batch).await)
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
        if let Some(owner) = &self.memory_actor {
            return owner;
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

fn failure(error: MemoryError) -> CallToolResult {
    response::<()>(Err(error.into()))
}

#[tool_router(router=agent_router,vis="pub(super)")]
impl MemoryMcp {
    #[tool(description="Store a batch of observations. Use a stable idempotency_key for safe retries.",input_schema=schema_for_type::<RememberBatch>(),output_schema=schema_for_output::<AgentOutput<Receipts<WriteReceipt>>>(),annotations(read_only_hint=false,destructive_hint=false,idempotent_hint=false))]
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

    #[tool(description="Read evidence using query, ids, or cursor alone. Reuse snapshot to pin a refined selection.",input_schema=schema_for_type::<RecallParams>(),output_schema=schema_for_output::<AgentOutput<crate::memory::api::RecallPayload<'static>>>(),annotations(read_only_hint=true,destructive_hint=false))]
    async fn recall(
        &self,
        Parameters(raw): Parameters<Value>,
    ) -> Result<CallToolResult, ErrorData> {
        let result = async {
            let request = RecallParams::parse(raw)?;
            self.require("recall").await?;
            let page = self
                .recall
                .recall(self.owner(), &PolicyTagVisibility::new(vec![]), request)
                .await;
            self.require("recall").await?;
            crate::mcp::recall_payload(&page?)
        }
        .await;
        Ok(result.map_or_else(failure, CallToolResult::structured))
    }

    #[tool(description="Withdraw specific source or claim IDs with a reason. Preserves audit history.",input_schema=schema_for_type::<RetractParams>(),output_schema=schema_for_output::<AgentOutput<Receipts<WithdrawalReceipt>>>(),annotations(read_only_hint=false,destructive_hint=true,idempotent_hint=true))]
    async fn retract(
        &self,
        Parameters(raw): Parameters<Value>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(response(
            agent::withdraw(&EpisodeStoreClient::from(self.service.as_ref()), self, raw).await,
        ))
    }
}
