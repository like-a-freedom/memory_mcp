//! Candidate catalog. Selection is immutable for the life of the artifact.
use super::{CallToolResult, ErrorData, MemoryMcp, Parameters, RecallParams};
use crate::MemoryError;
use crate::memory::api::{
    BatchPosition, IdentityAssertion, PolicyTagVisibility, RememberAuthority, RememberBatch,
    RememberItem, RetractAuthority, RetractOutcome, SubmittedBatch, remember_batch, retract,
};
use crate::memory::episode_store::{AgentItemOutcome, EpisodeStoreClient, ItemRejection};
use rmcp::{handler::server::common::schema_for_type, tool, tool_router};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct Withdrawal {
    ids: Vec<String>,
    reason: String,
}

#[derive(serde::Serialize)]
#[serde(untagged)]
enum Position {
    Observation(Box<RememberItem>),
    Malformed(Value),
}

impl Position {
    fn decode(value: Value) -> Self {
        if value
            .as_object()
            .is_some_and(|fields| !fields.values().any(Value::is_null))
            && let Ok(item) = RememberItem::deserialize(&value)
        {
            return Self::Observation(Box::new(item));
        }
        Self::Malformed(value)
    }
}

impl BatchPosition for Position {
    fn observation(&self) -> Result<&RememberItem, ItemRejection> {
        match self {
            Self::Observation(item) => Ok(item),
            Self::Malformed(value) => {
                let field = if !value["content"].is_string() {
                    Some("content")
                } else if value
                    .get("identity")
                    .is_some_and(|v| IdentityAssertion::deserialize(v).is_err())
                {
                    Some("identity")
                } else {
                    [
                        "observed_at",
                        "valid_from",
                        "corrects",
                        "interpretation",
                        "source_ref",
                        "origin",
                    ]
                    .into_iter()
                    .find(|f| value.get(*f).is_some_and(|v| !v.is_string()))
                };
                Err(ItemRejection {
                    code: "invalid_item".into(),
                    field: field.map(str::to_owned),
                    message: "Supply an observation matching the item schema. Omit unknown values."
                        .into(),
                })
            }
        }
    }
}

impl MemoryMcp {
    pub(super) fn candidate() -> bool {
        cfg!(feature = "test-fixtures")
            && option_env!("MEMORY_MCP_AGENT_CATALOG") == Some("candidate")
    }

    #[cfg(feature = "streamable-http")]
    pub(crate) fn with_memory_actor(mut self, actor: String) -> Self {
        self.memory_actor = Some(actor);
        self
    }

    fn permitted(&self, tool: &str) -> bool {
        if !self.tool_router.has_route(tool) {
            return false;
        }
        #[cfg(feature = "streamable-http")]
        if self.tenant_id.is_some() || self.subscription_principal.is_some() {
            return self.subscription_principal.as_ref().is_some_and(|p| {
                Some(&p.account().tenant_id) == self.tenant_id.as_ref()
                    && self.memory_actor.is_some()
                    && crate::mcp::access::tool_scope(tool).is_some_and(|scope| p.permits(scope))
            });
        }
        true
    }

