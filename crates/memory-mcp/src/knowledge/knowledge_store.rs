//! Knowledge-owned context assembly reads.
//!
//! Knowledge owns facts, entities, communities, claims and triples,
//! so the reads over those tables belong to one store. The episode
//! reads are memory's and live in `episode_context_store.rs`; the
//! retrieval pipeline holds both, which makes the ownership visible
//! in the types rather than only in a comment.
//!
//! Query normalization uses the same native analyzer as the owned fact indexes.

use std::sync::Arc;

use serde_json::{Value, json};

use crate::error::MemoryError;
use crate::shared::temporal::BI_TEMPORAL_WHERE;
use crate::storage::{BoundDbClient, ContextFactQuery, DbClient, GraphDirection};

/// Read-side store for the knowledge-owned tables consulted during
/// context assembly: `fact`, `entity`, `community`, `triple` and
/// `edge`.
#[derive(Clone)]
pub struct KnowledgeStoreClient {
    db: BoundDbClient,
}

impl KnowledgeStoreClient {
    /// Native token streams for an equivalence check, never an application-side
    /// approximation of the database's English/Russian stemming rules.
    pub(crate) async fn analyze_fact_queries(
        &self,
        queries: &[&str],
    ) -> Result<Vec<Vec<String>>, MemoryError> {
        let value = self
            .db
            .query(
                "RETURN { analyzer: (INFO FOR DB).analyzers.memory_fts, indexes: (INFO FOR TABLE fact).indexes, streams: array::map($queries, |$query| search::analyze('memory_fts', $query)) };",
                Some(json!({"queries": queries})),
            )
            .await?;
        // search::analyze uses the indexing stage, whereas MATCHES uses the
        // querying stage. Only this known, stage-independent chain establishes
        // equivalence. An unknown/custom chain is an optimization miss.
        let row = value
            .get(0)
            .ok_or_else(|| MemoryError::Storage("missing fact analyzer description".into()))?;
        const STAGE_INDEPENDENT_ANALYZER: &str = "DEFINE ANALYZER memory_fts TOKENIZERS CLASS FILTERS LOWERCASE, ASCII, SNOWBALL(ENGLISH), SNOWBALL(RUSSIAN)";
        if row.get("analyzer").and_then(Value::as_str) != Some(STAGE_INDEPENDENT_ANALYZER) {
            return Err(MemoryError::Storage(
                "unsupported fact analyzer equivalence".into(),
            ));
        }
        // Both fields participate in MATCHES. Inspect their actual bindings in
        // the same statement; a known analyzer name alone is insufficient.
        let indexes = &row["indexes"];
        let additional_fulltext = indexes.as_object().is_none_or(|indexes| {
            indexes
                .values()
                .filter(|definition| {
                    definition
                        .as_str()
                        .is_some_and(|definition| definition.contains(" FULLTEXT "))
                })
                .count()
                != 2
        });
        if additional_fulltext
            || indexes.get("fact_content_search").and_then(Value::as_str)
                != Some(
                    "DEFINE INDEX fact_content_search ON fact FIELDS content FULLTEXT ANALYZER memory_fts BM25(1.2,0.75)",
                )
            || indexes
                .get("fact_index_keys_search")
                .and_then(Value::as_str)
                != Some(
                    "DEFINE INDEX fact_index_keys_search ON fact FIELDS index_keys FULLTEXT ANALYZER memory_fts BM25(1.2,0.75)",
                )
        {
            return Err(MemoryError::Storage(
                "unsupported fact index equivalence".into(),
            ));
        }
        let streams: Vec<Vec<String>> =
            serde_json::from_value(row["streams"].clone()).map_err(|error| {
                MemoryError::Storage(format!("invalid fact analyzer token streams: {error}"))
            })?;
        if streams.len() != queries.len() {
            return Err(MemoryError::Storage(
                "incomplete fact analyzer token streams".into(),
            ));
        }
        Ok(streams)
    }

    pub fn new(db: Arc<dyn DbClient>, namespace: impl Into<String>) -> Self {
        Self {
            db: BoundDbClient::new(db, namespace),
        }
    }

    pub(crate) fn from_bound(db: BoundDbClient) -> Self {
        Self { db }
    }

