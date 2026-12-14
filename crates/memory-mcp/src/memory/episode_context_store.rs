//! Memory-owned episode reads for context assembly.
//!
//! Memory owns the episode lifecycle, so the episode reads the
//! retrieval pipeline performs belong here rather than in the
//! knowledge store. Literal-substring fallback candidates use a first-hit
//! union before full payload hydration.
//!
//! `select_episodes_via_entity` is the deliberate exception: it joins
//! `episode`, `fact` and `edge`, so it spans two owners. It is kept
//! here with its reasoning recorded rather than split on a table
//! boundary that would be arbitrary. See
//! `docs/architecture/decisions/0001-typed-record-accessors.md`.

use crate::memory::queries::{
    build_select_episodes_by_ids_query_with_access, build_select_fact_ids_via_entity_query,
    build_select_source_episodes_via_facts_query_with_access,
};
use crate::shared::record::split_record_id;
use crate::storage::table_scope::{MemoryTables, ReleaseOwnedTable};
use std::sync::Arc;

use serde_json::{Value, json};

use crate::error::MemoryError;
use crate::storage::{BoundDbClient, DbClient};

const SOURCE_CONTEXT_ANCHOR_LIMIT: usize = 50;
pub(crate) struct EntityLinkedEpisode {
    pub(crate) episode: Value,
    pub(crate) matched_entity_ids: Vec<String>,
    pub(crate) extracted_entity_ids: Vec<String>,
}

pub(crate) const SOURCE_CONTEXT_RADIUS: i64 = 4;
const SOURCE_CONTEXT_EPISODE_LIMIT: i64 =
    (SOURCE_CONTEXT_ANCHOR_LIMIT * (SOURCE_CONTEXT_RADIUS as usize * 2 + 1)) as i64;
const EPISODE_CONTEXT_PROJECTION: &str = "episode_id, source_type, source_id, content, t_ref, t_ingested, scope, visibility_scope, policy_tags, source_lineage, source_group, source_position";

#[derive(Debug, Clone)]
struct SourcePositionWindow {
    group: String,
    first: i64,
    last: i64,
}

enum SourceView {
    Evidence,
    Recall(Option<i64>),
}

// Follow the existing fact_source_episode and claim_source_projection_idx
// keys in one batch. Never emit an unredacted episode as a corrected answer.
static RECALL_BLOCKED: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    format!(
        "RETURN array::union(({}), (SELECT VALUE source_episode_id FROM claim
            WHERE source_fact_id IN (SELECT VALUE fact_id FROM fact WHERE source_episode IN $candidates.episode_id)
            AND corrected_by IS NOT NONE AND ($known_revision IS NULL OR closed_revision <= $known_revision)))",
        super::episode_store::WITHHELD_SOURCES.as_str()
    )
});

/// Read-side store for the `episode` table during context assembly.
#[derive(Clone)]
pub struct EpisodeContextStore {
    db: BoundDbClient,
}

impl EpisodeContextStore {
    pub fn new(db: Arc<dyn DbClient>, namespace: impl Into<String>) -> Self {
        Self {
            db: BoundDbClient::new(db, namespace),
        }
    }

    pub(crate) fn from_bound(db: BoundDbClient) -> Self {
        Self { db }
    }

    pub(crate) async fn retain_visible_sources<T>(
        &self,
        candidates: &mut Vec<T>,
        access: &crate::models::AccessPayload,
        source: impl Fn(&T) -> &str,
    ) -> Result<(), MemoryError> {
        self.retain_sources(candidates, access, SourceView::Evidence, source)
            .await
    }

    /// Correction closes knowledge from its commit onward. Withdrawal
    /// remains current even when the requested knowledge revision is old.
    pub(super) async fn retain_recall_sources<T>(
        &self,
        candidates: &mut Vec<T>,
        access: &crate::models::AccessPayload,
        known_revision: Option<i64>,
        source: impl Fn(&T) -> &str,
    ) -> Result<(), MemoryError> {
        self.retain_sources(
            candidates,
            access,
            SourceView::Recall(known_revision),
            source,
        )
        .await
    }

