//! Internal admission for a batch of source observations.
use crate::error::MemoryError;
use crate::memory::episode_store::{AgentItemOutcome, ItemRejection};

#[derive(Debug, serde::Serialize)]
pub struct RememberItem {
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub based_on: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub observed_at: Option<String>,
}

pub(crate) struct ValidatedObservation<'a> {
    pub content: &'a str,
    pub observed_at: Option<chrono::DateTime<chrono::Utc>>,
    pub references: &'a [String],
}

impl RememberItem {
    pub(crate) fn validate(
        &self,
        visible: &std::collections::HashSet<String>,
    ) -> Result<ValidatedObservation<'_>, ItemRejection> {
        if self.content.trim().is_empty()
            || crate::models::contains_credential_material(&self.content)
        {
            return Err(ItemRejection {
                code: "invalid_content".into(),
                message: "Observation content cannot be accepted".into(),
                field: Some("content".into()),
            });
        }
        let observed_at = self
            .observed_at
            .as_deref()
            .map(|value| {
                crate::shared::temporal::parse_iso(value).ok_or_else(|| ItemRejection {
                    code: "invalid_timestamp".into(),
                    message: "Supply a valid observation time.".into(),
                    field: Some("observed_at".into()),
                })
            })
            .transpose()?;
        let references = self.based_on.as_deref().unwrap_or_default();
        if references.iter().any(|id| !visible.contains(id)) {
            return Err(ItemRejection {
                code: "reference_unavailable".into(),
                message: "Use accessible evidence already stored in memory".into(),
                field: Some("based_on".into()),
            });
        }
        Ok(ValidatedObservation {
            content: &self.content,
            observed_at,
            references,
        })
    }
}

impl From<&str> for RememberItem {
    fn from(content: &str) -> Self {
        Self {
            content: content.to_owned(),
            based_on: None,
            observed_at: None,
        }
    }
}

#[derive(Debug)]
pub struct RememberBatch {
    pub items: Vec<RememberItem>,
    pub idempotency_key: Option<String>,
}

/// A trusted adapter checks the current write grant and the original binding.
/// A changed owner or namespace must invalidate the operation.
#[async_trait::async_trait]
pub trait RememberAuthority: Send + Sync {
    fn owner(&self) -> &str;
    /// None means no read grant. An empty set permits only untagged sources.
    fn reference_tags(&self) -> Option<&[String]> {
        None
    }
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