    /// Resolves a timestamp to the last committed revision at or before it.
    /// Ordering by revision makes equal recorded timestamps resolve to the
    /// greatest commit boundary at that instant.
    pub(crate) async fn revision_at(
        &self,
        known_at: chrono::DateTime<chrono::Utc>,
    ) -> Result<i64, MemoryError> {
        let rows = self
            .db
            .query_rows(
                "SELECT revision FROM knowledge_revision WHERE recorded_at <= type::datetime($known_at) ORDER BY revision DESC LIMIT 1",
                Some(json!({
                    "known_at": crate::shared::temporal::normalize_dt(known_at),
                })),
            )
            .await?;
        if let Some(revision) = rows
            .first()
            .and_then(|row| row.get("revision"))
            .and_then(Value::as_i64)
        {
            return Ok(revision);
        }
        // A valid zero-revision result is distinguishable from a missing
        // migration only after confirming the clock record exists.
        self.latest_revision().await?;
        Ok(0)
    }

    /// Validates an exact revision and returns its commit timestamp. Revision
    /// zero names the initialized empty snapshot and has no ledger event.
    pub(crate) async fn recorded_at_revision(
        &self,
        revision: i64,
        fallback: chrono::DateTime<chrono::Utc>,
    ) -> Result<chrono::DateTime<chrono::Utc>, MemoryError> {
        if revision < 0 {
            return Err(MemoryError::Validation(
                "known_revision must be zero or greater".into(),
            ));
        }
        if revision == 0 {
            let latest = self.latest_revision().await?;
            if latest < revision {
                return Err(MemoryError::Validation(
                    "known_revision is beyond the latest committed revision".into(),
                ));
            }
            return Ok(fallback);
        }
        let rows = self
            .db
            .query_rows(
                "SELECT recorded_at FROM knowledge_revision WHERE revision = $revision LIMIT 1",
                Some(json!({ "revision": revision })),
            )
            .await?;
        let recorded_at = rows
            .first()
            .and_then(|row| row.get("recorded_at"))
            .and_then(Value::as_str)
            .and_then(|value| chrono::DateTime::parse_from_rfc3339(value).ok())
            .map(|value| value.with_timezone(&chrono::Utc))
            .ok_or_else(|| {
                MemoryError::Validation("known_revision does not name a committed snapshot".into())
            })?;
        Ok(recorded_at)
    }

    /// Reads revision-visible facts for the conservative historical selector.
    /// The extra row indicates that the bounded candidate scan was truncated.
    pub(crate) async fn select_facts_at_revision(
        &self,
        valid_at: chrono::DateTime<chrono::Utc>,
        known_revision: i64,
        query: Option<&str>,
        fact_types: &[String],
        limit: i32,
    ) -> Result<(Vec<Value>, bool), MemoryError> {
        let requested_limit = limit.clamp(1, 250);
        let (sql, vars) = crate::knowledge::queries::build_select_facts_at_revision_query(
            &crate::shared::temporal::normalize_dt(valid_at),
            known_revision,
            query,
            requested_limit + 1,
            fact_types,
        );
        let mut rows = self.db.query_rows(&sql, Some(vars)).await?;
        let truncated = rows.len() > requested_limit as usize;
        rows.truncate(requested_limit as usize);
        Ok((rows, truncated))
    }

    pub(crate) async fn latest_revision(&self) -> Result<i64, MemoryError> {
        let rows = self
            .db
            .query_rows(
                "SELECT latest_revision FROM knowledge_revision_clock:active LIMIT 1",
                None,
            )
            .await?;
        rows.first()
            .and_then(|row| row.get("latest_revision"))
            .and_then(Value::as_i64)
            .ok_or_else(|| {
                MemoryError::Unavailable(
                    "knowledge revision clock is not initialized; apply migrations first".into(),
                )
            })
    }

    /// Facts matching a query at query-time with bi-temporal and fact-type filters.
    pub async fn select_facts_filtered(
        &self,
        query: ContextFactQuery<'_>,
    ) -> Result<Vec<Value>, MemoryError> {
        let ContextFactQuery {
            cutoff,
            query_contains,
            limit,
            fact_types,
        } = query;
        let (sql, vars) = crate::knowledge::queries::build_select_facts_filtered_query(
            cutoff,
            query_contains,
            limit,
            fact_types,
        );
        self.db.query_rows(&sql, Some(vars)).await
    }

