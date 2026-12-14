use super::{
    AGENT_ENRICHMENT_VERSION, AgentItemInput, AgentItemOutcome, EpisodeStoreClient, ItemRejection,
    RAW_VISIBLE, SourceReferences, new_source_id, valid_public_id, valid_source_id,
};
use crate::error::MemoryError;
use crate::knowledge::queries::{BASIS_VISIBLE, basis_check};
use serde_json::{Value, json};
use std::sync::LazyLock;

static ADMISSIBLE_BASIS: LazyLock<String> = LazyLock::new(|| basis_check("$__agent_source_refs"));

static VISIBLE_REFERENCES: LazyLock<String> = LazyLock::new(|| {
    let basis = BASIS_VISIBLE.as_str();
    format!(
        "SELECT VALUE public_id FROM agent_source_identity \
    WHERE withdrawal_revision IS NONE AND {RAW_VISIBLE} AND {basis} AND public_id IN $__agent_source_refs AND array::len((SELECT VALUE episode_id FROM episode \
    WHERE episode_id = $parent.episode_id AND (policy_tags IS NONE OR policy_tags IS NULL \
    OR policy_tags = [] OR policy_tags CONTAINSANY $allowed_tags) LIMIT 1)) = 1"
    )
});

// Register the exact task as a transaction dependency. A concurrent
// cancellation, renewal or generation change invalidates this commit.
fn lease_guard(
    lease: Option<crate::memory::api::RememberLease<'_>>,
    vars: &mut Value,
) -> &'static str {
    let Some(lease) = lease else {
        return "";
    };
    vars["__lease"] = json!(lease);
    "LET $__active = SELECT VALUE id FROM type::record('tenant_task', $__lease.task_id)
        WHERE tenant_id = $__lease.tenant_id AND kind = 'remember'
          AND params.owner = $__lease.actor AND lease_owner = $__lease.worker
          AND lease_generation = $__lease.generation AND lease_expiry > time::now()
          AND state = 'running' AND cancellation_intent = false FOR UPDATE;
     IF array::len($__active) != 1 { THROW 'remember task lease lost'; }; "
}

impl EpisodeStoreClient {
    fn prepare_agent_observation(
        record_id: &str,
        public_id: &str,
        content: Value,
    ) -> Result<
        (
            String,
            Value,
            crate::knowledge::revisions::KnowledgeRevisionMetadata,
        ),
        MemoryError,
    > {
        crate::storage::require_record_kind(record_id, "episode")?;
        let fields = content
            .as_object()
            .ok_or_else(|| MemoryError::Validation("episode must be an object".into()))?;
        if fields.keys().any(|key| {
            !matches!(
                key.as_str(),
                "episode_id"
                    | "source_type"
                    | "source_id"
                    | "content"
                    | "t_ref"
                    | "t_ingested"
                    | "policy_tags"
                    | "source_lineage"
                    | "source_group"
                    | "source_position"
                    | "agent_interpretation"
                    | "declared_origin"
                    | "external_source_ref"
                    | "valid_from_hint"
                    | "name_origin"
                    | "identity_name"
                    | "identity_aliases"
                    | "identity_keys"
            )
        }) {
            return Err(MemoryError::Validation(
                "episode contains an unsupported field".into(),
            ));
        }
        if content.get("episode_id").and_then(Value::as_str) != Some(record_id) {
            return Err(MemoryError::Validation(
                "episode identity does not match record id".into(),
            ));
        }
        if !valid_source_id(public_id) {
            return Err(MemoryError::Validation(
                "invalid public source identity".into(),
            ));
        }
        let (mutation_sql, mut variables, revision) = crate::knowledge::revisions::prepare_create(
            record_id,
            content,
            crate::memory::queries::EPISODE_TEMPORAL_FIELDS,
            crate::knowledge::revisions::KnowledgeRevisionKind::Episode,
        )?;
        let bindings = variables.as_object_mut().ok_or_else(|| {
            MemoryError::Storage("episode mutation bindings must be an object".into())
        })?;
        bindings.insert("__agent_public_id".into(), json!(public_id));
        bindings.insert("__agent_episode_id".into(), json!(record_id));
        let source_sql = format!(
            "{mutation_sql}; CREATE agent_source_identity SET public_id = $__agent_public_id, episode_id = $__agent_episode_id"
        );
        Ok((source_sql, variables, revision))
    }

