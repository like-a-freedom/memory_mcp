//! Knowledge-owned reads and mutations for the graph tables.
//!
//! Entities, communities, edges and canonical facts belong to
//! knowledge, so the operations on them live here. This was
//! `app_store.rs`, which also carried the fact access log; that
//! half is memory's and is now `fact_access_store.rs`.
//!
//! The method bodies are unchanged from that store, so this is a
//! split rather than a rewrite.

use crate::storage::table_scope::{KnowledgeTables, ReleaseOwnedTable};
use std::collections::BTreeSet;
use std::sync::Arc;

use serde_json::{Value, json};

use crate::error::MemoryError;
use crate::storage::{BoundDbClient, DbClient, GraphDirection};

const MAX_SOURCE_EPISODES_PER_RPC: usize = 8;
const MAX_HUB_NEIGHBOR_ENTITIES_PER_RPC: usize = 32;
const MAX_ARCHIVAL_EPISODES_PER_RPC: usize = 64;

/// Concrete store for knowledge-owned graph reads and mutations.
///
/// Not a trait: a real struct that owns its queries, so the call
/// graph is visible without an opaqueness layer. App workflow
/// orchestration that composes these operations belongs to
/// provisioning, not here.
#[derive(Clone)]
pub struct KnowledgeGraphStore {
    db: BoundDbClient,
}

impl KnowledgeGraphStore {
    pub fn new(db: Arc<dyn DbClient>, namespace: impl Into<String>) -> Self {
        Self {
            db: BoundDbClient::new(db, namespace),
        }
    }

    pub fn from_bound(db: BoundDbClient) -> Self {
        Self { db }
    }

    pub async fn select_entities(&self) -> Result<Vec<Value>, MemoryError> {
        self.db.select_table(KnowledgeTables::table("entity")).await
    }

