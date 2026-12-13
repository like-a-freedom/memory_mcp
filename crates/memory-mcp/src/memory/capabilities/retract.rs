//! Ordered, independently authorized withdrawals.
use crate::error::MemoryError;

#[derive(Debug, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RetractOutcome {
    Retracted,
    AlreadyRetracted,
    Unavailable,
}

#[async_trait::async_trait]
pub trait RetractAuthority: Sync {
    /// Require the withdrawal grant and return its current visibility scope.
    async fn withdrawal_tags(&self) -> Result<Vec<String>, MemoryError>;
}

#[async_trait::async_trait]
pub trait WithdrawalStore: Sync {
    async fn withdraw(
        &self,
        id: &str,
        reason: &str,
        tags: &[String],
    ) -> Result<RetractOutcome, MemoryError>;
}

pub async fn retract(
    store: &impl WithdrawalStore,
    authority: &impl RetractAuthority,
    ids: &[String],
    reason: &str,
) -> Result<Vec<RetractOutcome>, MemoryError> {
    if ids.is_empty()
        || !crate::memory::api::bounded_ids(ids)
        || !crate::memory::api::valid_withdrawal_reason(reason)
    {
        return Err(MemoryError::Validation(
            "retract requires bounded ids and a nonblank reason of at most 4096 bytes".into(),
        ));
    }
    let mut results = Vec::with_capacity(ids.len());
    for id in ids {
        let tags = authority.withdrawal_tags().await?;
        let result = store.withdraw(id, reason, &tags).await?;
        if authority.withdrawal_tags().await? != tags {
            return Err(MemoryError::Unavailable("withdrawal scope changed".into()));
        }
        results.push(result);
    }
    Ok(results)
}
