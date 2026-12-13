//! Claim projection orchestration after fact persistence.

use std::sync::Arc;

use crate::config::claims::ClaimConfig;
use crate::error::MemoryError;
use crate::knowledge::claims::{ClaimStore, PersistProjectionRequest};
use crate::models::ClaimJobId;
use crate::models::EpisodeId;
use crate::models::FactId;

use crate::models::claim::{
    ClaimBuildInput, ClaimDraft, ClaimIdentityVersion, ClaimJob, ClaimJobKind, ClaimJobState,
    ClaimSlot, ComparisonKeyHash, ExtractorFingerprint, PolicyFingerprint, QualifierHash,
    build_claim,
};

use super::extract::project_fact;
use super::schema::{ClaimProjectionInput, ClaimSchemaRegistry};

/// Record a claim-pipeline event through the deployment's logger.
///
/// These were `eprintln!` with hand-built `key=value` text: no level, so
/// `RUST_LOG=error` could not silence a failed projection; no operation, so no
/// subsystem directive could reach one; and the values ran together in a
/// single string, so a log query could not address `namespace` on its own.
///
/// A successful projection is `debug` — it fires once per fact and a busy
/// deployment would drown the failures it sits next to.
///
/// The fields are rendered by the caller, so a slice of them can be built
/// without a type annotation at every call site — `impl Display` in the element
/// position would need one, since the slice's type is inferred from the first
/// element alone.
pub(super) fn log_claim_event(op: &'static str, fields: &[(&str, String)], error: &str) {
    use crate::logging::LogLevel;

    let level = if op.ends_with("projected") {
        LogLevel::Debug
    } else {
        LogLevel::Warn
    };
    let mut event = std::collections::HashMap::new();
    event.insert("op".into(), op.into());
    for (key, value) in fields {
        event.insert((*key).to_string(), value.clone().into());
    }
    if !error.is_empty() {
        event.insert("error".into(), error.to_string().into());
    }
    // Dynamic fields cannot be `tracing` field macros, so this uses the map
    // facade; it is still selected by the subscriber's `OpFilter`.
    crate::logging::emit(event, level);
}

/// Projection summary for a single fact.
#[derive(Debug, Clone)]
pub(crate) struct FactProjectionSummary {
    pub fact_id: FactId,
    pub claims_projected: usize,
    pub claims_skipped: usize,
}

/// Orchestration facade for claim extraction and reconciliation.
#[derive(Clone)]
pub(crate) struct ClaimService {
    pub(crate) store: Arc<dyn ClaimStore>,
    pub(crate) registry: Arc<ClaimSchemaRegistry>,
    pub(crate) config: ClaimConfig,
}

/// Parameters for `ClaimService::after_fact_persisted`.
pub(crate) struct FactPersistedParams<'a> {
    pub namespace: &'a str,
    pub fact_id: &'a FactId,
    pub source_episode_id: &'a EpisodeId,
    pub fact_type: &'a str,
    pub content: &'a str,
    pub policy_tags: &'a [String],
    pub entity_links: &'a [String],
    /// Names already resolved for linked entities, when available.
    pub entity_names: Option<&'a std::collections::HashMap<String, (String, Vec<String>)>>,
    pub t_valid: chrono::DateTime<chrono::Utc>,
    /// Stable source-lineage identifier from the episode's source identity.
    /// Populated from the episode `source_id`; `None` means no lineage was
    /// recorded, so automatic correction/supersession is not authorized.
    pub source_lineage: Option<&'a str>,
    pub validity_hint: crate::knowledge::api::ValidityHint,
}

impl ClaimService {
    /// Create a new ClaimService with the built-in registry and default config.
    pub fn new(store: Arc<dyn ClaimStore>) -> Self {
        let fingerprint = ExtractorFingerprint::compute(2, "builtin-comparable");
        let registry = Arc::new(ClaimSchemaRegistry::built_in(fingerprint));
        Self {
            store,
            registry,
            config: ClaimConfig::default(),
        }
    }

