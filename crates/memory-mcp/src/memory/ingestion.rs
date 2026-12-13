use std::sync::Arc;

use serde_json::{Value, json};

use crate::logging::{LogLevel, StdoutLogger};
use crate::models::{AccessPayload, IngestRequest};

use crate::error::MemoryError;
use crate::platform::log_event::log_event;
use crate::platform::rate_limiter::RateLimiter;
use crate::shared::ids::deterministic_episode_id_v2;
use crate::shared::temporal::{normalize_dt, now};
use crate::shared::validation::validate_ingest_request;

/// Internal ingestion metadata for the filesystem watcher pipeline.
///
/// The public `IngestRequest` and `IngestCapability::ingest` remain unchanged;
/// this seam carries extra fields only for internal callers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct IngestionMetadata {
    pub source_lineage: Option<String>,
}

#[cfg(feature = "streamable-http")]
fn is_duplicate_episode_error(error: &MemoryError) -> bool {
    let message = error.to_string().to_ascii_lowercase();
    message.contains("already exists") || message.contains("duplicate")
}

/// Handles literal episode validation, deduplication, and persistence.
#[derive(Clone)]
pub struct IngestionService {
    requests: super::request_store::RequestStoreClient,
    episode_store: crate::memory::episode_store::EpisodeStoreClient,
    logger: StdoutLogger,
    rate_limiter: Arc<RateLimiter>,
    #[cfg(feature = "streamable-http")]
    outbox_enabled: bool,
}

impl IngestionService {
    pub(crate) fn new(
        db_client: Arc<dyn crate::storage::DbClient>,
        active_namespace: String,
        logger: StdoutLogger,
        rate_limiter: Arc<RateLimiter>,
    ) -> Self {
        Self {
            requests: super::request_store::RequestStoreClient::new(
                db_client.clone(),
                active_namespace.clone(),
            ),
            episode_store: crate::memory::episode_store::EpisodeStoreClient::new(
                db_client,
                active_namespace,
            ),
            logger,
            rate_limiter,
            #[cfg(feature = "streamable-http")]
            outbox_enabled: false,
        }
    }

    #[cfg(feature = "streamable-http")]
    pub(crate) fn with_outbox(mut self) -> Self {
        self.outbox_enabled = true;
        self
    }

    pub async fn ingest(
        &self,
        request: IngestRequest,
        access: Option<AccessPayload>,
    ) -> Result<String, MemoryError> {
        self.ingest_with_metadata(request, access, IngestionMetadata::default())
            .await
    }

