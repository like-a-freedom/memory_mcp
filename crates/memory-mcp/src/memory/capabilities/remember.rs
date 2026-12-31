//! Internal admission for a batch of source observations.
use crate::error::MemoryError;
use crate::memory::episode_store::{AgentItemOutcome, ItemRejection};

pub use crate::knowledge::entity_resolution::IdentityAssertion;

// Attribution repeats intact on every page, unlike the source body.
// Reserve the remaining half for reference IDs and the page envelope.
const MAX_ATTRIBUTION_FIELD: usize = 8192;

const INVALID_TIMESTAMP_MESSAGE: &str = "Use an RFC 3339 instant with offset, for example 2026-12-24T09:00:00Z; a calendar date alone is rejected.";

const DECLARED_ORIGINS: [&str; 4] = [
    "user_statement",
    "external_source",
    "tool_observation",
    "agent_inference",
];

#[derive(Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RememberItem {
    /// Literal source text, up to 256 KiB in UTF-8. URLs and paths are stored as text.
    #[schemars(extend("pattern"=r"\S","maxLength"=crate::memory::api::MAX_OBSERVATION_BYTES))]
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(default, with = "IdentityAssertion")]
    pub identity: Option<IdentityAssertion>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(default, with = "String", extend("pattern"=r"\S","maxLength"=128))]
    /// Only a verified integration can supersede a claim. Omit on ordinary agent connections.
    pub corrects: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(default, with = "Vec<String>", extend("maxItems"=64,"items"={"type":"string","pattern":r"\S","maxLength":128}))]
    /// Requires read access. Up to 64 public IDs, each at most 128 UTF-8 bytes.
    /// A withdrawn basis can hide this observation. Omit for independent evidence.
    pub based_on: Option<Vec<String>>,
    /// RFC 3339 instant with offset (not a calendar date); omit when the time is unknown.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(default,with="String", extend("format"="date-time"))]
    pub observed_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(default, with = "String", extend("pattern"=r"\S","maxLength"=MAX_ATTRIBUTION_FIELD))]
    /// Separate inference from quoted content. Limit 8192 JSON-escaped bytes.
    pub interpretation: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(default,with="String",extend("enum"=DECLARED_ORIGINS))]
    pub origin: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(default, with = "String", extend("pattern"=r"\S","maxLength"=MAX_ATTRIBUTION_FIELD))]
    /// Source reference for attribution. Limit 8192 JSON-escaped bytes.
    pub source_ref: Option<String>,
    /// Start of validity as an RFC 3339 instant with offset (not a calendar date).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(default,with="String", extend("format"="date-time"))]
    pub valid_from: Option<String>,
}

pub(crate) struct ValidatedObservation<'a> {
    pub item: &'a RememberItem,
    pub identity_keys: Option<Vec<String>>,
    pub valid_from: Option<chrono::DateTime<chrono::Utc>>,
    pub observed_at: Option<chrono::DateTime<chrono::Utc>>,
    pub references: &'a [String],
}

impl ItemRejection {
    pub(crate) fn unavailable_reference() -> Self {
        ItemRejection {
            code: "reference_unavailable".into(),
            message: "Use accessible evidence already stored in memory".into(),
            field: Some("based_on".into()),
        }
    }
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
        for (field, value) in [
            ("interpretation", self.interpretation.as_deref()),
            ("source_ref", self.source_ref.as_deref()),
        ] {
            if value.is_some_and(|text| {
                text.trim().is_empty()
                    || text.len() > MAX_ATTRIBUTION_FIELD
                    || !serde_json::to_vec(text)
                        .is_ok_and(|encoded| encoded.len() <= MAX_ATTRIBUTION_FIELD + 2)
                    || crate::models::contains_credential_material(text)
            }) {
                return Err(ItemRejection {
                    code: "invalid_content".into(),
                    message:
                        "Supply nonblank text without credentials, up to 8192 JSON-escaped bytes."
                            .into(),
                    field: Some(field.into()),
                });
            }
        }
        if let Some(origin) = self.origin.as_deref()
            && !DECLARED_ORIGINS.contains(&origin)
        {
            return Err(ItemRejection {
                code: "invalid_origin".into(),
                message: "Use a supported source origin or omit it.".into(),
                field: Some("origin".into()),
            });
        }
        let observed_at = optional_time(
            self.observed_at.as_deref(),
            "observed_at",
            INVALID_TIMESTAMP_MESSAGE,
        )?;
        let valid_from = optional_time(
            self.valid_from.as_deref(),
            "valid_from",
            INVALID_TIMESTAMP_MESSAGE,
        )?;
        let references = self.based_on.as_deref().unwrap_or_default();
        if references.iter().any(|id| !visible.contains(id)) {
            return Err(ItemRejection::unavailable_reference());
        }
        Ok(ValidatedObservation {
            item: self,
            identity_keys: self.identity.as_ref().map(|assertion| assertion.lookup_keys().ok_or_else(||ItemRejection{
                code:"invalid_identity".into(),
                field:Some("identity".into()),
                message:"Supply a name and at least one distinct nonblank alias without credentials.".into(),
            })).transpose()?,
            valid_from,
            observed_at,
            references,
        })
    }
}

