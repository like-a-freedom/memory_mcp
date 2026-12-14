use super::{SurrealClaimStore, is_already_exists_error};
use crate::error::MemoryError;
use crate::models::claim::Claim;
use serde_json::Value;

use sha2::{Digest, Sha256};

/// A conservative identity for the same attributed assertion across projection versions.
/// Changes in evidence, interpretation, scope or time deliberately produce a different key.
pub(super) fn stable_assertion_key(claim: &Claim) -> Result<String, MemoryError> {
    if claim.derivation.source_fact_id != claim.source_fact_id
        || claim.derivation.source_episode_id != claim.source_episode_id
        || claim.derivation.extractor_fingerprint != claim.extractor_fingerprint
    {
        return Err(MemoryError::Storage("inconsistent claim derivation".into()));
    }
    let mut basis = serde_json::json!({
        "version": 1,
        "source_fact_id": claim.source_fact_id,
        "source_episode_id": claim.source_episode_id,
        "namespace": claim.namespace,
        "scope": claim.scope,
        "project": claim.project,
        "project_identity": claim.project_identity,
        "policy_tags": claim.policy_tags,
        "schema_family": claim.schema_family,
        "schema_version": claim.schema_version,
        "subject_key": claim.subject_key,
        "comparison_key": claim.comparison_key,
        "qualifiers": claim.qualifiers,
        "value": claim.value,
        "cardinality": claim.cardinality,
        "observed_at": claim.observed_at,
        "valid_from": claim.valid_from,
        "valid_to": claim.valid_to,
        "validity_source": claim.validity_source,
        "source_lineage": claim.source_lineage,
        "source_span": claim.source_span,
    });
    basis.sort_all_objects();
    Ok(format!(
        "v1:{}",
        hex::encode(Sha256::digest(basis.to_string().as_bytes()))
    ))
}

impl SurrealClaimStore {
    const IDENTITY_SQL: &str = "\
            FOR $mapping IN $__assertion_mappings { LET $__assertion_claim = SELECT VALUE claim_id FROM type::record('claim', $mapping.record_key); \
            IF array::len($__assertion_claim) != 1 OR $__assertion_claim[0] != $mapping.claim_id { THROW 'claim projection is unavailable'; }; \
            LET $__assertion_matches = SELECT VALUE public_id FROM agent_assertion_identity WHERE assertion_key = $mapping.key LIMIT 1; \
            IF array::len($__assertion_matches) = 0 { \
                CREATE agent_assertion_identity SET public_id = $mapping.new_id, assertion_key = $mapping.key; \
            }; \
            LET $__assertion_identity = SELECT VALUE public_id FROM agent_assertion_identity WHERE assertion_key = $mapping.key LIMIT 1; \
            IF array::len($__assertion_identity) != 1 { THROW 'assertion identity is unavailable'; }; \
            LET $__assertion_link = SELECT VALUE public_id FROM agent_assertion_projection WHERE claim_id = $mapping.claim_id LIMIT 1; \
            IF array::len($__assertion_link) = 0 { \
                CREATE agent_assertion_projection SET claim_id = $mapping.claim_id, public_id = $__assertion_identity[0]; \
            } ELSE { \
                IF $__assertion_link[0] != $__assertion_identity[0] { THROW 'claim projection identity conflict'; }; \
            }; };";

    fn assertion_mapping(claim_id: &str, key: &str) -> Result<Value, MemoryError> {
        let record_key = claim_id
            .strip_prefix("claim:")
            .filter(|id| !id.is_empty())
            .ok_or_else(|| {
                MemoryError::Storage("claim projection has an invalid record id".into())
            })?;
        Ok(serde_json::json!({
            "key":key, "claim_id":claim_id, "record_key":record_key,
            "new_id":format!("claim_{}", uuid::Uuid::new_v4().simple())
        }))
    }

