use super::{
    ACTIVE_SUPPORT, CLAIM_VALID_AT, FACT_AT_REVISION, PROJECTION_AT_REVISION, READABLE_CLAIM,
    REVISION_VISIBLE_CLAIM, RelationClaim, SurrealClaimStore, TemporalCounterpartFact,
    TemporalRelationReadStore, eligible_relation, revision_visible_fact_ids,
};
use crate::error::MemoryError;
use crate::knowledge::api::ReadRevision;
use crate::knowledge::queries::READABLE_TAGS;
use crate::models::FactId;
use crate::models::claim::{Claim, ClaimRelation};
use async_trait::async_trait;

#[async_trait]
impl TemporalRelationReadStore for SurrealClaimStore {
    async fn claims_by_facts_at(
        &self,
        fact_ids: &[FactId],
        cutoff: &str,
        known_revision: Option<ReadRevision>,
        allowed_tags: Option<&[String]>,
        limit: usize,
    ) -> Result<Vec<Claim>, MemoryError> {
        if fact_ids.is_empty() || limit == 0 {
            return Ok(vec![]);
        }
        let ids = fact_ids.iter().map(ToString::to_string).collect::<Vec<_>>();
        let transaction_visibility = if known_revision.is_some() {
            REVISION_VISIBLE_CLAIM.clone()
        } else {
            "(t_ingested IS NONE OR t_ingested IS NULL OR t_ingested <= type::datetime($cutoff)) \
             AND (t_invalid_ingested IS NONE OR t_invalid_ingested IS NULL OR t_invalid_ingested > type::datetime($cutoff))".to_string()
        };
        let support = ACTIVE_SUPPORT.as_str();
        let readable_claim = READABLE_CLAIM.as_str();
        let sql = format!(
            "SELECT * FROM claim WHERE source_fact_id IN $fact_ids \
             AND {support} AND ({transaction_visibility}) \
             AND {CLAIM_VALID_AT} AND {readable_claim} \
             ORDER BY source_fact_id ASC, claim_id ASC LIMIT $limit"
        );
        let result = self
            .db
            .query(
                &sql,
                Some(serde_json::json!({
                    "fact_ids": ids,
                    "cutoff": cutoff,
                    "known_revision": known_revision.map(|r|r.number),
                    "include_unversioned":known_revision.is_some_and(|r|r.include_unversioned),
                    "allowed_tags": allowed_tags,
                    "limit": limit,
                })),
            )
            .await?;
        Self::deserialize_vec(result)
            .into_iter()
            .map(|value| {
                serde_json::from_value(value)
                    .map_err(|error| MemoryError::Storage(format!("claim deser: {error}")))
            })
            .collect()
    }