    pub(crate) async fn ingest_with_metadata(
        &self,
        request: IngestRequest,
        access: Option<AccessPayload>,
        metadata: IngestionMetadata,
    ) -> Result<String, MemoryError> {
        self.rate_limiter.check_access(access.as_ref())?;

        let original_content_len = request.content.len();
        self.logger.log(
            log_event(
                "ingest.prepare",
                json!({
                    "transport": "literal",
                    "content_len": original_content_len,
                }),
                json!({}),
                access.as_ref(),
                None,
                None,
            ),
            LogLevel::Debug,
        );
        self.logger.log(
            log_event(
                "ingest.prepared",
                json!({
                    "transport": "literal",
                }),
                json!({
                    "content_len": request.content.len(),
                    "original_content_len": original_content_len,
                }),
                access.as_ref(),
                None,
                None,
            ),
            LogLevel::Trace,
        );

        validate_ingest_request(&request)?;
        if metadata
            .source_lineage
            .as_deref()
            .is_some_and(crate::models::contains_credential_material)
        {
            return Err(MemoryError::Validation(
                "ingest refused because the content or metadata resembles credential material"
                    .into(),
            ));
        }

        let v2_episode_id =
            deterministic_episode_id_v2(&request.source_type, &request.source_id, request.t_ref);
        let existing = self.episode_store.select_one(&v2_episode_id).await?;
        let episode_id = if existing.is_some() {
            v2_episode_id.clone()
        } else {
            let legacy_matches = self
                .episode_store
                .select_by_source_identity(
                    &request.source_type,
                    &request.source_id,
                    &normalize_dt(request.t_ref),
                    2,
                )
                .await?;
            match legacy_matches.as_slice() {
                [] => v2_episode_id.clone(),
                [record] => crate::storage::value_helpers::string_from_value(
                    record
                        .get("episode_id")
                        .or_else(|| record.get("id"))
                        .ok_or_else(|| {
                            MemoryError::Conflict(
                                "legacy episode match has no stable episode_id".to_string(),
                            )
                        })?,
                )
                .ok_or_else(|| {
                    MemoryError::Conflict(
                        "legacy episode match has an unreadable episode_id".to_string(),
                    )
                })?,
                _ => {
                    return Err(MemoryError::Conflict(
                        "ambiguous legacy episode identity; refusing to create a duplicate"
                            .to_string(),
                    ));
                }
            }
        };

        if existing.is_none() && episode_id == v2_episode_id {
            // Transaction time is assigned by this server at persistence,
            // never accepted from a producer. Keep the legacy request field
            // for source compatibility, but do not let it backdate knowledge.
            let t_ingested = now();
            let mut payload = serde_json::Map::from_iter([
                ("episode_id".to_string(), json!(episode_id)),
                ("source_type".to_string(), json!(request.source_type)),
                ("source_id".to_string(), json!(request.source_id)),
                ("content".to_string(), json!(request.content)),
                ("t_ref".to_string(), json!(normalize_dt(request.t_ref))),
                ("t_ingested".to_string(), json!(normalize_dt(t_ingested))),
                ("policy_tags".to_string(), json!(request.policy_tags)),
            ]);
            if let Some(lineage) = metadata.source_lineage.as_deref() {
                let trimmed = lineage.trim();
                if trimmed.is_empty() {
                    return Err(MemoryError::Validation(
                        "source_lineage must be non-empty when provided".to_string(),
                    ));
                }
                payload.insert("source_lineage".to_string(), json!(trimmed.to_string()));
            }
            if let Some(context) = &request.source_context {
                payload.insert("source_group".to_string(), json!(context.group));
                payload.insert("source_position".to_string(), json!(context.position));
            }
            let content = Value::Object(payload);
            // Whether this call actually wrote. A duplicate is not new
            // knowledge — including one the outbox reports as a swallowed
            // duplicate error — and a freshness clock refreshed by a re-ingest
            // of an unchanged source is exactly the "idle looks fed" failure
            // the clock exists to catch.
            #[cfg(feature = "streamable-http")]
            let wrote = if self.outbox_enabled {
                match self
                    .episode_store
                    .create_with_event(&episode_id, content, "ui://memory/apps/ingestion_review")
                    .await
                {
                    Ok(()) => true,
                    Err(error) if is_duplicate_episode_error(&error) => false,
                    Err(error) => return Err(error),
                }
            } else {
                self.episode_store
                    .create_imported_source(&episode_id, content)
                    .await?;
                true
            };
            #[cfg(not(feature = "streamable-http"))]
            let wrote = {
                self.episode_store
                    .create_imported_source(&episode_id, content)
                    .await?;
                true
            };

            // The knowledge clock, stamped by the write that just landed and by
            // nothing above it.
            //
            // It belongs here rather than in the MCP tool adapter because this
            // is the one place every capture path passes through: the `ingest`
            // tool, the lifecycle hooks, agent-memory capture and the
            // filesystem watcher (`ingest_with_metadata`) all store their
            // episode through this function. Stamped at the transport, the
            // gauge would read absent for a deployment whose knowledge arrives
            // unattended — precisely the one whose freshness nothing else would
            // be able to check.
            if wrote {
                crate::observability::record_knowledge_write();
            }
        } else {
            self.logger.log(
                log_event(
                    "ingest.duplicate",
                    json!({"episode_id": episode_id}),
                    json!({"status": "existing_episode_reused"}),
                    access.as_ref(),
                    None,
                    None,
                ),
                LogLevel::Debug,
            );
        }

        self.logger.log(
            log_event(
                "ingest",
                json!({"content_mode": "literal"}),
                json!({"episode_id": episode_id}),
                access.as_ref(),
                None,
                None,
            ),
            LogLevel::Info,
        );

        Ok(episode_id)
    }
}

