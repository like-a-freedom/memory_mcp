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
    pub(crate) async fn select_session_edge(
        &self,
        session: &mut crate::knowledge::graph_traversal::GraphSessionState,
        id: &str,
    ) -> Result<(), MemoryError> {
        let mut edge = self
            .graph
            .select_edge(id)
            .await?
            .ok_or_else(Self::unavailable)?;
        // Check the previous selection as well as the requested edge. Replacing
        // a withdrawn selection must not revive an otherwise stale session.
        let cutoff = self.check_session(session, Some(id)).await?;
        let fields = edge.as_object_mut().ok_or_else(Self::unavailable)?;
        if crate::storage::value_helpers::dt_field(fields, "t_invalid_ingested")
            .is_some_and(|recorded| recorded > cutoff)
        {
            // A backdated change is unknown until it is recorded.
            fields.remove("t_invalid");
            fields.remove("t_invalid_ingested");
            fields.remove("closed_revision");
        }
        session.selected_edge = edge;
        Ok(())
    }

    #[cfg(feature = "mcp-apps")]
    fn unavailable() -> MemoryError {
        MemoryError::NotFound("Graph session unavailable".into())
    }

    /// Cached paths and summaries cannot safely be redacted one edge at a time.
    #[cfg(feature = "mcp-apps")]
    pub(crate) async fn check_session(
        &self,
        session: &crate::knowledge::graph_traversal::GraphSessionState,
        candidate: Option<&str>,
    ) -> Result<chrono::DateTime<chrono::Utc>, MemoryError> {
        let cutoff = session.cutoff()?;
        let mut edges = session.edge_ids()?;
        edges.extend(candidate);
        let keys = edges
            .into_iter()
            .map(|id| id.strip_prefix("edge:").ok_or_else(Self::unavailable))
            .collect::<Result<Vec<_>, _>>()?;
        for chunk in keys.chunks(250) {
            let mut rows = self.graph.edge_sources_at(chunk, cutoff).await?;
            self.filter(&mut rows).await?;
            if rows.len() != chunk.len() {
                return Err(Self::unavailable());
            }
        }
        Ok(cutoff)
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
