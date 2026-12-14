use super::{ACTIVE_SUPPORT, stable_assertion_key};
use crate::error::MemoryError;
use crate::models::claim::Claim;
use crate::storage::BoundDbClient;
use serde_json::Value;

/// Resolve an immutable projection, then recheck its access dependencies both
/// at commit and before disclosing the winning attempt (including on replay).
pub(crate) async fn withdraw_assertion(
    db: &BoundDbClient,
    public: &str,
    reason: &str,
    tags: &[String],
    attempt: &str,
    processing_version: i64,
) -> Result<Value, MemoryError> {
    use serde_json::json;
    let links = db.query(
        "SELECT VALUE claim_id FROM agent_assertion_projection WHERE public_id = $public ORDER BY claim_id LIMIT 1",
        Some(json!({"public":public}))).await?;
    let Some(id) = links[0].as_str() else {
        return Ok(json!([]));
    };
    let Some(key) = id.strip_prefix("claim:").filter(|s| !s.is_empty()) else {
        return Ok(json!([]));
    };
    let rows = db.query("SELECT *, (SELECT VALUE assertion_key FROM agent_assertion_identity WHERE public_id = $public LIMIT 1)[0] AS basis
        FROM type::record('claim', $key) WHERE claim_id = $id", Some(json!({"key":key,"id":id,"public":public}))).await?;
    let Some(row) = rows.get(0) else {
        return Ok(json!([]));
    };
    let claim: Claim = serde_json::from_value(row.clone())
        .map_err(|_| MemoryError::Storage("invalid withdrawal target".into()))?;
    if claim.namespace != db.namespace() || row["basis"] != stable_assertion_key(&claim)? {
        return Ok(json!([]));
    }
    let (Some(episode), Some(fact)) = (
        claim.source_episode_id.as_ref().strip_prefix("episode:"),
        claim.source_fact_id.as_ref().strip_prefix("fact:"),
    ) else {
        return Ok(json!([]));
    };
    let vars = json!({
        "public":public,"id_key":key,"projection":id,"basis":row["basis"],"tags":tags,
        "episode_key":episode,"fact_key":fact,"episode":claim.source_episode_id,"fact":claim.source_fact_id,
        "subject":claim.subject_key,"dimension":claim.comparison_key_hash,
        "reason":reason,"attempt":attempt,"version":processing_version,
        "__knowledge_revision_key":format!("claim_withdrawn:{public}"),
        "__knowledge_revision_kind":"claim_withdrawn","__knowledge_revision_record_id":public
    });
    let authorized = |lock: &str| {
        let visible = "(policy_tags IS NONE OR policy_tags IS NULL OR policy_tags = [] OR policy_tags CONTAINSANY $tags)";
        format!("array::len((SELECT VALUE episode_id FROM type::record('episode',$episode_key)
            WHERE episode_id = $episode AND {visible} {lock})) = 1
            AND array::len((SELECT VALUE fact_id FROM type::record('fact',$fact_key)
            WHERE fact_id = $fact AND source_episode = $episode AND {visible} {lock})) = 1
            AND array::len((SELECT VALUE claim_id FROM type::record('claim',$id_key)
            WHERE claim_id = $projection AND source_episode_id = $episode AND source_fact_id = $fact
            AND subject_key = $subject AND comparison_key_hash = $dimension AND {visible} {lock})) = 1
            AND (SELECT VALUE assertion_key FROM agent_assertion_identity WHERE public_id = $public LIMIT 1) = [$basis]
            AND (SELECT VALUE public_id FROM agent_assertion_projection WHERE claim_id = $projection LIMIT 1) = [$public]")
    };
    let revision = crate::knowledge::revisions::revision_transaction_script(
        "CREATE type::record('agent_claim_withdrawal',$public) SET source_episode_id = $episode,
         subject_key = $subject, comparison_key_hash = $dimension, reason = $reason,
         attempt = $attempt, revision = $__knowledge_revision, withdrawn_at = $__recorded_at;
         UPDATE event_projection_job SET status = 'withdrawn', lease_owner = NONE, lease_expires_at = NONE
           WHERE episode_id = $episode AND processing_version = $version AND event_id IS NONE",
        "",
    );
    db.transaction_query(
        &format!("IF {} {{ {revision} }}", authorized("FOR UPDATE")),
        Some(vars.clone()),
    )
    .await?;
    db.query(
        &format!(
            "SELECT VALUE attempt FROM type::record('agent_claim_withdrawal',$public) WHERE {}",
            authorized("")
        ),
        Some(vars),
    )
    .await
}

/// A single immutable projection identified by the public assertion and its
/// verified original source. Only Knowledge constructs this mutation.
pub(crate) struct CorrectionTarget {
    vars: serde_json::Map<String, Value>,
    pub(crate) start: chrono::DateTime<chrono::Utc>,
}

impl CorrectionTarget {
    const LINKS: &str = "SELECT VALUE claim_id FROM agent_assertion_projection WHERE public_id = $__correction_id LIMIT 2";
    const FACT: &str = "SELECT VALUE fact_id FROM type::record('fact', $__prior_fact_key)
        WHERE fact_id = $__prior_fact AND source_episode = $__prior_episode
        AND policy_tags = [] AND t_invalid IS NONE AND t_invalid_ingested IS NONE";
    const SOURCE: &str = "SELECT VALUE content FROM type::record('episode', $__prior_episode_key) WHERE episode_id = $__prior_episode
        AND source_lineage = $__lineage AND policy_tags = [] AND archived_at IS NONE
        AND (status IS NONE OR status = 'active')
        AND array::len((SELECT VALUE public_id FROM agent_source_identity WHERE episode_id = $__prior_episode
                        AND withdrawal_revision IS NOT NONE LIMIT 1)) = 0";