    async fn read_committed_agent_observation(
        &self,
        record_id: &str,
        public_id: &str,
    ) -> Result<Value, MemoryError> {
        let mapping = self.db.query(
            "SELECT public_id, episode_id FROM agent_source_identity WHERE public_id = $public_id AND episode_id = $episode_id LIMIT 1",
            Some(json!({"public_id": public_id, "episode_id": record_id})),
        ).await?;
        if mapping.as_array().is_none_or(Vec::is_empty) {
            return Err(MemoryError::Conflict(
                "source identity does not match the committed episode".into(),
            ));
        }
        self.db
            .select_one(record_id)
            .await?
            .ok_or_else(|| MemoryError::Storage("committed observation is missing".into()))
    }

    /// Imports and watched files already have a stable episode identity.
    /// Publish an opaque source in the same revision without queuing a second job.
    pub(crate) async fn create_imported_source(
        &self,
        record_id: &str,
        content: Value,
    ) -> Result<(), MemoryError> {
        self.commit_source(record_id, &new_source_id(), content, None)
            .await
    }

    async fn commit_source(
        &self,
        record_id: &str,
        public_id: &str,
        content: Value,
        resource: Option<&str>,
    ) -> Result<(), MemoryError> {
        let (sql, variables, revision) =
            Self::prepare_agent_observation(record_id, public_id, content)?;
        if let Some(resource_id) = resource {
            #[cfg(feature = "streamable-http")]
            return self
                .commit_episode_with_event(sql, variables, revision, resource_id)
                .await;
            #[cfg(not(feature = "streamable-http"))]
            {
                let _ = (resource_id, revision);
                return Err(MemoryError::Unavailable("outbox unavailable".into()));
            }
        }
        let script = crate::knowledge::revisions::revision_transaction_script(&sql, "");
        self.db.transaction_query(&script, Some(variables)).await
    }

    /// Commit an episode and its agent-facing source identity.
    pub async fn create_agent_observation(
        &self,
        record_id: &str,
        public_id: &str,
        content: Value,
    ) -> Result<Value, MemoryError> {
        self.commit_source(record_id, public_id, content, None)
            .await?;
        self.read_committed_agent_observation(record_id, public_id)
            .await
    }

    /// Internal stdio-style item commit. Callers must reserve and authorize the
    /// request first. The transaction also schedules enrichment.
    pub async fn create_agent_observation_with_receipt(
        &self,
        request_id: &str,
        item_index: usize,
        record_id: &str,
        public_id: &str,
        content: Value,
    ) -> Result<AgentItemOutcome, MemoryError> {
        self.create_agent_item(AgentItemInput {
            request_id,
            item_index,
            record_id,
            public_id,
            content,
            references: SourceReferences {
                source_ids: &[],
                allowed_tags: &[],
            },
        })
        .await
    }

    pub(in crate::memory) async fn visible_references(
        &self,
        ids: &std::collections::BTreeSet<&str>,
        allowed_tags: &[String],
    ) -> Result<std::collections::HashSet<String>, MemoryError> {
        if ids.is_empty() {
            return Ok(Default::default());
        }
        let rows = self
            .db
            .query(
                &VISIBLE_REFERENCES,
                Some(json!({
                    "__agent_source_refs": ids,
                    "allowed_tags": allowed_tags,
                })),
            )
            .await?;
        let invalid =
            || MemoryError::Storage("source reference lookup returned invalid rows".into());
        let mut visible: std::collections::HashSet<String> =
            serde_json::from_value(rows).map_err(|_| invalid())?;
        let claims = ids
            .iter()
            .filter(|id| valid_public_id(id, "claim_"))
            .collect::<Vec<_>>();
        if !claims.is_empty() {
            let check = basis_check("[public_id]");
            let rows=self.db.query(&format!("SELECT VALUE public_id FROM agent_assertion_identity WHERE public_id IN $ids AND {check}"),Some(json!({"ids":claims,"allowed_tags":allowed_tags}))).await?;
            visible.extend(serde_json::from_value::<Vec<String>>(rows).map_err(|_| invalid())?);
        }
        Ok(visible)
    }