    /// Create with a custom config.
    ///
    /// Used by `bootstrap::stdio::build_memory_service_from_env` to inject
    /// `ClaimConfig::from_env()`.
    pub fn with_config(self, config: ClaimConfig) -> Self {
        Self {
            config,
            store: self.store,
            ..self
        }
    }

    /// Whether claim extraction is enabled (projection runs in Shadow+).
    pub fn is_enabled(&self) -> bool {
        self.config.rollout_stage.projects()
    }

    /// Called after a fact is persisted. Runs deterministic claim extraction.
    pub async fn after_fact_persisted(
        &self,
        params: &FactPersistedParams<'_>,
    ) -> Result<FactProjectionSummary, MemoryError> {
        if !self.is_enabled() {
            return Ok(FactProjectionSummary {
                fact_id: params.fact_id.clone(),
                claims_projected: 0,
                claims_skipped: 0,
            });
        }

        let structured_fields = super::structural::explicit_schema_fields(params.content);

        let assertions =
            crate::knowledge::claims_policy::structural::parse_assertions(params.content);
        let explicit_subject = structured_fields
            .get("subject")
            .map(|subject| crate::models::claim::NormalizedText::new(subject));
        let subject_hint = explicit_subject
            .as_ref()
            .or_else(|| assertions.first().and_then(|a| a.subject_hint.as_ref()));
        let candidates: Vec<crate::knowledge::claims_policy::structural::SubjectCandidate> = params
            .entity_links
            .iter()
            .map(
                |eid| crate::knowledge::claims_policy::structural::SubjectCandidate {
                    entity_id: eid.clone(),
                    names: params
                        .entity_names
                        .and_then(|names| names.get(eid))
                        .map_or_else(
                            || vec![crate::models::claim::NormalizedText::new(eid)],
                            |(name, aliases)| {
                                std::iter::once(name)
                                    .chain(aliases)
                                    .map(|name| crate::models::claim::NormalizedText::new(name))
                                    .collect()
                            },
                        ),
                },
            )
            .collect();
        if !structured_fields.is_empty() && explicit_subject.is_none() {
            return Ok(FactProjectionSummary {
                fact_id: params.fact_id.clone(),
                claims_projected: 0,
                claims_skipped: 1,
            });
        }
        let subject =
            crate::knowledge::claims_policy::structural::resolve_subject(subject_hint, &candidates)
                .or_else(|_| {
                    crate::knowledge::claims_policy::structural::resolve_leading_subject(
                        params.content,
                        &candidates,
                    )
                })
                .unwrap_or("");

        let input = ClaimProjectionInput {
            subject,
            t_ref: params.t_valid,
            content: params.content,
            fact_type: params.fact_type,
            structured_fields: &structured_fields,
            assertions: &assertions,
        };

        let result = project_fact(&self.registry, &input)?;

        // Build persisted claims from drafts
        let t_ingested = crate::shared::temporal::now();
        let fingerprint = self.registry.extractor_fingerprint();
        let mut claims = Vec::with_capacity(result.drafts.len());

        for draft in &result.drafts {
            let comparison_key_hash = ComparisonKeyHash::compute(&draft.comparison_key);
            let qualifier_hash = QualifierHash::compute(&draft.qualifiers);
            let access_policy_fingerprint = PolicyFingerprint::compute_v2(params.policy_tags);

            let subject_slot = ClaimSlot {
                identity_version: ClaimIdentityVersion::V2,
                namespace: params.namespace.to_string(),
                scope: None,
                project_identity: None,
                access_policy_fingerprint: access_policy_fingerprint.clone(),
                schema_ref: draft.schema_ref,
                subject_key: draft.subject.clone(),
                comparison_key_hash: comparison_key_hash.clone(),
                qualifier_hash: qualifier_hash.clone(),
            };

            use crate::knowledge::api::ValidityHint;
            use crate::models::claim::ClaimValiditySource;
            let (valid_from, validity_source) = match params
                .validity_hint
                .resolve(structured_fields.get("valid_from"))
            {
                ValidityHint::Absent => (draft.valid_from, draft.validity_source),
                ValidityHint::Applies(start) => (Some(start), ClaimValiditySource::Explicit),
                ValidityHint::Unresolved => (None, ClaimValiditySource::Unknown),
            };
            let claim_draft = ClaimDraft {
                schema_ref: draft.schema_ref,
                subject: subject_slot,
                comparison_key: draft.comparison_key.clone(),
                qualifiers: draft.qualifiers.clone(),
                value: draft.value.clone(),
                cardinality: draft.cardinality,
                observed_at: draft.observed_at,
                valid_from,
                valid_to: draft.valid_to,
                validity_source,
                // ADR-0008 lineage gate: a present, normalized source lineage is
                // the only available authority for automatic correction/supersession.
                source_lineage: params
                    .source_lineage
                    .map(str::trim)
                    .filter(|lineage| !lineage.is_empty())
                    .map(str::to_string),
                source_span: draft.source_span,
            };

            let claim = build_claim(ClaimBuildInput {
                namespace: params.namespace,
                source_fact_id: params.fact_id,
                source_episode_id: params.source_episode_id,
                policy_tags: params.policy_tags,
                draft: claim_draft,
                extractor_fingerprint: fingerprint,
                t_ingested,
            })?;

            claims.push(claim);
        }

        // Create projection job
        let job_id = ClaimJobId::from_raw(format!(
            "claim_job:extract:{}:{}",
            params.fact_id,
            fingerprint.as_str()
        ));
        let projection_job = ClaimJob {
            job_id,
            kind: ClaimJobKind::Extract,
            namespace: params.namespace.to_string(),
            source_fact_id: Some(params.fact_id.clone()),
            claim_id: None,
            extractor_fingerprint: fingerprint.clone(),
            evaluator_fingerprint: None,
            status: ClaimJobState::Completed,
            cursor: None,
            lease_owner: None,
            lease_expires_at: None,
            processed: claims.len() as u64,
            succeeded: claims.len() as u64,
            skipped: result.skips.len() as u64,
            failed: 0,
            retry_count: 0,
            last_error: None,
            created_at: t_ingested,
            started_at: Some(t_ingested),
            updated_at: t_ingested,
            completed_at: Some(t_ingested),
        };

        // Capture claim IDs before `claims` is moved into the persist request.
        let new_claim_ids: Vec<_> = claims.iter().map(|c| c.claim_id.clone()).collect();

        // Persist via store
        let persist_request = PersistProjectionRequest {
            claims,
            jobs: vec![projection_job],
        };

        self.store.persist_projection(persist_request).await?;

        // Run inline reconciliation for each newly projected claim so that
        // `extract` sees relations synchronously after `add_fact` returns.
        // Shadow, Relations and Evidence all persist reconciliation decisions.
        // Only Evidence exposes those rows through the read path.
        // Failures here are non-fatal: facts remain retrievable, and the
        // background worker will retry the durable reconcile_job.
        if self.config.rollout_stage.evaluates_relations() {
            for claim_id in &new_claim_ids {
                if let Err(err) = super::worker::reconcile_claim_inline(
                    self,
                    params.namespace,
                    params.fact_id,
                    claim_id,
                )
                .await
                {
                    log_claim_event(
                        "knowledge.claim.inline_reconcile_failed",
                        &[
                            ("namespace", params.namespace.to_string()),
                            ("claim_id", claim_id.to_string()),
                        ],
                        &err.to_string(),
                    );
                }
            }
        }

        // Emit bounded Prometheus metrics (no-op without a recorder).
        for draft in &result.drafts {
            super::telemetry::record_pipeline_event(
                super::telemetry::ClaimMetricStage::Project,
                draft.schema_ref.family,
                "persisted",
                "none",
            );
        }
        for skip in &result.skips {
            super::telemetry::record_pipeline_event(
                super::telemetry::ClaimMetricStage::Project,
                crate::models::claim::ClaimSchemaFamily::Attribute,
                "skipped",
                skip.reason_code.as_str(),
            );
        }

        Ok(FactProjectionSummary {
            fact_id: params.fact_id.clone(),
            claims_projected: result.drafts.len(),
            claims_skipped: result.skips.len(),
        })
    }