    async fn retain_sources<T>(
        &self,
        candidates: &mut Vec<T>,
        access: &crate::models::AccessPayload,
        view: SourceView,
        source: impl Fn(&T) -> &str,
    ) -> Result<(), MemoryError> {
        let withheld = self
            .blocked_sources(candidates.iter().map(&source), access, view)
            .await?;
        candidates.retain(|candidate| !withheld.contains(source(candidate)));
        Ok(())
    }

    pub(super) async fn withheld_sources<'a>(
        &self,
        sources: impl Iterator<Item = &'a str>,
        access: &crate::models::AccessPayload,
    ) -> Result<std::collections::HashSet<String>, MemoryError> {
        self.blocked_sources(sources, access, SourceView::Evidence)
            .await
    }

    async fn blocked_sources<'a>(
        &self,
        sources: impl Iterator<Item = &'a str>,
        access: &crate::models::AccessPayload,
        view: SourceView,
    ) -> Result<std::collections::HashSet<String>, MemoryError> {
        use std::collections::{BTreeSet, HashSet};
        let (query, known_revision) = match view {
            SourceView::Evidence => (super::episode_store::WITHHELD_SOURCES.as_str(), None),
            SourceView::Recall(revision) => (RECALL_BLOCKED.as_str(), revision),
        };
        let ids = sources.filter(|id| !id.is_empty()).collect::<BTreeSet<_>>();
        let mut withheld = HashSet::new();
        for chunk in ids.into_iter().collect::<Vec<_>>().chunks(250) {
            let inputs = chunk
                .iter()
                .map(|id| json!({"episode_id":id}))
                .collect::<Vec<_>>();
            let vars = json!({
                "known_revision": known_revision,
                "candidates": inputs,
                "allowed_tags": access.allowed_tags.as_deref().unwrap_or_default()
            });
            let rows = self.db.query(query, Some(vars)).await?;
            let blocked: Vec<String> = serde_json::from_value(rows)
                .map_err(|_| MemoryError::Storage("invalid source visibility selection".into()))?;
            withheld.extend(blocked);
        }
        Ok(withheld)
    }

    /// Full scan of the `episode` table.
    ///
    /// Owner-named, so a caller cannot name a table.
    pub async fn scan_episodes(&self) -> Result<Vec<Value>, MemoryError> {
        self.db.select_table(MemoryTables::table("episode")).await
    }

    /// Episode fields consumed by the facets view, including the parser's
    /// required fields so malformed historical rows keep the same behavior.
    pub async fn select_facet_inputs(&self) -> Result<Vec<Value>, MemoryError> {
        let sql = format!("SELECT {EPISODE_CONTEXT_PROJECTION}, project FROM episode");
        self.db.query_rows(&sql, None).await
    }

    /// Episode contents matching a query, bi-temporally scoped.
    pub async fn select_episodes_by_content(
        &self,
        cutoff: &str,
        query: Option<&str>,
        limit: i32,
    ) -> Result<Vec<Value>, MemoryError> {
        let (sql, vars) =
            crate::memory::queries::build_select_episodes_by_content_query(cutoff, query, limit);
        self.db.query_rows(&sql, Some(vars)).await
    }

    /// Bounded source evidence from the latest visible extraction of each
    /// episode. Membership is not a canonical fact or a current-state claim.
    pub(crate) async fn select_episodes_by_extracted_entities(
        &self,
        entity_ids: &[String],
        cutoff: &str,
        limit: i32,
    ) -> Result<Vec<EntityLinkedEpisode>, MemoryError> {
        if entity_ids.is_empty() {
            return Ok(Vec::new());
        }
        let projections = self
            .db
            .query_rows(
                "SELECT episode_id, entity_ids, id, t_ingested FROM entity_extraction_projection WHERE \
             entity_ids CONTAINSANY $entities AND t_ingested <= type::datetime($cutoff) \
             AND id = (SELECT id, t_ingested FROM entity_extraction_projection \
                 WHERE episode_id = $parent.episode_id AND t_ingested <= type::datetime($cutoff) \
                 ORDER BY t_ingested DESC, id DESC LIMIT 1)[0].id \
             ORDER BY t_ingested DESC, id DESC LIMIT $limit",
                Some(json!({"entities":entity_ids,"cutoff":cutoff,"limit":limit})),
            )
            .await?;
        let episode_ids = projections
            .iter()
            .filter_map(|row| row.get("episode_id"))
            .cloned()
            .collect::<Vec<_>>();
        if episode_ids.is_empty() {
            return Ok(Vec::new());
        }
        let episodes = self
            .db
            .query_rows(
                "SELECT * FROM episode WHERE episode_id IN $episodes \
             AND t_ref <= type::datetime($cutoff) \
             AND (t_ingested IS NONE OR t_ingested <= type::datetime($cutoff)) \
             ORDER BY t_ref DESC, episode_id ASC LIMIT $limit",
                Some(json!({"episodes":episode_ids,"cutoff":cutoff,"limit":limit})),
            )
            .await?;
        Ok(episodes
            .into_iter()
            .map(|episode| {
                let id = episode.get("episode_id").and_then(Value::as_str);
                let extracted_entity_ids: Vec<String> = projections
                    .iter()
                    .find(|row| row.get("episode_id").and_then(Value::as_str) == id)
                    .and_then(|row| row.get("entity_ids"))
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect();
                let matched_entity_ids = extracted_entity_ids
                    .iter()
                    .filter(|id| entity_ids.contains(id))
                    .cloned()
                    .collect();
                EntityLinkedEpisode {
                    episode,
                    matched_entity_ids,
                    extracted_entity_ids,
                }
            })
            .collect())
    }

    /// Selects committed episode content at an exact knowledge revision.
    /// The extra row indicates that the bounded candidate scan was truncated.
    pub(crate) async fn select_episodes_at_revision(
        &self,
        valid_at: &str,
        known_revision: i64,
        query: Option<&str>,
        limit: i32,
        allowed_tags: Option<&[String]>,
    ) -> Result<(Vec<Value>, bool), MemoryError> {
        let requested_limit = limit.clamp(1, 250);
        let (sql, vars) = crate::memory::queries::build_select_episodes_at_revision_query(
            valid_at,
            known_revision,
            query,
            requested_limit + 1,
            allowed_tags,
        );
        let mut rows = self.db.query_rows(&sql, Some(vars)).await?;
        let truncated = rows.len() > requested_limit as usize;
        rows.truncate(requested_limit as usize);
        Ok((rows, truncated))
    }

    /// First-hit union of independently limited literal-substring candidates.
    /// Each complete payload is hydrated only once, after the original term cap.
    pub async fn select_episode_candidates(
        &self,
        cutoff: &str,
        terms: &[String],
        limit_per_term: i32,
        already_seen: &[String],
    ) -> Result<Vec<Value>, MemoryError> {
        const MAX_TERMS_PER_RPC: usize = 8;
        let mut candidates = Vec::new();
        let mut seen = already_seen.to_vec();
        for batch in terms.chunks(MAX_TERMS_PER_RPC) {
            let (sql, vars) = crate::memory::queries::build_select_episode_candidate_batch_query(
                cutoff,
                batch,
                limit_per_term,
                &seen,
            );
            let rows = self.db.query_rows(&sql, Some(vars)).await?;
            seen.extend(
                rows.iter()
                    .filter_map(|row| row.get("episode_id").and_then(Value::as_str))
                    .map(str::to_owned),
            );
            candidates.extend(rows);
        }
        Ok(candidates)
    }

    /// Read one source episode and a bounded, ordered neighborhood from its
    /// producer-declared stream. Both reads stay within the same namespace.
    pub async fn select_episode_by_id(&self, episode_id: &str) -> Result<Vec<Value>, MemoryError> {
        self.db
            .query_rows(
                "SELECT * FROM episode WHERE episode_id = $episode_id LIMIT 1",
                Some(json!({"episode_id": episode_id})),
            )
            .await
    }

    pub async fn select_source_neighborhood(
        &self,
        group: &str,
        position: u64,
        cutoff: &str,
    ) -> Result<Vec<Value>, MemoryError> {
        let position = i64::try_from(position)
            .map_err(|_| MemoryError::Validation("source position exceeds storage range".into()))?;
        self.db
            .query_rows(
                &format!(
                    "SELECT {EPISODE_CONTEXT_PROJECTION} FROM episode WHERE source_group = $group \
                     AND source_position >= $first AND source_position <= $last \
                     AND t_ref <= type::datetime($cutoff) \
                     AND (t_ingested IS NONE OR t_ingested <= type::datetime($cutoff)) \
                     ORDER BY source_position ASC LIMIT 9"
                ),
                Some(json!({
                    "group": group,
                    "first": position.saturating_sub(SOURCE_CONTEXT_RADIUS),
                    "last": position.saturating_add(SOURCE_CONTEXT_RADIUS),
                    "cutoff": cutoff,
                })),
            )
            .await
    }

    /// Read the bounded source neighborhoods for a candidate page in two
    /// indexed queries. Candidate episodes establish the producer-declared
    /// groups and positions; the second query reads at most four entries on
    /// either side, subject to the transaction cutoff and optional valid-time
    /// window.
    pub async fn select_source_neighborhoods_for_episodes(
        &self,
        episode_ids: &[String],
        cutoff: &str,
        window_start: Option<&str>,
        window_end: Option<&str>,
    ) -> Result<Vec<Value>, MemoryError> {
        let mut candidate_ids = Vec::new();
        let mut seen_ids = std::collections::HashSet::new();
        for episode_id in episode_ids {
            if !episode_id.is_empty() && seen_ids.insert(episode_id.as_str()) {
                candidate_ids.push(episode_id.as_str());
                if candidate_ids.len() == SOURCE_CONTEXT_ANCHOR_LIMIT {
                    break;
                }
            }
        }
        if candidate_ids.is_empty() {
            return Ok(Vec::new());
        }

        let anchors = self
            .db
            .query_rows(
                &format!(
                    "SELECT {EPISODE_CONTEXT_PROJECTION} FROM episode WHERE episode_id INSIDE $episode_ids \
                     AND t_ref <= type::datetime($cutoff) \
                     AND (t_ingested IS NONE OR t_ingested <= type::datetime($cutoff)) \
                     ORDER BY episode_id ASC LIMIT $limit"
                ),
                Some(json!({
                    "episode_ids": candidate_ids,
                    "cutoff": cutoff,
                    "limit": SOURCE_CONTEXT_ANCHOR_LIMIT as i64,
                })),
            )
            .await?;

        let windows = anchors
            .iter()
            .filter_map(|record| {
                record
                    .get("Object")
                    .and_then(Value::as_object)
                    .or_else(|| record.as_object())
                    .and_then(crate::memory::episode::episode_from_record)
                    .and_then(|episode| episode.source_context)
            })
            .filter_map(|context| {
                let position = i64::try_from(context.position).ok()?;
                (position > 0).then(|| SourcePositionWindow {
                    group: context.group,
                    first: position.saturating_sub(SOURCE_CONTEXT_RADIUS).max(1),
                    last: position.saturating_add(SOURCE_CONTEXT_RADIUS),
                })
            })
            .collect::<Vec<_>>();
        let windows = merge_source_position_windows(windows);
        if windows.is_empty() {
            return Ok(Vec::new());
        }

        let mut vars = serde_json::Map::from_iter([
            ("cutoff".to_string(), json!(cutoff)),
            (
                "limit".to_string(),
                json!(source_context_window_limit(&windows)),
            ),
        ]);
        let mut range_predicates = Vec::with_capacity(windows.len());
        for (index, window) in windows.iter().enumerate() {
            let group_key = format!("group_{index}");
            let first_key = format!("first_{index}");
            let last_key = format!("last_{index}");
            vars.insert(group_key.clone(), json!(window.group));
            vars.insert(first_key.clone(), json!(window.first));
            vars.insert(last_key.clone(), json!(window.last));
            range_predicates.push(format!(
                "(source_group = ${group_key} AND source_position >= ${first_key} AND source_position <= ${last_key})"
            ));
        }
        let mut time_predicates = vec![
            "t_ref <= type::datetime($cutoff)".to_string(),
            "(t_ingested IS NONE OR t_ingested <= type::datetime($cutoff))".to_string(),
        ];
        if let Some(start) = window_start {
            vars.insert("window_start".to_string(), json!(start));
            time_predicates.push("t_ref >= type::datetime($window_start)".to_string());
        }
        if let Some(end) = window_end {
            vars.insert("window_end".to_string(), json!(end));
            time_predicates.push("t_ref <= type::datetime($window_end)".to_string());
        }
        let sql = format!(
            "SELECT {EPISODE_CONTEXT_PROJECTION} FROM episode WHERE ({}) AND {} ORDER BY source_group ASC, source_position ASC LIMIT $limit",
            range_predicates.join(" OR "),
            time_predicates.join(" AND "),
        );
        self.db.query_rows(&sql, Some(Value::Object(vars))).await
    }

    /// Episodes linked to an entity through the fact→edge graph
    /// (`entity ←edge← fact →episode`), newest first (graph-shaped
    /// read-model queries belong to this store).
    ///
    /// Resolved as three bounded lookups — fact ids from `edge`, then
    /// `source_episode` from `fact`, then the episode rows — rather than one
    /// query nesting two `IN (subquery)` layers. On SurrealDB 3.3 a nested
    /// `IN` is answered with a table scan of the outer table even when the
    /// inner predicates are indexable, so the single-query shape read whole
    /// tables per call. See the 2026-10-09 query-performance plan, Appendix A.
    pub async fn select_episodes_via_entity(
        &self,
        entity_id: &str,
        allowed_tags: Option<&[String]>,
    ) -> Result<Vec<Value>, MemoryError> {
        let Some((entity_table, entity_key)) = split_record_id(entity_id) else {
            // Not a record id, so there is no table/key pair to bind an index
            // bound from. Such a value cannot be an edge endpoint either — every
            // endpoint is written as a record from its two parts — so it matches
            // no edges and therefore no episodes. Answering empty is also what
            // the previous single nested-`IN` query returned for these values.
            return Ok(Vec::new());
        };

        let (fact_ids_sql, fact_ids_vars) =
            build_select_fact_ids_via_entity_query(entity_table, entity_key);
        let fact_rows = self
            .db
            .query_rows(&fact_ids_sql, Some(fact_ids_vars))
            .await?;
        let fact_ids = fact_rows
            .iter()
            .filter_map(|row| row["fact_id"].as_str().map(str::to_string))
            .collect::<Vec<_>>();
        if fact_ids.is_empty() {
            return Ok(Vec::new());
        }

        let (episodes_sql, episodes_vars) =
            build_select_source_episodes_via_facts_query_with_access(&fact_ids, allowed_tags);
        let episode_id_rows = self
            .db
            .query_rows(&episodes_sql, Some(episodes_vars))
            .await?;
        let episode_ids = episode_id_rows
            .iter()
            .filter_map(|row| row.get("source_episode"))
            .filter(|value| !value.is_null())
            .cloned()
            .collect::<Vec<_>>();
        if episode_ids.is_empty() {
            return Ok(Vec::new());
        }

        let (rows_sql, rows_vars) =
            build_select_episodes_by_ids_query_with_access(&episode_ids, allowed_tags);
        self.db.query_rows(&rows_sql, Some(rows_vars)).await
    }
}