    pub(in crate::memory) async fn admissible_basis(
        &self,
        ids: &[String],
        tags: &[String],
    ) -> Result<bool, MemoryError> {
        let ids = ids.iter().collect::<std::collections::BTreeSet<_>>();
        let rows = self
            .db
            .query(
                &format!("RETURN [{}]", ADMISSIBLE_BASIS.as_str()),
                Some(json!({"__agent_source_refs":ids,"allowed_tags":tags})),
            )
            .await?;
        rows[0]
            .as_bool()
            .ok_or_else(|| MemoryError::Storage("invalid evidence check".into()))
    }

    /// Commit an item and its accessible source references in one transaction.
    pub async fn create_agent_item(
        &self,
        input: AgentItemInput<'_>,
    ) -> Result<AgentItemOutcome, MemoryError> {
        self.commit_agent_observation_with_receipt(input, None, None, None)
            .await
    }

    /// HTTP variant: commit the receipt and outbox event with the source.
    #[cfg(feature = "streamable-http")]
    pub async fn create_agent_observation_with_receipt_and_event(
        &self,
        request_id: &str,
        item_index: usize,
        record_id: &str,
        public_id: &str,
        content: Value,
        resource_id: &str,
    ) -> Result<AgentItemOutcome, MemoryError> {
        self.create_agent_item_with_event(
            AgentItemInput {
                request_id,
                item_index,
                record_id,
                public_id,
                content,
                references: SourceReferences {
                    source_ids: &[],
                    allowed_tags: &[],
                },
            },
            resource_id,
        )
        .await
    }

    /// HTTP commit uses the same item and reference checks as stdio.
    #[cfg(feature = "streamable-http")]
    pub async fn create_agent_item_with_event(
        &self,
        input: AgentItemInput<'_>,
        resource_id: &str,
    ) -> Result<AgentItemOutcome, MemoryError> {
        self.commit_agent_observation_with_receipt(input, Some(resource_id), None, None)
            .await
    }

    pub(in crate::memory) async fn correction_target(
        &self,
        id: &str,
        lineage: &str,
        content: &str,
        start: Option<chrono::DateTime<chrono::Utc>>,
        request: &str,
        index: usize,
    ) -> Result<Option<crate::knowledge::claims::CorrectionTarget>, MemoryError> {
        let receipt = self.read_agent_item_outcome(request, index).await?;
        let replay = match &receipt {
            Some(
                AgentItemOutcome::Stored(source)
                | AgentItemOutcome::StoredWithWarning {
                    source_id: source, ..
                },
            ) => Some(source.as_str()),
            Some(AgentItemOutcome::Rejected(_) | AgentItemOutcome::Unfinished) => return Ok(None),
            None => None,
        };
        crate::knowledge::claims::CorrectionTarget::resolve(
            &self.db, id, lineage, content, start, replay,
        )
        .await
    }

