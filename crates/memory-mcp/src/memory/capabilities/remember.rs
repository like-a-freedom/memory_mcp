//! Internal admission for an already authorized, content-only batch.
use crate::error::MemoryError;
use crate::memory::episode_store::AgentItemOutcome;

#[derive(Debug)]
pub struct RememberBatch {
    pub items: Vec<String>,
    pub idempotency_key: Option<String>,
}

/// A trusted adapter checks the current write grant and the original binding.
/// A changed owner or namespace must invalidate the operation.
#[async_trait::async_trait]
pub trait RememberAuthority: Send + Sync {
    fn owner(&self) -> &str;
    async fn authorize(&self) -> Result<(), MemoryError>;
}

#[async_trait::async_trait]
pub trait BatchWriter: Send + Sync {
    async fn write_batch(
        &self,
        authority: &dyn RememberAuthority,
        command: &RememberBatch,
    ) -> Result<Vec<AgentItemOutcome>, MemoryError>;
}

/// The stable owner comes from the authenticated binding, never from tool input.
pub async fn remember_batch(
    writer: &(impl BatchWriter + ?Sized),
    authority: &dyn RememberAuthority,
    command: &RememberBatch,
) -> Result<Vec<AgentItemOutcome>, MemoryError> {
    if authority.owner().trim().is_empty()
        || command.items.is_empty()
        || command
            .idempotency_key
            .as_deref()
            .is_some_and(|key| key.trim().is_empty())
    {
        return Err(MemoryError::Validation(
            "remember requires an owner, items and a nonblank key if supplied".into(),
        ));
    }
    authority.authorize().await?;
    let outcome = writer.write_batch(authority, command).await;
    // Even an idempotency conflict reveals a prior request.
    authority.authorize().await?;
    outcome
}