    async fn claims_by_ids_at(
        &self,
        claim_ids: &[String],
        cutoff: &str,
        known_revision: Option<ReadRevision>,
        allowed_tags: Option<&[String]>,
        limit: usize,
    ) -> Result<Vec<RelationClaim>, MemoryError> {
        if claim_ids.is_empty() || limit == 0 {
            return Ok(vec![]);
        }
        let transaction_visibility = if known_revision.is_some() {
            REVISION_VISIBLE_CLAIM.clone()
        } else {
            "(t_ingested IS NONE OR t_ingested IS NULL OR t_ingested <= type::datetime($cutoff)) \
             AND (t_invalid_ingested IS NONE OR t_invalid_ingested IS NULL OR t_invalid_ingested > type::datetime($cutoff))".to_string()
        };
        let support = ACTIVE_SUPPORT.as_str();
        let readable_claim = READABLE_CLAIM.as_str();
        let sql = format!(
            "SELECT *, array::len((SELECT VALUE public_id FROM agent_source_identity
                WHERE episode_id = $parent.source_episode_id AND array::len((SELECT VALUE source_id
                    FROM agent_source_dependency WHERE source_id = $parent.public_id LIMIT 1)) > 0 LIMIT 1)) > 0 AS derived
             FROM claim WHERE claim_id IN $claim_ids \
             AND {support} AND ({transaction_visibility}) \
             AND {CLAIM_VALID_AT} AND {readable_claim} \
             ORDER BY claim_id ASC LIMIT $limit"
        );
        let result = self
            .db
            .query(
                &sql,
                Some(serde_json::json!({
                    "claim_ids": claim_ids,
                    "cutoff": cutoff,
                    "known_revision": known_revision.map(|r|r.number),
                    "include_unversioned":known_revision.is_some_and(|r|r.include_unversioned),
                    "allowed_tags": allowed_tags,
                    "limit": limit,
                })),
            )
            .await?;
        Self::deserialize_vec(result)
            .into_iter()
            .map(|value| {
                serde_json::from_value(value)
                    .map_err(|error| MemoryError::Storage(format!("claim deser: {error}")))
            })
            .collect()
    }

    async fn relations_by_claim_ids_at(
        &self,
        claim_ids: &[String],
        cutoff: &str,
        known_revision: Option<ReadRevision>,
        allowed_tags: Option<&[String]>,
        limit: usize,
    ) -> Result<Vec<ClaimRelation>, MemoryError> {
        if claim_ids.is_empty() || limit == 0 {
            return Ok(vec![]);
        }
        let transaction_visibility = if known_revision.is_some() {
            let facts = revision_visible_fact_ids();
            format!(
                "{PROJECTION_AT_REVISION} \
                 AND (closed_revision IS NONE OR closed_revision > $known_revision \
                      OR (left_fact_id IN ({facts}) \
                          AND right_fact_id IN ({facts})))"
            )
        } else {
            "(t_ingested IS NONE OR t_ingested IS NULL OR t_ingested <= type::datetime($cutoff)) \
             AND (t_invalid_ingested IS NONE OR t_invalid_ingested IS NULL OR t_invalid_ingested > type::datetime($cutoff))".to_string()
        };
        let active = if known_revision.is_some() {
            "corrected_by IS NONE OR closed_revision > $known_revision"
        } else {
            "corrected_by IS NONE OR t_invalid_ingested > type::datetime($cutoff)"
        };
        let readable_claim = READABLE_CLAIM.as_str();
        let endpoints = eligible_relation(&format!("({active}) AND {readable_claim}"));
        // A scheduled successor may already be known. Exclude its relation before
        // LIMIT until the change takes effect. An absent counterpart alone is
        // insufficient evidence of a future change (it might be restricted).
        let sql = format!(
            "SELECT * FROM claim_relation \
             WHERE (left_claim_id IN $claim_ids OR right_claim_id IN $claim_ids) \
             AND ({transaction_visibility}) AND {READABLE_TAGS} AND {endpoints} \
             AND (outcome != 'supersession' OR successor_claim_id IS NONE \
                  OR array::len((SELECT VALUE claim_id FROM type::record('claim', string::slice($parent.successor_claim_id, 6)) \
                       WHERE claim_id = $parent.successor_claim_id AND valid_from > type::datetime($cutoff))) = 0) \
             ORDER BY claim_relation_id ASC LIMIT $limit"
        );
        let result = self
            .db
            .query(
                &sql,
                Some(serde_json::json!({
                    "claim_ids": claim_ids,
                    "cutoff": cutoff,
                    "known_revision": known_revision.map(|r|r.number),
                    "include_unversioned":known_revision.is_some_and(|r|r.include_unversioned),
                    "allowed_tags": allowed_tags,
                    "limit": limit,
                })),
            )
            .await?;
        Self::deserialize_vec(result)
            .into_iter()
            .map(|value| {
                serde_json::from_value(value)
                    .map_err(|error| MemoryError::Storage(format!("relation deser: {error}")))
            })
            .collect()
    }

    async fn facts_by_ids_at(
        &self,
        fact_ids: &[String],
        cutoff: &str,
        known_revision: Option<ReadRevision>,
        allowed_tags: Option<&[String]>,
        limit: usize,
    ) -> Result<Vec<TemporalCounterpartFact>, MemoryError> {
        if fact_ids.is_empty() || limit == 0 {
            return Ok(vec![]);
        }
        let sql = if known_revision.is_some() {
            format!(
                "SELECT fact_id, policy_tags FROM fact WHERE fact_id IN $fact_ids AND {READABLE_TAGS} \
             AND {FACT_AT_REVISION}
             ORDER BY fact_id ASC LIMIT $limit"
            )
        } else {
            let visibility = crate::shared::temporal::visibility_clause("$cutoff");
            format!(
                "SELECT fact_id, policy_tags FROM fact WHERE fact_id IN $fact_ids AND {READABLE_TAGS} AND {visibility} ORDER BY fact_id ASC LIMIT $limit"
            )
        };
        let result = self
            .db
            .query(
                &sql,
                Some(serde_json::json!({
                    "fact_ids": fact_ids,
                    "cutoff": cutoff,
                    "known_revision": known_revision.map(|r|r.number),
                    "include_unversioned":known_revision.is_some_and(|r|r.include_unversioned),
                    "allowed_tags": allowed_tags,
                    "limit": limit,
                })),
            )
            .await?;
        Self::deserialize_vec(result)
            .into_iter()
            .map(|value| {
                serde_json::from_value(value).map_err(|error| {
                    MemoryError::Storage(format!("counterpart metadata deser: {error}"))
                })
            })
            .collect()
    }
}