    pub(in crate::memory) async fn commit_agent_observation_with_receipt(
        &self,
        input: AgentItemInput<'_>,
        resource_id: Option<&str>,
        lease: Option<crate::memory::api::RememberLease<'_>>,
        correction: Option<crate::knowledge::claims::CorrectionTarget>,
    ) -> Result<AgentItemOutcome, MemoryError> {
        let AgentItemInput {
            request_id,
            item_index,
            record_id,
            public_id,
            content,
            references,
        } = input;
        let index = i64::try_from(item_index)
            .map_err(|_| MemoryError::Validation("item index is too large".into()))?;
        if let Some(outcome) = self
            .read_agent_item_outcome_index(request_id, index)
            .await?
        {
            return Ok(outcome);
        }
        let (source_sql, mut variables, mut revision) =
            Self::prepare_agent_observation(record_id, public_id, content)?;
        let bindings = variables.as_object_mut().ok_or_else(|| {
            MemoryError::Storage("episode mutation bindings must be an object".into())
        })?;
        bindings.insert("__agent_request_id".into(), json!(request_id));
        bindings.insert("__agent_item_index".into(), json!(index));
        let source_refs: std::collections::BTreeSet<&str> =
            references.source_ids.iter().map(String::as_str).collect();
        bindings.insert("__agent_source_refs".into(), json!(source_refs));
        bindings.insert("allowed_tags".into(), json!(references.allowed_tags));
        // The public source id is server-assigned and unique for an episode.  Its
        // restricted alphabet makes this versioned job identity unambiguous.
        bindings.insert(
            "__agent_job_id".into(),
            json!(format!("remember:v{AGENT_ENRICHMENT_VERSION}:{public_id}")),
        );
        bindings.insert(
            "__agent_job_version".into(),
            json!(AGENT_ENRICHMENT_VERSION),
        );
        bindings.insert(
            "__agent_job_created_at".into(),
            json!(chrono::Utc::now().to_rfc3339()),
        );
        bindings.insert(
            "__agent_job_max_attempts".into(),
            json!(crate::platform::durable_work::DEFAULT_MAX_ATTEMPTS),
        );
        bindings.insert(
            "__agent_job_status".into(),
            json!(if resource_id.is_some() {
                "awaiting_policy"
            } else {
                "pending"
            }),
        );
        let correction_sql = correction
            .map(|target| target.bind(bindings, &mut revision))
            .unwrap_or_default();
        let guard = lease_guard(lease, &mut variables);
        let admissible = ADMISSIBLE_BASIS.as_str();
        let mutation = format!(
            "{guard}LET $__request = SELECT VALUE request_id FROM agent_request WHERE request_id = $__agent_request_id LIMIT 1; \
             IF array::len($__request) != 1 {{ THROW 'agent request is missing'; }}; \
             LET $__receipt = SELECT VALUE request_id FROM agent_request_item WHERE request_id = $__agent_request_id AND item_index = $__agent_item_index LIMIT 1; \
             IF array::len($__receipt) != 0 {{ THROW 'agent item already committed'; }}; \
             IF array::len($__agent_source_refs) > 0 {{ \
                 IF !({admissible}) {{ THROW 'referenced source is unavailable'; }}; \
             }}; \
             {source_sql}; {correction_sql} \
             FOR $__ref IN $__agent_source_refs {{ CREATE agent_source_dependency SET source_id = $__agent_public_id, target_source_id = $__ref; }}; \
             CREATE agent_request_item SET request_id = $__agent_request_id, item_index = $__agent_item_index, source_id = $__agent_public_id; \
             CREATE type::record('event_projection_job', $__agent_job_id) SET job_id = $__agent_job_id, episode_id = $__agent_episode_id, processing_version = $__agent_job_version, status = $__agent_job_status, attempts = 0, max_attempts = $__agent_job_max_attempts, origin_kind = 'unknown', created_at = $__agent_job_created_at"
        );
        #[cfg(feature = "streamable-http")]
        let write = if let Some(resource_id) = resource_id {
            self.commit_episode_with_event(mutation, variables, revision, resource_id)
                .await
        } else {
            let script = crate::knowledge::revisions::revision_transaction_script_with_affected_ids(
                &mutation,
                "",
                &revision.affected_record_ids_sql,
            );
            self.db.transaction_query(&script, Some(variables)).await
        };
        #[cfg(not(feature = "streamable-http"))]
        let write = {
            let _ = resource_id;
            let script = crate::knowledge::revisions::revision_transaction_script_with_affected_ids(
                &mutation,
                "",
                &revision.affected_record_ids_sql,
            );
            self.db.transaction_query(&script, Some(variables)).await
        };
        if write.is_ok() {
            metrics::counter!(crate::shared::observability::METRIC_AGENT_COMMITS).increment(1);
            crate::observability::record_knowledge_write();
        }
        match self
            .read_agent_item_outcome_index(request_id, index)
            .await?
        {
            Some(outcome) => Ok(outcome),
            None => match write {
                Err(error) => Err(error),
                Ok(()) => Err(MemoryError::Storage(
                    "committed item receipt is missing".into(),
                )),
            },
        }
    }