fn observation_record(content: &str) -> (String, String, Value) {
    let episode_id = format!("episode:{}", uuid::Uuid::new_v4().simple());
    let source_id = super::episode_store::new_source_id();
    let record = json!({
        "episode_id": episode_id,
        "source_type": "observation",
        "source_id": uuid::Uuid::new_v4().to_string(),
        "content": content,
        "t_ingested": normalize_dt(now()),
        "policy_tags": [],
    });
    (episode_id, source_id, record)
}

#[async_trait::async_trait]
impl super::api::BatchWriter for IngestionService {
    async fn write_batch<T: crate::memory::api::BatchPosition>(
        &self,
        authority: &dyn super::api::RememberAuthority,
        command: &super::api::SubmittedBatch<T>,
    ) -> Result<Vec<super::episode_store::AgentItemOutcome>, MemoryError> {
        use super::episode_store::{AgentItemInput, AgentItemOutcome, SourceReferences};
        let owner = authority.owner();
        // One caller-bucket charge per submission, including a replay.
        self.rate_limiter.check_access(Some(&AccessPayload {
            caller_id: Some(owner.to_owned()),
            ..Default::default()
        }))?;
        let origin = authority.project_context();
        let mut payload = json!({"items":command.items});
        if let Some(origin) = origin {
            if origin.trim().is_empty() {
                return Err(MemoryError::Validation(
                    "empty integration attribution".into(),
                ));
            }
            payload["name_origin"] = json!(origin);
        }
        let lineage = authority.correction_lineage();
        if command
            .items
            .iter()
            .any(|item| item.observation().is_ok_and(|i| i.corrects.is_some()))
            && let Some(lineage) = lineage
        {
            payload["correction_lineage"] = json!(lineage);
        }
        let request = match (&command.idempotency_key, authority.task_id()) {
            (None, Some(task)) => self.requests.reserve_task(owner, task, &payload).await?,
            (Some(key), _) => self.requests.reserve_remember(owner, key, &payload).await?,
            (None, None) => {
                self.requests
                    .reserve_fresh_remember(owner, &payload)
                    .await?
            }
        };
        let tags = authority.reference_tags();
        let visible = match tags {
            Some(allowed) => {
                let ids = command
                    .items
                    .iter()
                    .filter_map(|item| item.observation().ok())
                    .flat_map(|item| item.based_on.as_deref().unwrap_or_default())
                    .map(String::as_str)
                    .collect();
                self.episode_store.visible_references(&ids, allowed).await?
            }
            None => Default::default(),
        };
        let mut results = Vec::with_capacity(command.items.len());
        for (index, item) in command.items.iter().enumerate() {
            if index > 0 {
                authority.authorize().await?;
            }
            // A cancellation can arrive after this operation committed a prefix
            // on a previous worker. Never publish or reject a new position here.
            let recovered = if authority.cancellation_requested() {
                match self
                    .episode_store
                    .read_agent_item_outcome(&request, index)
                    .await?
                {
                    Some(stored @ AgentItemOutcome::Stored(_)) => Some(stored),
                    other => {
                        results.push(other.unwrap_or(AgentItemOutcome::Unfinished));
                        continue;
                    }
                }
            } else {
                None
            };
            let mut validated = item.observation().and_then(|item| item.validate(&visible));
            let correction_item = validated.as_ref().ok().and_then(|v| {
                v.item
                    .corrects
                    .as_deref()
                    .map(|id| (id, v.item.content.as_str(), v.valid_from))
            });
            let resolve = || async {
                match (correction_item, lineage, tags) {
                    (Some((id, content, start)), Some(lineage), Some(_)) => {
                        self.episode_store
                            .correction_target(id, lineage, content, start, &request, index)
                            .await
                    }
                    _ => Ok(None),
                }
            };
            let unavailable = || super::episode_store::ItemRejection {
                field: Some("corrects".into()),
                code: "correction_unavailable".into(),
                message:
                    "Supply an accessible claim and an authorized correction of the same attribute."
                        .into(),
            };
            let correction = if correction_item.is_some() {
                let target = resolve().await?;
                if target.is_none() {
                    validated = Err(unavailable());
                }
                target
            } else {
                None
            };
            let observation = match validated {
                Ok(observation) => observation,
                Err(reason) if recovered.is_some() => {
                    results.push(AgentItemOutcome::Rejected(reason));
                    continue;
                }
                Err(reason) => {
                    let outcome = self
                        .episode_store
                        .reject_with_lease(&request, index, reason.clone(), authority.lease())
                        .await?;
                    // A previously stored receipt wins in storage, but current access
                    // still governs what this caller can see.
                    results.push(match outcome {
                        AgentItemOutcome::Stored(_)
                        | AgentItemOutcome::StoredWithWarning { .. } => {
                            AgentItemOutcome::Rejected(reason)
                        }
                        rejected => rejected,
                    });
                    continue;
                }
            };
            let item = observation.item;
            let result = if let Some(stored) = recovered {
                Ok(stored)
            } else {
                let (episode_id, source_id, mut record) =
                    observation_record(&observation.item.content);
                for (field, value) in [
                    ("agent_interpretation", &observation.item.interpretation),
                    ("declared_origin", &observation.item.origin),
                    ("external_source_ref", &observation.item.source_ref),
                ] {
                    if let Some(text) = value {
                        record[field] = json!(text);
                    }
                }
                if let Some(origin) = origin {
                    record["name_origin"] = json!(origin);
                }
                if let Some(identity) = &observation.item.identity {
                    record["identity_name"] = json!(identity.name);
                    record["identity_aliases"] = json!(identity.aliases);
                    record["identity_keys"] = json!(observation.identity_keys);
                }
                if let Some(target) = &correction {
                    record["source_lineage"] = json!(lineage);
                    record["valid_from_hint"] = json!(normalize_dt(target.start));
                } else if let Some(time) = observation.valid_from {
                    record["valid_from_hint"] = json!(normalize_dt(time));
                }
                if let Some(time) = observation.observed_at {
                    record["t_ref"] = json!(normalize_dt(time));
                }
                let input = AgentItemInput {
                    request_id: &request,
                    item_index: index,
                    record_id: &episode_id,
                    public_id: &source_id,
                    content: record,
                    references: SourceReferences {
                        source_ids: observation.references,
                        allowed_tags: tags.unwrap_or_default(),
                    },
                };
                #[cfg(feature = "streamable-http")]
                let resource = self
                    .outbox_enabled
                    .then_some("ui://memory/apps/ingestion_review");
                #[cfg(not(feature = "streamable-http"))]
                let resource = None;
                self.episode_store
                    .commit_agent_observation_with_receipt(
                        input,
                        resource,
                        authority.lease(),
                        correction,
                    )
                    .await
            };
            // Another correction may have won after admission. Only a fresh
            // negative lookup makes this terminal. Keep storage failures retryable.
            if result.is_err()
                && !observation.references.is_empty()
                && !self
                    .episode_store
                    .admissible_basis(observation.references, tags.unwrap_or_default())
                    .await?
            {
                let reason = super::episode_store::ItemRejection::unavailable_reference();
                self.episode_store
                    .reject_with_lease(&request, index, reason.clone(), authority.lease())
                    .await?;
                results.push(AgentItemOutcome::Rejected(reason));
            } else if result.is_err() && item.corrects.is_some() && resolve().await?.is_none() {
                results.push(
                    self.episode_store
                        .reject_with_lease(&request, index, unavailable(), authority.lease())
                        .await?,
                );
            } else {
                results.push(match result? {
                    AgentItemOutcome::Stored(source_id)
                        if item.corrects.is_none()
                            && observation.valid_from.is_some_and(|start| {
                                crate::knowledge::api::hint_target(&item.content, start).is_none()
                            }) =>
                    {
                        AgentItemOutcome::StoredWithWarning {
                            source_id,
                            warning: "ambiguous_valid_from",
                        }
                    }
                    outcome => outcome,
                });
            }
        }
        Ok(results)
    }
}