    /// First-hit union of independently limited lexical term results. Full
    /// source fields are hydrated once per identity, after each term's limit.
    pub async fn select_lexical_fact_candidates(
        &self,
        cutoff: &str,
        terms: &[String],
        limit_per_term: i32,
        fact_types: &[String],
    ) -> Result<Vec<Value>, MemoryError> {
        const MAX_TERMS_PER_RPC: usize = 8;
        let mut candidates = Vec::new();
        let mut seen = Vec::new();
        for batch in terms.chunks(MAX_TERMS_PER_RPC) {
            let (sql, vars) = crate::knowledge::queries::build_select_lexical_candidate_batch_query(
                cutoff,
                batch,
                limit_per_term,
                fact_types,
                &seen,
            );
            let rows = self.db.query_rows(&sql, Some(vars)).await?;
            seen.extend(
                rows.iter()
                    .filter_map(|row| row.get("fact_id").and_then(Value::as_str))
                    .map(str::to_owned),
            );
            candidates.extend(rows);
        }
        Ok(candidates)
    }

    /// Facts linked to a set of normalized entity ids.
    pub async fn select_facts_by_entity_links(
        &self,
        cutoff: &str,
        entity_links: &[String],
        limit: i32,
    ) -> Result<Vec<Value>, MemoryError> {
        let (sql, vars) = crate::knowledge::queries::build_select_facts_by_entity_links_query(
            cutoff,
            entity_links,
            limit,
        );
        self.db.query_rows(&sql, Some(vars)).await
    }

    /// Facts matching a subject-predicate-object triple pattern.
    ///
    /// Searches the `triple` table for rows whose subject, predicate, or
    /// object matches `query_text`, then retrieves the linked `fact` records.
    pub async fn select_facts_by_triple(
        &self,
        query_text: &str,
        cutoff: &str,
        limit: usize,
    ) -> Result<Vec<Value>, MemoryError> {
        let matching_sources = "SELECT VALUE source_fact_id FROM triple \
            WHERE (predicate CONTAINS $query OR object CONTAINS $query OR subject CONTAINS $query)";
        let fact_lookup = format!(
            "SELECT {} FROM fact \
             WHERE fact_id IN ({matching_sources}) AND {BI_TEMPORAL_WHERE} LIMIT $limit",
            crate::knowledge::queries::NONSEMANTIC_FACT_PROJECTION,
        );
        // The conditional and selected branch share one statement read view.
        // Skip the large fact scan when the triple table has no match.
        let sql = if limit == 0 {
            fact_lookup
        } else {
            format!("IF array::len(({matching_sources})) = 0 {{ [] }} ELSE {{ {fact_lookup} }}")
        };
        let vars = json!({
            "query": query_text,
            "cutoff": cutoff,
            "limit": limit,
        });
        self.db.query_rows(&sql, Some(vars)).await
    }

    /// Approximate nearest-neighbour facts for an embedding query.
    pub async fn select_facts_ann(
        &self,
        cutoff: &str,
        query_vec: &[f64],
        limit: i32,
    ) -> Result<Vec<Value>, MemoryError> {
        let (sql, vars) =
            crate::knowledge::queries::build_select_facts_ann_query(cutoff, query_vec, limit);
        self.db.query_rows(&sql, Some(vars)).await
    }

    /// Neighboring edge records around a node, direction-bounded and
    /// cutoff-bounded.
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

    /// Active edges touching a batch of entities during graph retrieval.
    pub async fn select_edge_neighbors_for_entities(
        &self,
        entity_ids: &[String],
        cutoff: &str,
    ) -> Result<Vec<Value>, MemoryError> {
        let (sql, vars) = crate::knowledge::queries::build_select_edge_neighbors_for_entities_query(
            entity_ids, cutoff,
        );
        self.db.query_rows(&sql, Some(vars)).await
    }