    /// Persist a terminal rejection without creating a source or revision.
    /// Callers must reserve and authorize the request before this operation or replay.
    pub async fn reject_agent_observation(
        &self,
        request_id: &str,
        item_index: usize,
        rejection: ItemRejection,
    ) -> Result<AgentItemOutcome, MemoryError> {
        self.reject_with_lease(request_id, item_index, rejection, None)
            .await
    }

    pub(in crate::memory) async fn reject_with_lease(
        &self,
        request_id: &str,
        item_index: usize,
        rejection: ItemRejection,
        lease: Option<crate::memory::api::RememberLease<'_>>,
    ) -> Result<AgentItemOutcome, MemoryError> {
        let index = i64::try_from(item_index)
            .map_err(|_| MemoryError::Validation("item index is too large".into()))?;
        if let Some(outcome) = self
            .read_agent_item_outcome_index(request_id, index)
            .await?
        {
            return Ok(outcome);
        }
        if rejection.code.trim().is_empty()
            || rejection.message.trim().is_empty()
            || rejection
                .field
                .as_ref()
                .is_some_and(|field| field.trim().is_empty())
        {
            return Err(MemoryError::Validation(
                "rejection details must not be blank".into(),
            ));
        }
        let mut variables = json!({"request_id":request_id, "item_index":index, "code":rejection.code, "message":rejection.message, "field":rejection.field});
        let guard = lease_guard(lease, &mut variables);
        let sql = "LET $__request = SELECT VALUE request_id FROM agent_request WHERE request_id = $request_id LIMIT 1; \
             IF array::len($__request) != 1 { THROW 'agent request is missing'; }; \
             LET $__receipt = SELECT VALUE request_id FROM agent_request_item WHERE request_id = $request_id AND item_index = $item_index LIMIT 1; \
             IF array::len($__receipt) != 0 { THROW 'agent item already committed'; }; \
             CREATE agent_request_item SET request_id = $request_id, item_index = $item_index, rejection_code = $code, rejection_message = $message, rejection_field = $field ?? NONE";
        let write = self
            .db
            .transaction_query(&format!("{guard}{sql}"), Some(variables))
            .await;

        match self
            .read_agent_item_outcome_index(request_id, index)
            .await?
        {
            Some(outcome) => Ok(outcome),
            None => match write {
                Err(error) => Err(error),
                Ok(()) => Err(MemoryError::Storage(
                    "committed item receipt is missing".into(),
                )),
            },
        }
    }

    /// Read a terminal outcome only after the caller has reauthorized the request.
    pub async fn read_agent_item_outcome(
        &self,
        request_id: &str,
        item_index: usize,
    ) -> Result<Option<AgentItemOutcome>, MemoryError> {
        let index = i64::try_from(item_index)
            .map_err(|_| MemoryError::Validation("item index is too large".into()))?;
        self.read_agent_item_outcome_index(request_id, index).await
    }

