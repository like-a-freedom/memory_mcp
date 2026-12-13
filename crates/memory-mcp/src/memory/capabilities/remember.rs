//! Internal admission for an already authorized, content-only batch.
use crate::error::MemoryError;
use crate::memory::episode_store::AgentItemOutcome;

#[derive(Debug)]
pub struct RememberBatch {
    pub items: Vec<String>,
    pub idempotency_key: Option<String>,
}

#[async_trait::async_trait]
pub trait BatchWriter: Send + Sync {
    async fn write_batch(
        &self,
        owner: &str,
        command: &RememberBatch,
    ) -> Result<Vec<AgentItemOutcome>, MemoryError>;
}

/// The stable owner comes from the authenticated binding, never from tool input.
pub async fn remember_batch(
    writer: &(impl BatchWriter + ?Sized),
    owner: &str,
    command: &RememberBatch,
) -> Result<Vec<AgentItemOutcome>, MemoryError> {
    if owner.trim().is_empty()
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
    writer.write_batch(owner, command).await
}