#[async_trait::async_trait]
impl crate::memory::api::ObservationWriter for IngestionService {
    async fn write_observation(
        &self,
        content: &str,
        access: Option<AccessPayload>,
    ) -> Result<String, MemoryError> {
        self.rate_limiter.check_access(access.as_ref())?;
        if crate::models::contains_credential_material(content) {
            return Err(MemoryError::Validation(
                "ingest refused because the content or metadata resembles credential material"
                    .into(),
            ));
        }
        let (episode_id, source_id, record) = observation_record(content);
        #[cfg(feature = "streamable-http")]
        if self.outbox_enabled {
            self.episode_store
                .create_agent_observation_with_event(
                    &episode_id,
                    &source_id,
                    record,
                    "ui://memory/apps/ingestion_review",
                )
                .await?;
        } else {
            self.episode_store
                .create_agent_observation(&episode_id, &source_id, record)
                .await?;
        }
        #[cfg(not(feature = "streamable-http"))]
        self.episode_store
            .create_agent_observation(&episode_id, &source_id, record)
            .await?;
        crate::observability::record_knowledge_write();
        Ok(source_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    #[tokio::test]
    async fn admitted_observation_returns_the_identity_of_the_committed_source() {
        use crate::memory::api::remember_observation;
        use crate::service::mock_db::MockDbClient;
        use std::sync::Mutex;

        let committed = Arc::new(Mutex::new(None::<serde_json::Value>));
        let write_state = committed.clone();
        let query_state = committed.clone();
        let read_state = committed.clone();
        let db = MockDbClient::new()
            .expect_transaction_with(|_| true, move |_, vars| {
                *write_state.lock().expect("write lock") = vars.cloned();
                Ok(())
            })
            .expect_query_with(|sql| sql.contains("agent_source_identity"), move |_, _| {
                let state = query_state.lock().expect("query lock");
                let row = state.as_ref().expect("committed");
                Ok(json!([{"public_id": row["__agent_public_id"], "episode_id": row["__agent_episode_id"]}]))
            })
            .expect_select_one_with(move |_| {
                let state = read_state.lock().expect("read lock");
                Ok(state.clone())
            });
        let limiter = Arc::new(RateLimiter::with_clock(1, 1, || std::time::Duration::ZERO));
        let service = IngestionService::new(
            Arc::new(db),
            "tenant".into(),
            StdoutLogger::new("warn"),
            limiter.clone(),
        );
        let access = AccessPayload {
            caller_id: Some("caller".into()),
            ..Default::default()
        };
        let result = remember_observation(&service, "  café\n", Some(access))
            .await
            .expect("one token must suffice to store the observation");
        assert!(
            !limiter.allow("caller"),
            "the admission must spend that token"
        );
        let state = committed.lock().expect("result lock");
        let row = state.as_ref().expect("source committed");
        assert_eq!(row["content"], "  café\n");
        assert_eq!(row["__agent_public_id"], result.source_id);
        assert!(result.source_id.starts_with("src_v1_"));
        assert!(row.get("t_ref").is_none());
    }

    #[tokio::test]
    async fn exhausted_caller_is_refused_before_any_observation_write() {
        use crate::memory::api::remember_observation;
        use crate::service::mock_db::MockDbClient;

        let limiter = Arc::new(RateLimiter::with_clock(1, 1, || std::time::Duration::ZERO));
        assert!(limiter.allow("caller"));
        let db = MockDbClient::new()
            .expect_transaction_with(|_| true, |_, _| panic!("a refused caller must not write"));
        let service = IngestionService::new(
            Arc::new(db),
            "tenant".into(),
            StdoutLogger::new("warn"),
            limiter,
        );
        let access = AccessPayload {
            caller_id: Some("caller".into()),
            ..Default::default()
        };
        let result = remember_observation(&service, "observation", Some(access)).await;
        assert!(matches!(result, Err(MemoryError::Validation(_))));
    }

    struct LocalAuthority;

    #[async_trait::async_trait]
    impl crate::memory::api::RememberAuthority for LocalAuthority {
        fn owner(&self) -> &str {
            "owner"
        }
        fn reference_tags(&self) -> Option<&[String]> {
            Some(&[])
        }
        async fn authorize(&self) -> Result<(), MemoryError> {
            Ok(())
        }
    }

    #[tokio::test]
    async fn batch_admission_charges_once_per_submission_including_replay() {
        use crate::memory::api::{RememberBatch, remember_batch};
        use crate::memory::episode_store::AgentItemOutcome::{Rejected, Stored};
        let mut service = ingestion_service().await.expect("isolated storage");
        service.rate_limiter =
            Arc::new(RateLimiter::with_clock(1, 2, || std::time::Duration::ZERO));
        let command = RememberBatch {
            items: vec!["original".into(), " ".into(), "original".into()],
            idempotency_key: Some("retry".into()),
        };
        let first = remember_batch(&service, &LocalAuthority, &command)
            .await
            .expect("first token");
        assert!(matches!(first.as_slice(), [Stored(a), Rejected(_), Stored(b)] if a != b));
        let replay = remember_batch(&service, &LocalAuthority, &command)
            .await
            .expect("second token");
        assert_eq!(first, replay);
        let denied = remember_batch(&service, &LocalAuthority, &command).await;
        assert!(
            matches!(denied, Err(MemoryError::Validation(message)) if message == "rate limit exceeded")
        );
    }

    #[tokio::test]
    async fn provider_free_batch_preserves_conflicting_evidence_without_promoting_inferences() {
        use crate::memory::api::{
            PolicyTagVisibility, RememberBatch, RememberItem, remember_batch, search_observations,
        };
        use crate::memory::episode_store::AgentItemOutcome::{Rejected, Stored};
        let service = ingestion_service().await.expect("isolated storage");
        service.episode_store.create_agent_observation("episode:private", "src_private", json!({
            "episode_id":"episode:private", "source_type":"observation", "source_id":"private",
            "content":"restricted", "t_ingested":"2026-01-01T00:00:00Z", "policy_tags":["private"]
        })).await.expect("restricted baseline");
        let command = RememberBatch {
            items: vec![
                RememberItem {
                    interpretation: Some("Atlas deployed".into()),
                    .."Atlas planned on port 443".into()
                },
                "Atlas planned on port 8443".into(),
                RememberItem {
                    based_on: Some(vec!["src_invented".into()]),
                    .."Atlas invented".into()
                },
                RememberItem {
                    based_on: Some(vec!["src_private".into()]),
                    .."Atlas restricted".into()
                },
            ],
            idempotency_key: None,
        };
        let outcomes = remember_batch(&service, &LocalAuthority, &command)
            .await
            .expect("batch");
        let [
            Stored(first),
            Stored(second),
            Rejected(missing),
            Rejected(hidden),
        ] = outcomes.as_slice()
        else {
            panic!("two sources and two reference refusals expected");
        };
        assert_eq!(missing, hidden);
        let visible = search_observations(
            &service.episode_store,
            &PolicyTagVisibility::new(vec![]),
            "Atlas",
            10,
        )
        .await
        .expect("lexical evidence")
        .items;
        assert_eq!(visible.len(), 2);
        assert!(
            visible
                .iter()
                .any(|item| &item.source_id == first && item.content == "Atlas planned on port 443")
        );
        assert!(
            visible
                .iter()
                .any(|item| &item.source_id == second
                    && item.content == "Atlas planned on port 8443")
        );
    }

    async fn ingestion_service() -> Result<IngestionService, MemoryError> {
        let db = Arc::new(
            crate::storage::SurrealDbClient::connect_in_memory(
                "ingestion_lineage_credential_test",
                "org",
                "warn",
            )
            .await?,
        );
        db.apply_migrations_impl("org").await?;
        Ok(IngestionService::new(
            db,
            "org".into(),
            StdoutLogger::new("warn"),
            Arc::new(RateLimiter::new(50, 100)),
        ))
    }

    #[tokio::test]
    async fn credential_like_watcher_lineage_is_refused_before_persistence() {
        let service = ingestion_service().await.expect("test storage initializes");
        let request = IngestRequest {
            source_context: None,
            source_type: "document".into(),
            source_id: "safe-source-id".into(),
            content: "A normal document excerpt.".into(),
            t_ref: Utc::now(),
            t_ingested: None,
            policy_tags: Vec::new(),
        };
        let episode_id =
            deterministic_episode_id_v2(&request.source_type, &request.source_id, request.t_ref);
        let result = service
            .ingest_with_metadata(
                request,
                None,
                IngestionMetadata {
                    source_lineage: Some("source.API_KEY=sensitive-lineage-canary".into()),
                },
            )
            .await;

        let error = result.expect_err("credential-like lineage must be refused");
        std::assert_matches!(error, MemoryError::Validation(_));
        assert!(
            !error.to_string().contains("sensitive-lineage-canary"),
            "the refusal must not disclose the matched value"
        );
        assert!(
            service
                .episode_store
                .select_one(&episode_id)
                .await
                .expect("episode lookup succeeds")
                .is_none(),
            "refused watcher metadata must not persist an episode"
        );
    }
}