    async fn read_agent_item_outcome_index(
        &self,
        request_id: &str,
        item_index: i64,
    ) -> Result<Option<AgentItemOutcome>, MemoryError> {
        let rows = self.db.query(
            "SELECT source_id, rejection_code, rejection_message, rejection_field FROM agent_request_item WHERE request_id = $request_id AND item_index = $item_index LIMIT 1",
            Some(json!({"request_id": request_id, "item_index": item_index})),
        ).await?;
        let rows = rows.as_array().ok_or_else(|| {
            MemoryError::Storage("item receipt lookup returned invalid rows".into())
        })?;
        let Some(row) = rows.first() else {
            return Ok(None);
        };
        let source_id = row.get("source_id").and_then(Value::as_str);
        let code = row.get("rejection_code").and_then(Value::as_str);
        let message = row.get("rejection_message").and_then(Value::as_str);
        let field = row.get("rejection_field").and_then(Value::as_str);
        match (source_id, code, message, field) {
            (Some(source_id), None, None, None) => {
                // A receipt attests a commit. Its caller checks current reference
                // access separately, including when masking a prior success.
                let state = self.db.query(&format!(
                    "SELECT VALUE (withdrawal_revision IS NONE AND {RAW_VISIBLE})
                     FROM agent_source_identity WHERE public_id = $id
                     AND array::len((SELECT VALUE episode_id FROM episode WHERE episode_id = $parent.episode_id LIMIT 1)) = 1 LIMIT 1"
                ), Some(json!({"id":source_id}))).await?;
                match state[0].as_bool() {
                    Some(true) => Ok(Some(AgentItemOutcome::Stored(source_id.to_owned()))),
                    Some(false) => Ok(Some(AgentItemOutcome::Rejected(ItemRejection {
                        code: "source_unavailable".into(),
                        message: "The stored source is unavailable.".into(),
                        field: None,
                    }))),
                    None => Err(MemoryError::Storage(
                        "item receipt points to a missing source".into(),
                    )),
                }
            }
            (None, Some(code), Some(message), field)
                if !code.trim().is_empty() && !message.trim().is_empty() =>
            {
                Ok(Some(AgentItemOutcome::Rejected(ItemRejection {
                    code: code.to_owned(),
                    message: message.to_owned(),
                    field: field.map(str::to_owned),
                })))
            }
            _ => Err(MemoryError::Storage(
                "item receipt has invalid outcome".into(),
            )),
        }
    }

    /// Commit an observation and its change event in the same transaction.
    #[cfg(feature = "streamable-http")]
    pub async fn create_agent_observation_with_event(
        &self,
        record_id: &str,
        public_id: &str,
        content: Value,
        resource_id: &str,
    ) -> Result<Value, MemoryError> {
        self.commit_source(record_id, public_id, content, Some(resource_id))
            .await?;
        self.read_committed_agent_observation(record_id, public_id)
            .await
    }

    /// Create an episode and publish its app invalidation in the same tenant
    /// transaction. This method is used only by the HTTP runtime; stdio keeps
    /// the historical direct-create path because its namespace has no outbox
    /// contract.
    #[cfg(feature = "streamable-http")]
    pub(crate) async fn create_with_event(
        &self,
        record_id: &str,
        content: Value,
        resource_id: &str,
    ) -> Result<(), MemoryError> {
        self.commit_source(record_id, &new_source_id(), content, Some(resource_id))
            .await
    }

    #[cfg(feature = "streamable-http")]
    async fn commit_episode_with_event(
        &self,
        mutation_sql: String,
        variables: Value,
        revision: crate::knowledge::revisions::KnowledgeRevisionMetadata,
        resource_id: &str,
    ) -> Result<(), MemoryError> {
        let mutation =
            crate::platform::persistence::outbox::TenantMutation::new(mutation_sql, variables)?;
        crate::platform::persistence::outbox::commit_revisioned_tenant_mutation_with_event(
            &self.db,
            mutation,
            crate::platform::persistence::outbox::TenantChangeEvent {
                sequence: 0,
                resource_id: resource_id.to_owned(),
                revision: 1,
                change_kind: "episode_created".into(),
                created_at: chrono::Utc::now(),
            },
            revision,
            &self.db.fault_injector,
        )
        .await
    }
}
