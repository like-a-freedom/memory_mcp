//! Compose knowledge traversal and current episode visibility in one namespace.
use crate::error::MemoryError;
use crate::knowledge::{graph_store::KnowledgeGraphStore, graph_traversal::GraphRead};
use crate::storage::{BoundDbClient, GraphDirection};
use serde_json::Value;

pub struct VisibleGraph {
    graph: KnowledgeGraphStore,
    sources: super::EpisodeContextStore,
}

impl VisibleGraph {
    pub fn new(db: BoundDbClient) -> Self {
        Self {
            graph: KnowledgeGraphStore::from_bound(db.clone()),
            sources: super::EpisodeContextStore::from_bound(db),
        }
    }

    async fn filter(&self, rows: &mut Vec<Value>) -> Result<(), MemoryError> {
        self.sources
            .retain_visible_sources(rows, &Default::default(), |row| {
                row["source_episode"].as_str().unwrap_or_default()
            })
            .await
    }

    #[cfg(feature = "mcp-apps")]
    pub(crate) async fn edge(&self, id: &str) -> Result<Option<Value>, MemoryError> {
        let record = self.graph.select_edge(id).await?;
        let source = record
            .as_ref()
            .and_then(|edge| edge["provenance"]["source_episode_id"].as_str());
        if !self
            .sources
            .withheld_sources(source.into_iter(), &Default::default())
            .await?
            .is_empty()
        {
            return Ok(None);
        }
        Ok(record)
    }

    /// Cached paths and summaries cannot safely be redacted one edge at a time.
    #[cfg(feature = "mcp-apps")]
    pub(crate) async fn check_session(
        &self,
        session: &crate::knowledge::graph_traversal::GraphSessionState,
    ) -> Result<(), MemoryError> {
        let unavailable = || MemoryError::NotFound("Graph session unavailable".into());
        let keys = session
            .edge_ids()?
            .into_iter()
            .map(|id| id.strip_prefix("edge:").ok_or_else(unavailable))
            .collect::<Result<Vec<_>, _>>()?;
        for chunk in keys.chunks(250) {
            let mut rows = self.graph.edge_sources(chunk).await?;
            self.filter(&mut rows).await?;
            if rows.len() != chunk.len() {
                return Err(unavailable());
            }
        }
        Ok(())
    }
}

#[async_trait::async_trait]
impl GraphRead for VisibleGraph {
    async fn select_entity(&self, id: &str) -> Result<Option<Value>, MemoryError> {
        self.graph.select_entity(id).await
    }

    async fn select_graph_edge_neighbors(
        &self,
        node: &str,
        cutoff: &str,
        direction: GraphDirection,
    ) -> Result<Vec<Value>, MemoryError> {
        let mut rows = self
            .graph
            .select_graph_edge_neighbors(node, cutoff, direction)
            .await?;
        self.filter(&mut rows).await?;
        Ok(rows)
    }
}
