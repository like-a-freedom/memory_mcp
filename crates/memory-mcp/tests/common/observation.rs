//! Seed an observation through the same admission path as the adapters.
use memory_mcp::MemoryError;
use memory_mcp::memory::api::{BatchWriter, RememberAuthority, RememberBatch, remember_batch};
use memory_mcp::memory::episode_store::AgentItemOutcome;

struct Local;

#[async_trait::async_trait]
impl RememberAuthority for Local {
    fn owner(&self) -> &str {
        "local"
    }
    fn reference_tags(&self) -> Option<&[String]> {
        Some(&[])
    }
    async fn authorize(&self) -> Result<(), MemoryError> {
        Ok(())
    }
}

pub struct StoredObservation {
    pub source_id: String,
}

pub async fn store_observation(
    writer: &impl BatchWriter,
    content: &str,
) -> Result<StoredObservation, MemoryError> {
    store_item(writer, content.into()).await
}

pub async fn store_item(
    writer: &impl BatchWriter,
    item: memory_mcp::memory::api::RememberItem,
) -> Result<StoredObservation, MemoryError> {
    let command = RememberBatch {
        items: vec![item],
        idempotency_key: None,
    };
    let outcomes = remember_batch(writer, &Local, &command).await?;
    match outcomes.as_slice() {
        [AgentItemOutcome::Stored(id)] => Ok(StoredObservation {
            source_id: id.clone(),
        }),
        [AgentItemOutcome::Rejected(error)] => Err(MemoryError::Validation(error.message.clone())),
        _ => panic!("expected a terminal observation receipt: {outcomes:?}"),
    }
}