fn optional_time(
    value: Option<&str>,
    field: &str,
    message: &str,
) -> Result<Option<chrono::DateTime<chrono::Utc>>, ItemRejection> {
    value
        .map(|value| {
            crate::shared::temporal::parse_iso(value).ok_or_else(|| ItemRejection {
                code: "invalid_timestamp".into(),
                message: message.into(),
                field: Some(field.into()),
            })
        })
        .transpose()
}

impl From<&str> for RememberItem {
    fn from(content: &str) -> Self {
        Self {
            content: content.to_owned(),
            based_on: None,
            corrects: None,
            identity: None,
            observed_at: None,
            interpretation: None,
            origin: None,
            source_ref: None,
            valid_from: None,
        }
    }
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SubmittedBatch<T> {
    #[schemars(extend("minItems"=1,"maxItems"=64))]
    pub items: Vec<T>,
    /// Binds the exact batch, including rejected items. Retry an uncertain write only with the original key and unchanged input. Use a fresh key after editing.
    #[schemars(default,with="String",skip_serializing_if="Option::is_none",extend("pattern"=r"\S","maxLength"=crate::memory::api::MAX_RETRY_KEY_BYTES))]
    pub idempotency_key: Option<String>,
}

pub type RememberBatch = SubmittedBatch<RememberItem>;

/// Keep the submitted position in the retry digest even when decoding failed.
pub trait BatchPosition: serde::Serialize + Sync {
    /// Source size is checked even when an unrelated field is malformed.
    fn content_bytes(&self) -> usize;
    fn observation(&self) -> Result<&RememberItem, ItemRejection>;
}

impl BatchPosition for RememberItem {
    fn content_bytes(&self) -> usize {
        self.content.len()
    }

    fn observation(&self) -> Result<&RememberItem, ItemRejection> {
        // The batch reader gathers references before checking item visibility.
        // Bound both lookup paths without discarding malformed retry positions.
        for (field, ids) in [
            ("corrects", self.corrects.as_slice()),
            ("based_on", self.based_on.as_deref().unwrap_or_default()),
        ] {
            if !crate::memory::api::bounded_ids(ids) {
                return Err(ItemRejection {
                    field: Some(field.into()),
                    code: "invalid_item".into(),
                    message: "Supply at most 64 nonblank references of at most 128 bytes each."
                        .into(),
                });
            }
        }
        Ok(self)
    }
}

/// Execution identity from a trusted queue, never part of submitted arguments.
#[derive(Clone, Copy, serde::Serialize)]
pub struct RememberLease<'a> {
    pub task_id: &'a str,
    pub tenant_id: &'a str,
    pub worker: &'a str,
    pub generation: u64,
    pub actor: &'a str,
}

/// A trusted adapter checks the current write grant and the original binding.
/// A changed owner or namespace must invalidate the operation.
#[async_trait::async_trait]
pub trait RememberAuthority: Send + Sync {
    fn owner(&self) -> &str;
    /// Only the execution host can assign an operation ID and signal cancellation.
    fn task_id(&self) -> Option<&str> {
        self.lease().map(|lease| lease.task_id)
    }
    fn lease(&self) -> Option<RememberLease<'_>> {
        None
    }
    fn cancellation_requested(&self) -> bool {
        false
    }
    /// Optional stable integration context for attributing name assertions.
    /// This is server metadata and never grants access or selects storage.
    fn project_context(&self) -> Option<&str> {
        None
    }
    /// Verified connector lineage. Never derive this from submitted metadata.
    fn correction_lineage(&self) -> Option<&str> {
        None
    }
    /// None means no read grant. An empty set permits only untagged sources.
    fn reference_tags(&self) -> Option<&[String]> {
        None
    }
    async fn authorize(&self) -> Result<(), MemoryError>;
}

#[async_trait::async_trait]
pub trait BatchWriter: Send + Sync {
    async fn write_batch<T: BatchPosition>(
        &self,
        authority: &dyn RememberAuthority,
        command: &SubmittedBatch<T>,
    ) -> Result<Vec<AgentItemOutcome>, MemoryError>;
}

/// The stable owner comes from the authenticated binding, never from tool input.
pub async fn remember_batch<T: BatchPosition>(
    writer: &(impl BatchWriter + ?Sized),
    authority: &dyn RememberAuthority,
    command: &SubmittedBatch<T>,
) -> Result<Vec<AgentItemOutcome>, MemoryError> {
    if authority.owner().trim().is_empty()
        || !crate::memory::api::bounded_observations(
            command.items.iter().map(BatchPosition::content_bytes),
        )
        || command
            .idempotency_key
            .as_deref()
            .is_some_and(|key| !crate::memory::api::valid_retry_key(key))
    {
        return Err(MemoryError::Validation(
            "invalid remember owner, batch size, source size or retry key".into(),
        ));
    }
    authority.authorize().await?;
    let outcome = writer.write_batch(authority, command).await;
    // Even an idempotency conflict reveals a prior request.
    authority.authorize().await?;
    outcome
}
