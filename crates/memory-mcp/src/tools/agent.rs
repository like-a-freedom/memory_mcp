//! Shared agent envelopes and receipt mapping for CLI and MCP.
use super::params::{Position, RetractParams};
use crate::MemoryError;
use crate::memory::api::{
    RememberAuthority, RetractAuthority, SubmittedBatch, WithdrawalStore, remember_batch, retract,
};
use serde_json::Value;

pub(crate) const MAX_ARGUMENT_BYTES: usize = 8 * 1024 * 1024;

#[derive(serde::Serialize, schemars::JsonSchema)]
#[serde(untagged)]
#[schemars(extend("type"="object"))]
pub(crate) enum AgentOutput<T> {
    Success(T),
    Failure(AgentError),
}

#[derive(serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct AgentError {
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    pub retryable: bool,
}

impl AgentError {
    fn refusal(code: &str, message: &str, field: Option<&str>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            field: field.map(str::to_owned),
            retryable: false,
        }
    }

    pub fn invalid(field: &str, message: &str) -> Self {
        Self::refusal("invalid_arguments", message, Some(field))
    }
}

#[derive(serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Receipts<T> {
    pub results: Vec<T>,
}

#[derive(serde::Serialize, schemars::JsonSchema)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum WriteReceipt {
    Unfinished {
        index: usize,
    },
    Stored {
        index: usize,
        id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        warning: Option<&'static str>,
    },
    Rejected {
        index: usize,
        error: AgentError,
    },
}

impl WriteReceipt {
    pub fn from_outcome(
        (index, outcome): (usize, crate::memory::episode_store::AgentItemOutcome),
    ) -> Self {
        use crate::memory::episode_store::AgentItemOutcome;
        match outcome {
            AgentItemOutcome::Unfinished => Self::Unfinished { index },
            AgentItemOutcome::Stored(id) => Self::Stored {
                index,
                id,
                warning: None,
            },
            AgentItemOutcome::StoredWithWarning { source_id, warning } => Self::Stored {
                index,
                id: source_id,
                warning: Some(warning),
            },
            AgentItemOutcome::Rejected(r) => Self::Rejected {
                index,
                error: AgentError {
                    code: r.code,
                    message: r.message,
                    field: r.field,
                    retryable: false,
                },
            },
        }
    }
}

#[derive(serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct WithdrawalReceipt {
    pub id: String,
    pub status: crate::memory::api::RetractOutcome,
}
impl From<MemoryError> for AgentError {
    fn from(error: MemoryError) -> Self {
        let (code, message, field) = match &error {
            MemoryError::DatabaseTimeout => (
                "database_timeout",
                "Database deadline exceeded. Do not retry the same request automatically.",
                None,
            ),
            MemoryError::RateLimited => {
                return Self {
                    code: error.code().into(),
                    message: "Wait before retrying the same request. Reuse the original idempotency key if supplied.".into(),
                    field: None,
                    retryable: true,
                };
            }
            error if crate::memory::api::is_retry_conflict(error) => (
                "idempotency_conflict",
                "The key is bound to the original request. Resend it unchanged or use a fresh key.",
                Some("idempotency_key"),
            ),
            MemoryError::Validation(reason) if reason == "cursor_invalidated" => (
                "cursor_invalidated",
                "Repeat the original selection without the cursor.",
                Some("cursor"),
            ),
            MemoryError::Validation(reason) if reason == "snapshot_invalidated" => (
                "snapshot_invalidated",
                "Repeat the selection without the snapshot.",
                Some("snapshot"),
            ),
            MemoryError::Validation(reason) if reason == "identity_search_limit" => (
                "identity_search_limit",
                "Too many separate name matches. Narrow the query or time window.",
                None,
            ),
            MemoryError::Validation(_) => (
                "invalid_arguments",
                "Check required fields and limits.",
                None,
            ),
            MemoryError::Auth(_) => ("forbidden", "Operation unavailable.", None),
            _ => ("unavailable", "Operation could not be confirmed.", None),
        };
        AgentError::refusal(code, message, field)
    }
}
pub(crate) async fn remember(
    writer: &impl crate::memory::api::BatchWriter,
    actor: &dyn RememberAuthority,
    batch: &SubmittedBatch<Position>,
) -> Result<Receipts<WriteReceipt>, MemoryError> {
    let outcomes = remember_batch(writer, actor, batch).await?;
    let results = outcomes
        .into_iter()
        .enumerate()
        .map(WriteReceipt::from_outcome)
        .collect();
    Ok(Receipts { results })
}

pub(crate) async fn withdraw(
    store: &impl WithdrawalStore,
    actor: &impl RetractAuthority,
    raw: Value,
) -> Result<Receipts<WithdrawalReceipt>, AgentError> {
    let args: RetractParams = serde_json::from_value(raw)
        .map_err(|_| MemoryError::Validation("invalid withdrawal".into()))?;
    if args.ids.is_empty() || !crate::memory::api::bounded_ids(&args.ids) {
        return Err(AgentError::invalid(
            "ids",
            "Supply 1 to 64 nonblank IDs of at most 128 bytes each.",
        ));
    }
    if !crate::memory::api::valid_withdrawal_reason(&args.reason) {
        return Err(AgentError::invalid(
            "reason",
            "Supply a nonblank reason of at most 4096 bytes.",
        ));
    }
    let outcomes = retract(store, actor, &args.ids, &args.reason).await?;
    let results = args
        .ids
        .into_iter()
        .zip(outcomes)
        .map(|(id, status)| WithdrawalReceipt { id, status })
        .collect();
    Ok(Receipts { results })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn database_timeout_is_distinct_and_does_not_authorize_replay() {
        let error = AgentError::from(MemoryError::DatabaseTimeout);
        assert_eq!(error.code, "database_timeout");
        assert!(!error.retryable);
    }
}