    /// Selects the bounded prefix consumed by the map-view hub scan.
    pub async fn select_hub_candidates(&self, limit: usize) -> Result<Vec<Value>, MemoryError> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        let (sql, vars) = crate::knowledge::queries::build_select_hub_candidates_query(limit);
        self.db.query_rows(&sql, Some(vars)).await
    }

    pub async fn select_entity(&self, entity_id: &str) -> Result<Option<Value>, MemoryError> {
        crate::storage::require_record_kind(entity_id, "entity")?;
        self.db.select_one(entity_id).await
    }

    pub async fn select_entities_by_ids(
        &self,
        entity_ids: &[String],
    ) -> Result<Vec<Value>, MemoryError> {
        if entity_ids.is_empty() {
            return Ok(Vec::new());
        }
        let sql = "SELECT entity_id, canonical_name, aliases FROM entity WHERE entity_id IN $ids";
        self.db
            .query_rows(sql, Some(json!({"ids": entity_ids})))
            .await
    }

    pub async fn select_communities(&self) -> Result<Vec<Value>, MemoryError> {
        let rows = self.all_stored_communities().await?;
        self.visible_communities(rows).await
    }

    pub(crate) async fn all_stored_communities(&self) -> Result<Vec<Value>, MemoryError> {
        self.db
            .select_table(KnowledgeTables::table("community"))
            .await
    }

    // Stored summaries lack per-edge lineage. Even expired edges may have
    // contributed. Check distinct members in bounded endpoint batches.
    async fn visible_communities(&self, mut rows: Vec<Value>) -> Result<Vec<Value>, MemoryError> {
        use super::community::parse_community_record;
        let ids = rows
            .iter()
            .filter_map(parse_community_record)
            .flat_map(|c| c.member_entities)
            .collect::<BTreeSet<_>>();
        let mut blocked = BTreeSet::new();
        for batch in ids
            .into_iter()
            .collect::<Vec<_>>()
            .chunks(MAX_HUB_NEIGHBOR_ENTITIES_PER_RPC)
        {
            let (sql, vars) = super::queries::withheld_endpoints(batch);
            for edge in self.db.query_rows(&sql, Some(vars)).await? {
                blocked.extend(
                    [&edge["in"], &edge["out"]]
                        .into_iter()
                        .filter_map(crate::storage::value_helpers::unwrap_record_string),
                );
            }
        }
        rows.retain(|row| {
            parse_community_record(row)
                .is_some_and(|c| c.member_entities.iter().all(|id| !blocked.contains(id)))
        });
        Ok(rows)
    }

    pub async fn upsert_community(
        &self,
        community_id: &str,
        content: Value,
    ) -> Result<(), MemoryError> {
        if self.db.select_one(community_id).await?.is_some() {
            self.db
                .update(
                    community_id,
                    content,
                    crate::knowledge::queries::COMMUNITY_TEMPORAL_FIELDS,
                )
                .await?;
        } else {
            self.db
                .create(
                    community_id,
                    content,
                    crate::knowledge::queries::COMMUNITY_TEMPORAL_FIELDS,
                )
                .await?;
        }
        Ok(())
    }

    /// Hard-deletes a stale community record.
    ///
    /// This is the only sanctioned hard delete in the codebase: community
    /// records are derived artifacts rebuilt from active edges, so removing
    /// them does not break the bi-temporal audit trail.
    /// The id must be a `community:` record; anything else is rejected.
    pub async fn delete_community(&self, community_id: &str) -> Result<Value, MemoryError> {
        if !community_id.starts_with("community:") {
            return Err(MemoryError::Validation(format!(
                "delete_community expects a 'community:' record id, got '{community_id}'"
            )));
        }
        self.db
            .query(
                "DELETE type::record($record_id);",
                Some(json!({"record_id": community_id})),
            )
            .await
    }

    #[cfg(feature = "mcp-apps")]
    pub(crate) async fn edge_sources_at(
        &self,
        keys: &[&str],
        cutoff: chrono::DateTime<chrono::Utc>,
    ) -> Result<Vec<Value>, MemoryError> {
        use crate::shared::temporal::BI_TEMPORAL_WHERE;
        let sql = format!(
            "SELECT provenance.source_episode_id AS source_episode \
             FROM $keys.map(|$key| type::record('edge', $key)) WHERE {BI_TEMPORAL_WHERE}"
        );
        self.db
            .query_rows(&sql, Some(json!({"keys":keys,"cutoff":cutoff})))
            .await
    }

    pub async fn select_edge(&self, edge_id: &str) -> Result<Option<Value>, MemoryError> {
        crate::storage::require_record_kind(edge_id, "edge")?;
        self.db.select_one(edge_id).await
    }

    /// One page of active edges in stable order.
    pub async fn select_edges_filtered_page(
        &self,
        cutoff: &str,
        start: usize,
        limit: usize,
    ) -> Result<Vec<Value>, MemoryError> {
        let (sql, vars) =
            crate::knowledge::queries::build_select_edges_filtered_page_query(cutoff, limit, start);
        self.db.query_rows(&sql, Some(vars)).await
    }

    pub async fn select_entity_lookup(
        &self,
        normalized_name: &str,
    ) -> Result<Option<Value>, MemoryError> {
        // Canonical-name index lookup first (fast path), then alias lookup.
        let canonical_sql = "SELECT * FROM entity WHERE canonical_name_normalized = $name LIMIT 1";
        let canonical_result = self
            .db
            .query_first(canonical_sql, Some(json!({ "name": normalized_name })))
            .await?;

        if canonical_result.is_some() {
            return Ok(canonical_result);
        }

        let alias_sql = "SELECT * FROM entity WHERE aliases CONTAINS $name LIMIT 1";
        self.db
            .query_first(alias_sql, Some(json!({ "name": normalized_name })))
            .await
    }

    pub async fn select_active_facts(&self, limit: i32) -> Result<Vec<Value>, MemoryError> {
        let (sql, vars) = crate::knowledge::queries::build_select_active_facts_query(
            &crate::shared::temporal::normalize_dt(crate::shared::temporal::now()),
            limit,
        );
        self.db.query_rows(&sql, Some(vars)).await
    }

    pub(crate) async fn active_fact_sources(&self, limit: i32) -> Result<Vec<Value>, MemoryError> {
        let (sql, vars) = crate::knowledge::queries::active_fact_sources(
            &crate::shared::temporal::normalize_dt(crate::shared::temporal::now()),
            limit,
        );
        self.db.query_rows(&sql, Some(vars)).await
    }

    /// Selects only the fields needed to evaluate confidence decay.
    pub async fn select_decay_candidates(&self, limit: i32) -> Result<Vec<Value>, MemoryError> {
        let (sql, vars) = crate::knowledge::queries::build_select_decay_facts_query(
            &crate::shared::temporal::normalize_dt(crate::shared::temporal::now()),
            limit,
        );
        self.db.query_rows(&sql, Some(vars)).await
    }

    /// Edge neighbours reachable from `node_id` in `direction`, as of `cutoff`.
    ///
    /// The edge table is knowledge-owned; this method moved to
    /// `KnowledgeGraphStore`, and the retrieval pipeline reads it through
    /// the knowledge graph context rather than through the episode store.
    pub async fn select_edge_neighbors(
        &self,
        node_id: &str,
        cutoff: &str,
        direction: GraphDirection,
    ) -> Result<Vec<Value>, MemoryError> {
        let (sql, vars) = crate::knowledge::queries::build_select_edge_neighbors_query(
            node_id, cutoff, direction,
        );
        self.db.query_rows(&sql, Some(vars)).await
    }

    /// Graph-app neighbors retain the identity and display metadata needed by
    /// path snapshots, expansions, and the `open_edge_details` command.
    pub async fn select_graph_edge_neighbors(
        &self,
        node_id: &str,
        cutoff: &str,
        direction: GraphDirection,
    ) -> Result<Vec<Value>, MemoryError> {
        let (sql, vars) = crate::knowledge::queries::build_select_graph_edge_neighbors_query(
            node_id, cutoff, direction,
        );
        self.db.query_rows(&sql, Some(vars)).await
    }

    /// Reads active edge rows touching batches of hub candidates.
    ///
    /// An edge whose endpoints fall in separate batches can appear twice; callers
    /// deduplicate logical edge identities per endpoint before computing degree.
    pub async fn select_hub_neighbor_edges(
        &self,
        entity_ids: &[String],
        cutoff: &str,
    ) -> Result<Vec<Value>, MemoryError> {
        let mut edges = Vec::new();
        for batch in entity_ids.chunks(MAX_HUB_NEIGHBOR_ENTITIES_PER_RPC) {
            let (sql, vars) =
                crate::knowledge::queries::build_select_edge_neighbors_for_entities_query(
                    batch, cutoff,
                );
            edges.extend(self.db.query_rows(&sql, Some(vars)).await?);
        }
        Ok(edges)
    }

    /// Active (not-yet-invalidated) facts linked to an episode.
    ///
    /// The fact table is knowledge-owned; this method moved to
    /// `KnowledgeGraphStore`.
    pub async fn select_active_facts_by_episode(
        &self,
        episode_id: &str,
        cutoff: &str,
        limit: i32,
    ) -> Result<Vec<Value>, MemoryError> {
        let (sql, vars) = crate::knowledge::queries::build_select_active_facts_by_episode_query(
            episode_id, cutoff, limit,
        );
        self.db.query_rows(&sql, Some(vars)).await
    }

    /// Selects one independently limited active-fact group per episode in bounded RPC batches.
    pub async fn select_active_facts_by_episodes(
        &self,
        episode_ids: &[String],
        cutoff: &str,
        limit: i32,
    ) -> Result<Vec<Vec<Value>>, MemoryError> {
        let mut result_groups = Vec::with_capacity(episode_ids.len());
        for episode_batch in episode_ids.chunks(MAX_SOURCE_EPISODES_PER_RPC) {
            let (sql, vars) =
                crate::knowledge::queries::build_select_active_facts_by_episodes_query(
                    episode_batch,
                    cutoff,
                    limit,
                );
            result_groups.extend(
                self.db
                    .query_row_groups(&sql, Some(vars), episode_batch.len())
                    .await?,
            );
        }
        Ok(result_groups)
    }

    /// Whether the episode has any active fact, without reading its payload.
    pub async fn has_active_facts_by_episode(
        &self,
        episode_id: &str,
        cutoff: &str,
    ) -> Result<bool, MemoryError> {
        let (sql, vars) =
            crate::knowledge::queries::build_has_active_facts_by_episode_query(episode_id, cutoff);
        Ok(self.db.query_first(&sql, Some(vars)).await?.is_some())
    }

    /// Returns the distinct source episodes with facts visible at `cutoff`.
    ///
    /// The archival worker uses this set-valued read to replace one existence
    /// query per candidate episode while retaining knowledge's bitemporal rule.
    pub async fn episode_ids_with_active_facts(
        &self,
        episode_ids: &[String],
        cutoff: &str,
    ) -> Result<Vec<String>, MemoryError> {
        let mut active_episode_ids = BTreeSet::new();
        for batch in episode_ids.chunks(MAX_ARCHIVAL_EPISODES_PER_RPC) {
            let (sql, vars) =
                crate::knowledge::queries::build_episode_ids_with_active_facts_query(batch, cutoff);
            for row in self.db.query_rows(&sql, Some(vars)).await? {
                if let Some(episode_id) = row
                    .get("source_episode")
                    .and_then(crate::storage::value_helpers::string_from_value)
                {
                    active_episode_ids.insert(episode_id);
                }
            }
        }
        Ok(active_episode_ids.into_iter().collect())
    }

    /// Communities containing any of the listed member entities.
    ///
    /// The community table is knowledge-owned; this method moved to
    /// `KnowledgeGraphStore`.
    pub async fn select_communities_by_member_entities(
        &self,
        member_entities: &[String],
    ) -> Result<Vec<Value>, MemoryError> {
        let (sql, vars) =
            crate::knowledge::queries::build_select_communities_by_member_entities_query(
                member_entities,
            );
        let rows = self.db.query_rows(&sql, Some(vars)).await?;
        self.visible_communities(rows).await
    }

    /// Edges whose `in`/`out`/`relation` matches this triple query.
    ///
    /// The edge table is knowledge-owned; this method moved to
    /// `KnowledgeGraphStore`.
    pub async fn select_edges_for_triple(
        &self,
        in_id: &str,
        relation: &str,
        out_id: &str,
    ) -> Result<Vec<Value>, MemoryError> {
        let (sql, vars) =
            crate::knowledge::queries::build_select_edges_for_triple_query(in_id, relation, out_id);
        self.db.query_rows(&sql, Some(vars)).await
    }

    /// Link two records through an edge in the Active Namespace.
    ///
    /// The edge table is knowledge-owned; this method moved to
    /// `KnowledgeGraphStore`.
    pub async fn relate_edge(
        &self,
        edge_id: &str,
        from_id: &str,
        to_id: &str,
        content: Value,
    ) -> Result<Value, MemoryError> {
        let (sql, vars) = crate::knowledge::queries::build_relate_edge_query(
            edge_id,
            from_id,
            to_id,
            content.clone(),
        );
        crate::knowledge::revisions::create_with_query(
            &self.db,
            edge_id,
            content,
            sql,
            vars,
            crate::knowledge::revisions::KnowledgeRevisionKind::Edge,
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::KnowledgeGraphStore;
    use crate::error::MemoryError;
    use crate::service::mock_db::MockDbClient;

    #[tokio::test]
    async fn delete_community_rejects_non_community_record_ids() {
        let store = KnowledgeGraphStore::new(Arc::new(MockDbClient::new()), "org");

        for bad_id in ["fact:abc", "episode:xyz", "community", ""] {
            let result = store.delete_community(bad_id).await;
            std::assert_matches!(
                result,
                Err(MemoryError::Validation(_)),
                "expected validation error for '{bad_id}'"
            );
        }
    }
}