    pub(crate) async fn resolve(
        db: &BoundDbClient,
        public_id: &str,
        lineage: &str,
        content: &str,
        start: Option<chrono::DateTime<chrono::Utc>>,
        replay: Option<&str>,
    ) -> Result<Option<Self>, MemoryError> {
        if lineage.trim().is_empty() || !public_id.starts_with("claim_") {
            return Ok(None);
        }
        let mut vars = serde_json::Map::new();
        vars.insert("__correction_id".into(), Value::from(public_id));
        vars.insert("__lineage".into(), Value::from(lineage));
        let ids = db
            .query(Self::LINKS, Some(Value::Object(vars.clone())))
            .await?;
        let Some([Value::String(id)]) = ids.as_array().map(Vec::as_slice) else {
            return Ok(None);
        };
        let Some(key) = id.strip_prefix("claim:").filter(|k| !k.is_empty()) else {
            return Ok(None);
        };
        vars.insert("__prior_key".into(), Value::from(key));
        vars.insert("__prior_id".into(), Value::from(id.as_str()));
        vars.insert("__prior_receipt".into(), serde_json::json!(replay));
        let support = ACTIVE_SUPPORT.as_str();
        let rows=db.query(&format!("SELECT *, (SELECT VALUE assertion_key FROM agent_assertion_identity WHERE public_id = $__correction_id LIMIT 1)[0] AS basis
             FROM type::record('claim', $__prior_key)
             WHERE claim_id = $__prior_id AND source_lineage = $__lineage AND policy_tags = [] AND known_revision IS NOT NONE
             AND ((closed_revision IS NONE AND t_invalid_ingested IS NONE AND corrected_by IS NONE)
                 OR ($__prior_receipt IS NOT NULL AND corrected_by = $__prior_receipt)) AND {support}"),Some(Value::Object(vars.clone()))).await?;
        let Some(row) = rows.get(0) else {
            return Ok(None);
        };
        let claim: Claim = serde_json::from_value(row.clone())
            .map_err(|_| MemoryError::Storage("invalid correction target".into()))?;
        if row["basis"] != stable_assertion_key(&claim)? || claim.namespace != db.namespace() {
            return Ok(None);
        }
        let Some(valid_from) = claim.valid_from else {
            return Ok(None);
        };
        if start.is_some_and(|t| t != valid_from) || claim.valid_to.is_some() {
            return Ok(None);
        }
        let (Some(episode), Some(fact)) = (
            claim.source_episode_id.as_ref().strip_prefix("episode:"),
            claim.source_fact_id.as_ref().strip_prefix("fact:"),
        ) else {
            return Ok(None);
        };
        vars.insert("__prior_episode_key".into(), Value::from(episode));
        vars.insert("__prior_fact_key".into(), Value::from(fact));
        vars.insert(
            "__prior_fact".into(),
            serde_json::json!(claim.source_fact_id),
        );
        vars.insert(
            "__prior_episode".into(),
            serde_json::json!(claim.source_episode_id),
        );
        vars.insert("__prior_revision".into(), row["known_revision"].clone());
        vars.insert("__prior_basis".into(), row["basis"].clone());
        let originals = db
            .query(
                &format!("{} AND array::len(({})) = 1", Self::SOURCE, Self::FACT),
                Some(Value::Object(vars.clone())),
            )
            .await?;
        let Some(original) = originals.get(0).and_then(Value::as_str) else {
            return Ok(None);
        };
        if !crate::knowledge::api::matches_correction_slot(&claim, original, content) {
            return Ok(None);
        }
        vars.insert("__prior_text".into(), Value::from(original));
        Ok(Some(Self {
            vars,
            start: valid_from,
        }))
    }

    pub(crate) fn bind(
        self,
        bindings: &mut serde_json::Map<String, Value>,
        revision: &mut crate::knowledge::revisions::KnowledgeRevisionMetadata,
    ) -> String {
        bindings.extend(self.vars);
        revision.affected_record_ids_sql = "[$__knowledge_revision_record_id, $__prior_id]".into();
        let support = ACTIVE_SUPPORT.as_str();
        format!("LET $__links = ({}); LET $__originals = ({} FOR UPDATE); LET $__facts = ({} FOR UPDATE);
             IF $__facts != [$__prior_fact] OR $__links != [$__prior_id] OR $__originals != [$__prior_text]
                OR (SELECT VALUE assertion_key FROM agent_assertion_identity WHERE public_id = $__correction_id LIMIT 1) != [$__prior_basis]
                {{ THROW 'correction target unavailable'; }};
             LET $__corrected = UPDATE type::record('claim', $__prior_key)
               SET corrected_by = $__agent_public_id, closed_revision = $__knowledge_revision, t_invalid_ingested = $__recorded_at
               WHERE claim_id = $__prior_id AND known_revision = $__prior_revision AND source_episode_id = $__prior_episode
                 AND source_lineage = $__lineage AND policy_tags = [] AND closed_revision IS NONE AND t_invalid_ingested IS NONE AND corrected_by IS NONE AND {support} RETURN claim_id;
             IF array::len($__corrected) != 1 {{ THROW 'correction target unavailable'; }};",Self::LINKS,Self::SOURCE,Self::FACT)
    }
}