    async fn require(&self, tool: &str) -> Result<(), MemoryError> {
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

fn failure(error: MemoryError) -> CallToolResult {
    let (code, message, retryable) = match error {
        MemoryError::Conflict(_) => (
            "idempotency_conflict",
            "Use the original request or a fresh key.",
            false,
        ),
        MemoryError::Validation(ref v)
            if v == "cursor_invalidated" || v == "snapshot_invalidated" =>
        {
            (
                v.as_str(),
                "Repeat the original selection without the handle.",
                false,
            )
        }
        MemoryError::Validation(_) => (
            "invalid_arguments",
            "Check required fields and limits.",
            false,
        ),
        MemoryError::Auth(_) => ("forbidden", "Operation unavailable.", false),
        _ => ("unavailable", "Operation could not be confirmed.", false),
    };
    CallToolResult::structured_error(json!({"code":code,"message":message,"retryable":retryable}))
}

#[tool_router(router=agent_router,vis="pub(super)")]
impl MemoryMcp {
    #[tool(description="Store a batch of observations. Use a stable idempotency_key for safe retries.",input_schema=schema_for_type::<RememberBatch>(),annotations(read_only_hint=false,destructive_hint=false,idempotent_hint=false))]
    async fn remember(
        &self,
        Parameters(raw): Parameters<Value>,
    ) -> Result<CallToolResult, ErrorData> {
        #[cfg(feature = "streamable-http")]
        let limit = self.task_sync_max_bytes;
        #[cfg(not(feature = "streamable-http"))]
        let limit = 1024 * 1024;
        if raw.to_string().len() > limit || raw.get("idempotency_key").is_some_and(Value::is_null) {
            return Ok(failure(MemoryError::Validation("invalid envelope".into())));
        }
        let Ok(batch) = serde_json::from_value::<SubmittedBatch<Value>>(raw) else {
            return Ok(failure(MemoryError::Validation("invalid batch".into())));
        };
        if batch.items.len() > 64
            || batch
                .items
                .iter()
                .any(|i| i["content"].as_str().is_some_and(|c| c.len() > 256 * 1024))
        {
            return Ok(failure(MemoryError::Validation("request too large".into())));
        }
        let batch = SubmittedBatch {
            items: batch.items.into_iter().map(Position::decode).collect(),
            idempotency_key: batch.idempotency_key,
        };
        let outcomes = match remember_batch(self.service.as_ref(), self, &batch).await {
            Ok(items) => items,
            Err(e) => return Ok(failure(e)),
        };
        let results = outcomes
            .into_iter()
            .enumerate()
            .map(|(index, outcome)| match outcome {
                AgentItemOutcome::Stored(id) => json!({"index":index,"status":"stored","id":id}),
                AgentItemOutcome::StoredWithWarning { source_id, warning } => {
                    json!({"index":index,"status":"stored","id":source_id,"warning":warning})
                }
                AgentItemOutcome::Rejected(r) => {
                    let mut error = json!({"code":r.code,"message":r.message,"retryable":false});
                    if let Some(field) = r.field {
                        error["field"] = json!(field)
                    }
                    json!({"index":index,"status":"rejected","error":error})
                }
            })
            .collect::<Vec<_>>();
        Ok(CallToolResult::structured(json!({"results":results})))
    }

    #[tool(description="Read evidence using query, ids, or cursor alone. Reuse snapshot to pin a refined selection.",input_schema=schema_for_type::<RecallParams>(),annotations(read_only_hint=true,destructive_hint=false))]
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

    #[tool(description="Withdraw specific source or claim IDs with a reason. Preserves audit history.",input_schema=schema_for_type::<Withdrawal>(),annotations(read_only_hint=false,destructive_hint=true,idempotent_hint=true))]
    async fn retract(
        &self,
        Parameters(raw): Parameters<Value>,
    ) -> Result<CallToolResult, ErrorData> {
        let Ok(args) = serde_json::from_value::<Withdrawal>(raw) else {
            return Ok(failure(MemoryError::Validation(
                "invalid withdrawal".into(),
            )));
        };
        if args.ids.len() > 64 {
            return Ok(failure(MemoryError::Validation("too many ids".into())));
        }
        let outcomes = match retract(
            &EpisodeStoreClient::from(self.service.as_ref()),
            self,
            &args.ids,
            &args.reason,
        )
        .await
        {
            Ok(items) => items,
            Err(e) => return Ok(failure(e)),
        };
        let results = args
            .ids
            .into_iter()
            .zip(outcomes)
            .map(|(id, outcome)| {
                let status = match outcome {
                    RetractOutcome::Retracted => "retracted",
                    RetractOutcome::AlreadyRetracted => "already_retracted",
                    RetractOutcome::Unavailable => "unavailable",
                };
                json!({"id":id,"status":status})
            })
            .collect::<Vec<_>>();
        Ok(CallToolResult::structured(json!({"results":results})))
    }
}