    /// Entities matching a batch of normalized names (alias-resolution hot path).
    pub async fn select_entities_batch(
        &self,
        normalized_names: &[String],
    ) -> Result<Vec<Value>, MemoryError> {
        if normalized_names.is_empty() {
            return Ok(Vec::new());
        }
        let sql = "SELECT * FROM entity WHERE canonical_name_normalized IN $names \
                   OR aliases CONTAINSANY $names";
        let vars = json!({ "names": normalized_names });
        self.db.query_rows(sql, Some(vars)).await
    }

    /// Communities whose summary matches a free-text hint.
    pub async fn select_communities_matching_summary(
        &self,
        query: &str,
    ) -> Result<Vec<Value>, MemoryError> {
        let query_literal = crate::knowledge::queries::surreal_string_literal(query);
        let sql = format!(
            "SELECT community_id, summary, member_entities, updated_at, search::score(1) AS ft_score FROM community WHERE summary @1@ {query_literal} \
             ORDER BY ft_score DESC, summary ASC LIMIT 25"
        );
        let vars = json!({ "query": query });
        self.db.query_rows(&sql, Some(vars)).await
    }

    /// Owner-named full scans.
    ///
    /// These replace the previous caller-supplied `select_table`
    /// escape hatch: an application-facing read names the scope
    /// it wants, never a table string.
    pub async fn scan_facts(&self) -> Result<Vec<Value>, MemoryError> {
        let sql = crate::knowledge::queries::build_scan_nonsemantic_facts_query();
        self.db.query_rows(&sql, None).await
    }

    /// Scans the same complete nonsemantic fact set after applying the shared bi-temporal visibility rule.
    pub async fn scan_facts_as_of(&self, cutoff: &str) -> Result<Vec<Value>, MemoryError> {
        let (sql, vars) =
            crate::knowledge::queries::build_scan_nonsemantic_facts_as_of_query(cutoff);
        self.db.query_rows(&sql, Some(vars)).await
    }

    /// Active (not-yet-invalidated) facts in the bound Active Namespace.
    pub async fn select_active_facts(&self, limit: i32) -> Result<Vec<Value>, MemoryError> {
        let (sql, vars) = crate::knowledge::queries::build_select_active_facts_query(
            &crate::shared::temporal::normalize_dt(crate::shared::temporal::now()),
            limit,
        );
        self.db.query_rows(&sql, Some(vars)).await
    }
}

#[async_trait::async_trait]
impl crate::knowledge::api::FactEmbeddingMetadataReadPort for KnowledgeStoreClient {
    async fn count_facts(&self) -> Result<usize, MemoryError> {
        let response = self
            .db
            .query("SELECT count() AS count FROM fact GROUP ALL", None)
            .await?;
        let row = response
            .as_array()
            .and_then(|rows| rows.first())
            .ok_or_else(|| MemoryError::Storage("fact count query returned no row".to_string()))?;
        let count = row.get("count").and_then(Value::as_u64).ok_or_else(|| {
            MemoryError::Storage("fact count query returned an invalid count".to_string())
        })?;
        usize::try_from(count)
            .map_err(|_| MemoryError::Storage("fact count does not fit usize".to_string()))
    }

    async fn sample_stored_embedding_dimensions(
        &self,
        sample_size: usize,
    ) -> Result<Vec<usize>, MemoryError> {
        if sample_size == 0 {
            return Ok(Vec::new());
        }
        let limit = i64::try_from(sample_size).map_err(|_| {
            MemoryError::Validation("embedding metadata sample size is too large".to_string())
        })?;
        let response = self
            .db
            .query(
                "SELECT array::len(embedding) AS dimension FROM fact \
                 WHERE embedding IS NOT NONE AND embedding IS NOT NULL \
                 ORDER BY id ASC LIMIT $limit",
                Some(json!({"limit": limit})),
            )
            .await?;
        let rows = response.as_array().ok_or_else(|| {
            MemoryError::Storage("embedding dimension query returned invalid rows".to_string())
        })?;
        rows.iter()
            .map(|row| {
                let dimension = row
                    .get("dimension")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| {
                        MemoryError::Storage(
                            "embedding dimension query returned a non-integer dimension"
                                .to_string(),
                        )
                    })?;
                usize::try_from(dimension).map_err(|_| {
                    MemoryError::Storage("embedding dimension does not fit usize".to_string())
                })
            })
            .collect()
    }
}