    /// Record a non-fatal failure from post-fact projection.
    pub fn record_post_fact_failure(&self, namespace: &str, fact_id: &FactId, error: &MemoryError) {
        log_claim_event(
            "knowledge.claim.projection_failed",
            &[
                ("namespace", namespace.to_string()),
                ("fact_id", fact_id.to_string()),
            ],
            &error.to_string(),
        );
        super::telemetry::record_pipeline_event(
            super::telemetry::ClaimMetricStage::Project,
            crate::models::claim::ClaimSchemaFamily::Attribute,
            "failed",
            "internal",
        );
    }

    /// Record successful post-fact projection for observability.
    pub fn record_post_fact_success(
        &self,
        namespace: &str,
        fact_id: &FactId,
        claims_projected: usize,
        claims_skipped: usize,
    ) {
        log_claim_event(
            "knowledge.claim.projected",
            &[
                ("namespace", namespace.to_string()),
                ("fact_id", fact_id.to_string()),
                ("projected", claims_projected.to_string()),
                ("skipped", claims_skipped.to_string()),
            ],
            "",
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::knowledge::claims::PersistProjectionRequest;
    use async_trait::async_trait;

    struct NoopClaimStore {
        captured_projections:
            Option<std::sync::Arc<std::sync::Mutex<Vec<crate::models::claim::Claim>>>>,
    }

    impl NoopClaimStore {
        fn new() -> Self {
            Self {
                captured_projections: None,
            }
        }

        fn capturing(
            sink: std::sync::Arc<std::sync::Mutex<Vec<crate::models::claim::Claim>>>,
        ) -> Self {
            Self {
                captured_projections: Some(sink),
            }
        }
    }

    #[async_trait]
    impl ClaimStore for NoopClaimStore {
        async fn ensure_projection_job(&self, _job: &ClaimJob) -> Result<(), MemoryError> {
            Ok(())
        }
        async fn lease_next_job(
            &self,
            _req: crate::knowledge::claims::LeaseJobRequest<'_>,
        ) -> Result<Option<ClaimJob>, MemoryError> {
            Ok(None)
        }
        async fn persist_projection(
            &self,
            req: PersistProjectionRequest,
        ) -> Result<(), MemoryError> {
            if let Some(sink) = &self.captured_projections {
                sink.lock().unwrap().extend(req.claims);
            }
            Ok(())
        }
        async fn select_candidates_page(
            &self,
            _q: crate::knowledge::claims::ClaimCandidateQuery<'_>,
        ) -> Result<Vec<crate::models::claim::Claim>, MemoryError> {
            Ok(vec![])
        }
        async fn select_claims_for_facts(
            &self,
            _q: crate::knowledge::claims::ClaimsForFactsQuery<'_>,
        ) -> Result<Vec<crate::models::claim::Claim>, MemoryError> {
            Ok(vec![])
        }
        async fn select_relations_for_facts(
            &self,
            _q: crate::knowledge::claims::RelationsForFactsQuery<'_>,
        ) -> Result<Vec<crate::models::claim::ClaimRelation>, MemoryError> {
            Ok(vec![])
        }
        async fn count_active_relations(
            &self,
        ) -> Result<Vec<crate::knowledge::claims::ActiveRelationCount>, MemoryError> {
            Ok(vec![])
        }
        async fn select_facts_for_backfill(
            &self,
            _q: crate::knowledge::claims::BackfillFactQuery<'_>,
        ) -> Result<Vec<serde_json::Value>, MemoryError> {
            Ok(vec![])
        }
        async fn retract_fact_and_claims(
            &self,
            _req: crate::knowledge::claims::RetractFactAndClaimsRequest<'_>,
        ) -> Result<(), MemoryError> {
            Ok(())
        }
        async fn commit_reconciliation_page(
            &self,
            _req: crate::knowledge::claims::CommitReconciliationPageRequest<'_>,
        ) -> Result<(), MemoryError> {
            Ok(())
        }
    }

    fn noop_store() -> Arc<dyn ClaimStore> {
        Arc::new(NoopClaimStore::new())
    }

    fn claim_svc() -> ClaimService {
        ClaimService::new(noop_store())
    }

    static TEST_ENTITY_LINKS: std::sync::LazyLock<Vec<String>> =
        std::sync::LazyLock::new(|| vec!["temperature".to_string()]);

    fn test_params<'a>(fact_id: &'a FactId, content: &'a str) -> FactPersistedParams<'a> {
        FactPersistedParams {
            namespace: "ns",
            fact_id,
            source_episode_id: Box::leak(Box::new(EpisodeId::from("ep:test"))),
            fact_type: "experience",
            content,
            policy_tags: &[],
            entity_links: std::sync::LazyLock::force(&TEST_ENTITY_LINKS),
            entity_names: None,
            t_valid: chrono::Utc::now(),
            validity_hint: Default::default(),
            source_lineage: None,
        }
    }

    #[test]
    fn claim_service_is_enabled_for_evidence_stage() {
        let svc = claim_svc();
        assert!(svc.is_enabled());
    }

    #[test]
    fn claim_service_disabled_for_disabled_stage() {
        let svc = claim_svc().with_config(ClaimConfig {
            rollout_stage: crate::config::claims::ClaimRolloutStage::Disabled,
            ..Default::default()
        });
        assert!(!svc.is_enabled());
    }

    #[test]
    fn claim_service_enabled_for_shadow_stage() {
        let svc = claim_svc().with_config(ClaimConfig {
            rollout_stage: crate::config::claims::ClaimRolloutStage::Shadow,
            ..Default::default()
        });
        assert!(svc.is_enabled());
    }

    #[tokio::test]
    async fn after_fact_persisted_returns_summary() {
        let svc = claim_svc();
        let fact_id = FactId::from("fact:test1");
        let params = test_params(&fact_id, "The height is 180 cm");
        let result = svc.after_fact_persisted(&params).await;
        assert!(result.is_ok());
        let summary = result.unwrap();
        assert_eq!(summary.fact_id, fact_id);
    }

    #[tokio::test]
    async fn after_fact_persisted_extracts_from_content() {
        let svc = claim_svc();
        let fact_id = FactId::from("fact:test2");
        let params = test_params(&fact_id, "Temperature is 36.5 celsius");
        let result = svc.after_fact_persisted(&params).await;
        assert!(result.is_ok());
        let summary = result.unwrap();
        assert!(
            summary.claims_projected > 0,
            "expected at least 1 projected claim"
        );
    }

    #[tokio::test]
    async fn after_fact_persisted_skips_when_disabled() {
        let svc = claim_svc().with_config(ClaimConfig {
            rollout_stage: crate::config::claims::ClaimRolloutStage::Disabled,
            ..Default::default()
        });
        let fact_id = FactId::from("fact:test3");
        let params = test_params(&fact_id, "The height is 180 cm");
        let result = svc.after_fact_persisted(&params).await;
        assert!(result.is_ok());
        let summary = result.unwrap();
        assert_eq!(summary.claims_projected, 0);
    }

    #[tokio::test]
    async fn after_fact_persisted_handles_empty_content() {
        let svc = claim_svc();
        let fact_id = FactId::from("fact:test4");
        let params = test_params(&fact_id, "");
        let result = svc.after_fact_persisted(&params).await;
        assert!(result.is_ok());
        let summary = result.unwrap();
        assert_eq!(summary.claims_projected, 0);
    }

    #[tokio::test]
    async fn after_fact_persisted_preserves_source_span() {
        let captured = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let svc = ClaimService::new(Arc::new(NoopClaimStore::capturing(captured.clone())));
        let fact_id = FactId::from("fact:span");
        // The structural sentence parser retains the source span.
        let content = "Temperature is 36.5 celsius";
        let params = test_params(&fact_id, content);
        let result = svc.after_fact_persisted(&params).await;
        assert!(result.is_ok());
        let summary = result.unwrap();
        assert!(summary.claims_projected > 0);
        let claims = captured.lock().unwrap();
        assert!(
            claims
                .iter()
                .any(|c| c.source_span == Some((0, content.len()))),
            "expected a persisted claim covering the source, got {:?}",
            claims.iter().map(|c| c.source_span).collect::<Vec<_>>()
        );
    }
}