    pub(crate) async fn map_existing_assertions(&self, journal: bool) -> Result<(), MemoryError> {
        let mut after = None::<String>;
        loop {
            let sql = if after.is_some() {
                "SELECT *, record::id(id) AS record_key FROM claim WHERE id > type::record('claim', $after) ORDER BY id LIMIT 128"
            } else {
                "SELECT *, record::id(id) AS record_key FROM claim ORDER BY id LIMIT 128"
            };
            let page = self
                .db
                .query(sql, Some(serde_json::json!({"after":after})))
                .await?;
            let Value::Array(rows) = page else {
                return Err(MemoryError::Storage("invalid claim page".into()));
            };
            if rows.is_empty() {
                return Ok(());
            }
            let mut mappings = Vec::with_capacity(rows.len());
            for mut row in rows {
                let Value::String(key) = row["record_key"].take() else {
                    return Err(MemoryError::Storage("unsupported claim key".into()));
                };
                let claim: Claim = serde_json::from_value(row)
                    .map_err(|_| MemoryError::Storage("invalid historical claim".into()))?;
                if key.is_empty() || claim.claim_id.as_ref() != format!("claim:{key}") {
                    return Err(MemoryError::Storage("claim identity mismatch".into()));
                }
                mappings.push(Self::assertion_mapping(
                    claim.claim_id.as_ref(),
                    &stable_assertion_key(&claim)?,
                )?);
                after = Some(key);
            }
            self.db
                .commit_mapping_page(
                    journal,
                    "claim",
                    after.as_deref(),
                    Self::IDENTITY_SQL,
                    serde_json::json!({"__assertion_mappings":mappings}),
                )
                .await?;
        }
    }

    /// Keep a projection and its stable public identity in the same commit.
    pub(super) async fn persist_claim(&self, claim: &Claim) -> Result<(), MemoryError> {
        let key = stable_assertion_key(claim)?;
        let claim_id = claim.claim_id.as_ref();
        let content = Self::serialize(claim)?;
        let (mutation, mut vars, _) = crate::knowledge::revisions::prepare_create(
            claim_id,
            content,
            crate::knowledge::queries::CLAIM_TEMPORAL_FIELDS,
            crate::knowledge::revisions::KnowledgeRevisionKind::Claim,
        )?;
        let bindings = vars.as_object_mut().ok_or_else(|| {
            MemoryError::Storage("claim projection bindings are not an object".into())
        })?;
        bindings.insert(
            "__assertion_mappings".into(),
            Value::Array(vec![Self::assertion_mapping(claim_id, &key)?]),
        );

        if self.claim_matches_existing(claim_id, &key).await? {
            return self
                .db
                .transaction_query(Self::IDENTITY_SQL, Some(vars))
                .await;
        }

        let revision_sql = crate::knowledge::revisions::revision_transaction_script(&mutation, "");
        let script = format!("{revision_sql}; {}", Self::IDENTITY_SQL);
        match self.db.transaction_query(&script, Some(vars.clone())).await {
            Ok(()) => Ok(()),
            Err(error) if is_already_exists_error(&error) => {
                if self.claim_matches_existing(claim_id, &key).await? {
                    self.db
                        .transaction_query(Self::IDENTITY_SQL, Some(vars))
                        .await
                } else {
                    Err(error)
                }
            }
            Err(error) => Err(error),
        }
    }

    async fn claim_matches_existing(&self, claim_id: &str, key: &str) -> Result<bool, MemoryError> {
        let Some(value) = self.db.select_one(claim_id).await? else {
            return Ok(false);
        };
        let existing: Claim = serde_json::from_value(value).map_err(|error| {
            MemoryError::Storage(format!("existing claim deserialization: {error}"))
        })?;
        if existing.claim_id.as_ref() != claim_id || stable_assertion_key(&existing)? != key {
            return Err(MemoryError::Conflict(
                "claim projection identity conflict".into(),
            ));
        }
        Ok(true)
    }
}