fn merge_source_position_windows(
    mut windows: Vec<SourcePositionWindow>,
) -> Vec<SourcePositionWindow> {
    windows.sort_by(|left, right| {
        left.group
            .cmp(&right.group)
            .then_with(|| left.first.cmp(&right.first))
    });
    let mut merged: Vec<SourcePositionWindow> = Vec::with_capacity(windows.len());
    for window in windows {
        if let Some(previous) = merged.last_mut()
            && previous.group == window.group
            && window.first <= previous.last.saturating_add(1)
        {
            previous.last = previous.last.max(window.last);
        } else {
            merged.push(window);
        }
    }
    merged
}

fn source_context_window_limit(windows: &[SourcePositionWindow]) -> i64 {
    windows
        .iter()
        .map(|window| window.last.saturating_sub(window.first).saturating_add(1))
        .fold(0_i64, i64::saturating_add)
        .clamp(1, SOURCE_CONTEXT_EPISODE_LIMIT)
}

// Join only the selected source page to knowledge, then hydrate the endpoints
// of verified disputes together. The lookahead source is never a seed.
pub(super) async fn source_conflicts(
    db: &BoundDbClient,
    reader: &dyn crate::knowledge::api::RelationReadPort,
    view: &super::episode_store::ObservationSnapshot<'_>,
    tags: &[String],
    mut vars: Value,
    filter: &str,
) -> Result<(Vec<[super::api::ConflictQuote; 2]>, bool), MemoryError> {
    use super::episode_store::RAW_VISIBLE;
    use crate::knowledge::api::{
        TEMPORAL_RELATION_MAX_BATCH_ROWS as CAP, TEMPORAL_RELATION_MAX_COUNTERPARTS,
        TEMPORAL_RELATION_MAX_DEPTH, TemporalRelationsQuery, temporal_relations,
    };
    let facts = crate::knowledge::claims::revision_visible_fact_ids();
    use crate::knowledge::queries::{BASIS_VISIBLE, READABLE_TAGS};
    let sql=format!("{facts} AND {READABLE_TAGS}
        AND source_episode IN (SELECT VALUE episode_id FROM agent_source_identity WHERE public_id IN $ids AND withdrawal_revision IS NONE)
        ORDER BY fact_id LIMIT {}",CAP+1);
    let rows = db.query_rows(&sql, Some(vars.clone())).await?;
    let seeds = rows
        .iter()
        .take(CAP)
        .filter_map(Value::as_str)
        .map(crate::models::FactId::from)
        .collect::<Vec<_>>();
    if seeds.is_empty() {
        return Ok((vec![], false));
    }
    let batch = temporal_relations(
        reader,
        TemporalRelationsQuery {
            fact_ids: seeds.clone(),
            known_revision: Some(view.read_revision()),
            cutoff: view.boundary().valid_at,
            policy_tags: Some(tags.to_vec()),
            counterpart_limit: TEMPORAL_RELATION_MAX_COUNTERPARTS,
            max_relation_depth: TEMPORAL_RELATION_MAX_DEPTH,
        },
    )
    .await?;
    let truncated = rows.len() > CAP || batch.truncated;
    let pairs = batch
        .relations
        .iter()
        .filter(|r| {
            r.outcome == crate::models::claim::ClaimRelationOutcome::Contradiction
                && r.participants.iter().any(|p| seeds.contains(&p.fact_id))
        })
        .filter_map(|r| {
            let [a, b] = r.participants.as_slice() else {
                return None;
            };
            Some([a.claim_id.as_ref(), b.claim_id.as_ref()])
        })
        .collect::<Vec<[_; 2]>>();
    if pairs.is_empty() {
        return Ok((vec![], truncated));
    }
    vars["claims"] = json!(
        pairs
            .iter()
            .flatten()
            .collect::<std::collections::BTreeSet<_>>()
    );
    let basis = BASIS_VISIBLE.as_str();
    let sql=format!("SELECT claim_id,
        (SELECT VALUE public_id FROM agent_assertion_projection WHERE claim_id=$parent.claim_id LIMIT 1)[0] AS assertion,
        (SELECT VALUE public_id FROM agent_source_identity WHERE episode_id=$parent.source_episode_id AND withdrawal_revision IS NONE AND {basis} LIMIT 1)[0] AS source,
        (SELECT VALUE quote FROM fact WHERE fact_id=$parent.source_fact_id AND source_episode=$parent.source_episode_id AND {READABLE_TAGS} LIMIT 1)[0] AS quote,
        (SELECT VALUE content FROM episode WHERE episode_id=$parent.source_episode_id AND {filter} AND {READABLE_TAGS} AND {RAW_VISIBLE} LIMIT 1)[0] AS original
        FROM claim WHERE claim_id IN $claims AND {READABLE_TAGS}");
    let citations = db.query_rows(&sql, Some(vars)).await?;
    Ok((
        super::explanation::conflict_quotes(&pairs, &citations),
        truncated,
    ))
}

#[derive(serde::Deserialize)]
pub(super) struct Assertion {
    #[serde(rename = "public_id")]
    pub id: String,
    pub source: String,
    pub content: String,
    pub quote: String,
}

pub(super) enum AssertionLookup {
    ById,
    ForSources,
}

pub(super) async fn visible_assertions(
    lookup: AssertionLookup,
    db: &BoundDbClient,
    ids: &[&str],
    tags: &[String],
    view: &super::episode_store::ObservationSnapshot<'_>,
) -> Result<Vec<Assertion>, MemoryError> {
    use crate::knowledge::claims::VISIBLE_ASSERTION;
    let facts = crate::knowledge::claims::revision_visible_fact_ids();
    use crate::knowledge::queries::READABLE_TAGS;
    if ids.is_empty() {
        return Ok(vec![]);
    }
    let selector = match lookup {
        AssertionLookup::ById => {
            "claim_id IN (SELECT VALUE claim_id FROM agent_assertion_projection WHERE public_id IN $ids)"
        }
        AssertionLookup::ForSources => {
            "source_fact_id IN (SELECT VALUE fact_id FROM fact WHERE source_episode IN (SELECT VALUE episode_id FROM agent_source_identity WHERE public_id IN $ids AND withdrawal_revision IS NONE))"
        }
    };
    let visible = VISIBLE_ASSERTION.as_str();
    let sql = format!("SELECT assertion AS public_id, source, basis.content AS content, basis.quote AS quote FROM (
        SELECT
          (SELECT VALUE public_id FROM agent_assertion_projection WHERE claim_id=$parent.claim_id LIMIT 1)[0] AS assertion,
          (SELECT VALUE public_id FROM agent_source_identity WHERE episode_id=$parent.source_episode_id AND withdrawal_revision IS NONE LIMIT 1)[0] AS source,
          (SELECT content, quote FROM fact WHERE fact_id=$parent.source_fact_id AND source_episode=$parent.source_episode_id AND {READABLE_TAGS} LIMIT 1)[0] AS basis
        FROM claim WHERE {selector}
          AND source_fact_id IN ({facts} AND fact_id = $parent.source_fact_id)
          AND {visible}
    ) WHERE source IS NOT NONE AND basis IS NOT NONE AND assertion IS NOT NONE ORDER BY public_id LIMIT 65");
    let rows = db
        .query_rows(
            &sql,
            Some(json!({"ids":ids,"allowed_tags":tags,
        "known_revision":view.boundary().known_revision,"include_unversioned":view.read_revision().include_unversioned,"cutoff":view.boundary().valid_at})),
        )
        .await?;
    rows.into_iter()
        .map(|row| {
            serde_json::from_value(row)
                .map_err(|_| MemoryError::Storage("invalid assertion grounding".into()))
        })
        .collect()
}
