//! Explanation service — resolves episodes and facts for explain items,
//! computes shared graph insights, and builds citation-ready explain output.
//!
//! Reduces the God Object.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use chrono::Utc;
use serde_json::{Value, json};

use crate::error::MemoryError;
use crate::logging::{LogLevel, StdoutLogger};
use crate::memory::retrieval::graph_reads::GraphContext;
use crate::models::{
    AccessPayload, ExplainItem, ExplainRequest, GraphHubEntity, GraphInsights, Provenance,
    ProvenanceSource,
};
use crate::platform::log_event::log_event;
use crate::shared::temporal::{normalize_dt, now};
use crate::storage::{BoundDbClient, DbClient};

use crate::storage::value_helpers::string_from_value;

/// Prepare evidence for the public explanation response. The internal
/// capability still supports full provenance for direct Rust callers.
pub(crate) fn public_citation(
    item: &mut ExplainItem,
    supplied_content: bool,
    source_offset: Option<usize>,
    source_limit: Option<usize>,
    provenance_offset: Option<usize>,
) -> Result<(Value, Vec<&'static str>), MemoryError> {
    if !supplied_content {
        item.content.clear();
    }
    item.all_sources.sort_by(|a, b| {
        (a.relationship != "direct")
            .cmp(&(b.relationship != "direct"))
            .then_with(|| b.episode_t_ref.cmp(&a.episode_t_ref))
            .then_with(|| a.episode_id.cmp(&b.episode_id))
            .then_with(|| a.entity_path.cmp(&b.entity_path))
            .then_with(|| a.relationship.cmp(&b.relationship))
    });
    item.all_sources.dedup_by(|a, b| {
        a.episode_id == b.episode_id
            && a.relationship == b.relationship
            && a.entity_path == b.entity_path
    });
    let provenance_total = item.all_sources.len();
    let provenance_start = provenance_offset.unwrap_or_default();
    if provenance_start > provenance_total {
        return Err(MemoryError::Validation(
            "provenance_offset exceeds the source count".into(),
        ));
    }
    let mut reasons = Vec::new();
    item.all_sources = item
        .all_sources
        .drain(..)
        .skip(provenance_start)
        .take(20)
        .collect();
    for source in &mut item.all_sources {
        source.episode_content.clear();
    }
    let provenance_next = provenance_start + item.all_sources.len();
    let provenance_next = (provenance_next < provenance_total).then_some(provenance_next);
    if provenance_next.is_some() {
        reasons.push("provenance_truncated");
    }
    let quote_supplied = !item.quote.is_empty();
    let source = item.citation_context.take();
    if source_offset.is_some() && source.is_none() {
        return Err(MemoryError::Validation(
            "explicit source read requires an available episode".into(),
        ));
    }
    let mut citation = json!({
        "citation_context_mode": "none",
        "citation_context_exact": false,
        "citation_context_covers_entire_source": false,
        "quote_supplied": quote_supplied,
        "quote_returned": quote_supplied,
        "quote_complete": quote_supplied,
        "quote_verified": false,
        "quote_anchored": false,
        "quote_contained_in_window": false,
        "content_truncated": false,
        "provenance_total_count": provenance_total,
        "provenance_next_offset": provenance_next,
    });
    let mut verified = false;
    if let Some(source) = source {
        let total = source.chars().count();
        let anchor = quote_supplied
            .then(|| source.find(&item.quote))
            .flatten()
            .map(|byte| source[..byte].chars().count());
        verified = anchor.is_some();
        let start = source_offset.unwrap_or_else(|| anchor.unwrap_or_default().saturating_sub(600));
        let limit = if source_offset.is_some() {
            source_limit.unwrap_or(8000)
        } else {
            1200
        };
        if start > total || (start < total && limit == 0) {
            return Err(MemoryError::Validation("invalid source range".into()));
        }
        let mut window = String::new();
        let mut remaining_bytes: usize = 20 * 1024;
        let mut returned = 0;
        for scalar in source.chars().skip(start).take(limit) {
            let bytes = match scalar {
                '"' | '\\' | '\n' | '\r' | '\t' | '\u{8}' | '\u{c}' => 2,
                scalar if scalar <= '\u{1f}' => 6,
                scalar => scalar.len_utf8(),
            };
            let Some(remaining) = remaining_bytes.checked_sub(bytes) else {
                break;
            };
            remaining_bytes = remaining;
            returned += 1;
            window.push(scalar);
        }
        let end = start + returned;
        let explicit = source_offset.is_some();
        citation["citation_context_mode"] = json!(if explicit {
            "source_window"
        } else if verified {
            "quote_anchored"
        } else {
            "source_window"
        });
        citation["citation_context_exact"] = json!(true);
        citation["citation_context_start_offset"] = json!(start);
        citation["citation_context_scalars_returned"] = json!(returned);
        citation["citation_context_scalars_total"] = json!(total);
        citation["citation_context_covers_entire_source"] = json!(start == 0 && end == total);
        citation["quote_verified"] = json!(verified);
        citation["quote_anchored"] = json!(verified && !explicit);
        citation["quote_contained_in_window"] = json!(anchor.is_some_and(|anchor| {
            anchor >= start && anchor + item.quote.chars().count() <= end
        }));
        if explicit {
            citation["citation_context_next_offset"] = json!((end < total).then_some(end));
            if end < total {
                reasons.push("source_window_incomplete");
            }
            if returned < limit.min(total - start) {
                reasons.extend(["citation_window_incomplete", "response_budget_applied"]);
            }
        }
        item.citation_context = Some(window);
    }
    if quote_supplied && !verified {
        reasons.push("quote_unverified");
    }
    citation["partial_reasons"] = json!(reasons);
    Ok((citation, reasons))
}

/// How an item-level provenance lookup failure is handled.
///
/// A wrong-kind id is a legitimate outcome for `explain`: callers
/// pass whatever id they hold, and an item whose `source_episode`
/// names another kind simply has no episode provenance. That is
/// the same outcome as an id that no longer exists, so it is
/// absorbed rather than failing the whole pack.
///
/// Every other error is real and must propagate. Suppressing them
/// would turn a storage outage into a silently degraded response,
/// so this classification is the whole safety property and is
/// tested directly.
fn provenance_lookup_error(
    error: MemoryError,
) -> Result<Option<serde_json::Map<String, Value>>, MemoryError> {
    match error {
        MemoryError::Validation(_) => Ok(None),
        other => Err(other),
    }
}

/// Handles `explain` orchestration: episode/fact resolution, provenance
/// collection, graph insights, and explain item construction.
#[derive(Clone)]
pub struct ExplanationService {
    db: BoundDbClient,
    logger: StdoutLogger,
}

impl ExplanationService {
    pub fn new(
        db_client: Arc<dyn DbClient>,
        logger: StdoutLogger,
        active_namespace: String,
    ) -> Self {
        Self {
            db: BoundDbClient::new(db_client, active_namespace),
            logger,
        }
    }
}

impl GraphContext for ExplanationService {
    fn knowledge_graph_store(&self) -> crate::knowledge::graph_store::KnowledgeGraphStore {
        crate::knowledge::graph_store::KnowledgeGraphStore::from_bound(self.db.clone())
    }
    fn logger(&self) -> &StdoutLogger {
        &self.logger
    }
}

impl ExplanationService {
    pub async fn explain(
        &self,
        request: ExplainRequest,
        access: Option<AccessPayload>,
    ) -> Result<Vec<ExplainItem>, MemoryError> {
        let access_policy = access.clone().unwrap_or_default();

        // --- Phase 1: resolve episodes / facts, collect all entity_links ---
        struct ResolvedItem {
            item: ExplainItem,
            episode: Option<crate::models::Episode>,
            fact_record: crate::storage::RecordLookup,
            entity_links: Vec<String>,
        }

        let mut resolved = Vec::with_capacity(request.context_pack.len());
        let mut all_entity_links: HashSet<String> = HashSet::new();
        // One resolve per distinct id for the whole call: several items routinely
        // cite the same episode (the seed of a context pack) or the same fact.
        let mut episode_cache: HashMap<String, Option<crate::models::Episode>> = HashMap::new();
        let mut fact_cache: HashMap<String, crate::storage::RecordLookup> = HashMap::new();

        let sources = crate::memory::EpisodeContextStore::from_bound(self.db.clone());
        let withheld = sources
            .withheld_sources(
                request
                    .context_pack
                    .iter()
                    .map(|item| item.source_episode.as_str()),
                &access_policy,
            )
            .await?;
        for item in request.context_pack {
            if item.source_episode.is_empty() {
                return Err(MemoryError::Validation(
                    "source_episode is required for explain items".into(),
                ));
            }
            if withheld.contains(&item.source_episode) {
                // Use the ordinary unavailable outcome without allowing the
                // fact to contribute entity links to other items in the pack.
                resolved.push(ResolvedItem {
                    item,
                    episode: None,
                    fact_record: None,
                    entity_links: vec![],
                });
                continue;
            }
            // A source_episode that is not an episode is not an
            // error: explain reports what it can and leaves the
            // item's provenance empty, the same as it does for an
            // episode id that no longer exists. The owner-scoped
            // accessor refuses the cross-kind read; this absorbs
            // the refusal rather than failing the whole pack.
            let episode = if let Some(cached) = episode_cache.get(&item.source_episode) {
                cached.clone()
            } else {
                let record = match self.find_episode_record(&item.source_episode).await {
                    Ok(record) => record,
                    Err(error) => provenance_lookup_error(error)?,
                };
                let record = record.filter(|record| {
                    crate::memory::retrieval::filtering::episode_record_allowed_object(
                        record,
                        &access_policy,
                    )
                });
                let episode = record
                    .as_ref()
                    .and_then(crate::memory::record_parsing::episode_from_record);
                episode_cache.insert(item.source_episode.clone(), episode.clone());
                episode
            };

            // The access-checked fact record is resolved once and kept for
            // Phase 3, which needs it for its provenance merge.
            let fact_record = if let Some(ref fact_id) = item.fact_id {
                // Same policy for the fact side: an id that names
                // another kind contributes no entity links.
                if let Some(cached) = fact_cache.get(fact_id) {
                    cached.clone()
                } else {
                    let record = match self.find_fact_record(fact_id).await {
                        Ok(record) => record,
                        Err(error) => provenance_lookup_error(error)?,
                    };
                    let record = record.filter(|record| {
                        crate::memory::retrieval::filtering::fact_record_allowed_object(
                            record,
                            &access_policy,
                            &[],
                        )
                    });
                    fact_cache.insert(fact_id.clone(), record.clone());
                    record
                }
            } else {
                None
            };
            // A fact can enrich only its own selected source. Keep the lookup
            // cache independent of this item's source selection.
            let fact_record = fact_record.filter(|record| {
                record
                    .get("source_episode")
                    .and_then(string_from_value)
                    .as_deref()
                    == Some(item.source_episode.as_str())
            });
            let entity_links = fact_record
                .as_ref()
                .and_then(|record| {
                    record
                        .get("entity_links")
                        .and_then(|value| value.as_array())
                        .map(|links| {
                            links
                                .iter()
                                .filter_map(|value| value.as_str().map(String::from))
                                .collect::<Vec<_>>()
                        })
                })
                .unwrap_or_default();
            for link in &entity_links {
                all_entity_links.insert(link.clone());
            }

            resolved.push(ResolvedItem {
                item,
                episode,
                fact_record,
                entity_links,
            });
        }

        // --- Phase 2: shared graph insights (computed once for the batch) ---
        let entity_links_vec: Vec<String> = all_entity_links.into_iter().collect();
        let shared_insights = self.build_graph_insights_batched(&entity_links_vec).await?;

        // --- Phase 3: build explain items with cached provenance ---
        let mut episode_via_entity_cache: HashMap<String, Vec<crate::models::Episode>> =
            HashMap::new();
        let mut explanations = Vec::with_capacity(resolved.len());

        for resolved_item in resolved {
            // Track fact access regardless of whether the episode is found
            if let Some(ref fact_id) = resolved_item.item.fact_id
                && resolved_item.fact_record.is_some()
                && let Err(err) = self.record_fact_access(fact_id, 3).await
            {
                self.logger.log(
                    log_event(
                        "explain.access_track_error",
                        json!({}),
                        json!({"error_code": err.code()}),
                        access.as_ref(),
                        None,
                        None,
                    ),
                    err.log_level(),
                );
            }

            let Some(episode) = resolved_item.episode else {
                let mut item = resolved_item.item;
                item.provenance = json!({});
                item.citation_context = None;
                item.all_sources.clear();
                item.graph_insights = None;
                item.t_ref = None;
                item.t_ingested = None;
                item.fact_age_days = None;
                item.decayed_confidence = None;
                item.ingestion_method = None;
                explanations.push(item);
                continue;
            };

            let all_sources = self
                .collect_provenance_sources_cached(
                    &episode,
                    &resolved_item.entity_links,
                    &access_policy,
                    &mut episode_via_entity_cache,
                )
                .await?;

            // Build provenance for the explain response: merge episode-level
            // info with the fact's structured provenance (ingestion_method, etc.).
            let fact_source = resolved_item
                .fact_record
                .as_ref()
                .and_then(|record| record.get("source_episode"))
                .and_then(string_from_value);
            let evidence_kind = if fact_source.as_deref() == Some(episode.episode_id.as_str()) {
                "canonical_fact"
            } else if resolved_item
                .item
                .fact_id
                .as_deref()
                .and_then(|id| id.strip_prefix("episode_fallback:"))
                == Some(episode.episode_id.as_str())
            {
                "episode_fallback"
            } else {
                "source_only"
            };
            let mut explain_provenance = json!({
                "evidence_kind": evidence_kind,
                "source_episode": episode.episode_id,
                "source_type": episode.source_type,
                "source_id": episode.source_id,
            });
            let mut fact_age_days: Option<i64> = None;
            let mut decayed_confidence: Option<f64> = None;
            let mut ingestion_method: Option<String> = None;

            if let Some(record) = resolved_item.fact_record.as_ref() {
                let prov_value = record.get("provenance").cloned().unwrap_or(Value::Null);
                let fact_prov = Provenance::from_json_value(&prov_value);
                if let Some(map) = explain_provenance.as_object_mut() {
                    if !fact_prov.ingestion_method.is_empty() {
                        map.insert(
                            "ingestion_method".to_string(),
                            json!(fact_prov.ingestion_method),
                        );
                    }
                    if let Some(strategy) = &fact_prov.extraction_strategy {
                        map.insert("extraction_strategy".to_string(), json!(strategy));
                    }
                }
                ingestion_method = Some(fact_prov.ingestion_method);

                // Compute fact_age_days from t_valid
                if let Some(t_valid_str) = record.get("t_valid").and_then(string_from_value)
                    && let Ok(t_valid) = chrono::DateTime::parse_from_rfc3339(&t_valid_str)
                {
                    let age = Utc::now()
                        .signed_duration_since(t_valid.with_timezone(&Utc))
                        .num_days();
                    fact_age_days = Some(age);
                }

                // Compute decayed_confidence
                if let Some(conf) = record.get("confidence").and_then(|v| v.as_f64())
                    && let Some(age) = fact_age_days
                {
                    let half_life_days = if record
                        .get("fact_type")
                        .and_then(string_from_value)
                        .is_some_and(|ft| ft == "metric")
                    {
                        crate::models::Fact::METRIC_HALF_LIFE_DAYS
                    } else {
                        crate::models::Fact::DEFAULT_HALF_LIFE_DAYS
                    };
                    let decay = 2.0_f64.powf(-age as f64 / half_life_days);
                    decayed_confidence = Some(conf * decay);
                }
            }

            let explanation = ExplainItem {
                fact_id: resolved_item.item.fact_id,
                content: if resolved_item.item.content.is_empty() {
                    episode.content.clone()
                } else {
                    resolved_item.item.content
                },
                quote: resolved_item.item.quote,
                source_episode: resolved_item.item.source_episode,
                t_ref: episode.t_ref,
                t_ingested: Some(episode.t_ingested),
                provenance: explain_provenance,
                citation_context: Some(episode.content.clone()),
                all_sources,
                graph_insights: shared_insights.clone(),
                fact_age_days,
                decayed_confidence,
                ingestion_method,
            };

            explanations.push(explanation);
        }

        self.logger.log(
            log_event(
                "explain",
                json!({"count": explanations.len()}),
                json!({"count": explanations.len()}),
                access.as_ref(),
                None,
                None,
            ),
            LogLevel::Info,
        );

        Ok(explanations)
    }

    // ─── Private helpers ───────────────────────────────────────────────────

    pub(crate) async fn find_episode_record(
        &self,
        episode_id: &str,
    ) -> Result<crate::storage::RecordLookup, MemoryError> {
        crate::storage::owner_scoped_read(
            crate::memory::episode_store::EpisodeStoreClient::from_bound(self.db.clone())
                .select_episode(episode_id)
                .await,
        )
    }

    pub(crate) async fn find_fact_record(
        &self,
        fact_id: &str,
    ) -> Result<crate::storage::RecordLookup, MemoryError> {
        crate::storage::owner_scoped_read(
            crate::knowledge::FactStoreClient::from_bound(self.db.clone())
                .select_fact(fact_id)
                .await,
        )
    }

    pub(crate) async fn record_fact_access(
        &self,
        fact_id: &str,
        boost: i64,
    ) -> Result<(), MemoryError> {
        crate::memory::fact_access_store::FactAccessStore::from_bound(self.db.clone())
            .record_fact_access(fact_id, boost)
            .await
    }

    async fn find_episodes_via_entity(
        &self,
        entity_id: &str,
        access: &AccessPayload,
    ) -> Result<Vec<crate::models::Episode>, MemoryError> {
        let sources = crate::memory::EpisodeContextStore::from_bound(self.db.clone());
        let rows = sources
            .select_episodes_via_entity(entity_id, access.allowed_tags.as_deref())
            .await?;

        let mut episodes: Vec<crate::models::Episode> = rows
            .iter()
            .filter(|value| {
                crate::memory::retrieval::filtering::episode_record_allowed(value, access)
            })
            .filter_map(|value| {
                let obj = value.as_object()?;
                crate::memory::record_parsing::episode_from_record(obj)
            })
            .collect();

        sources
            .retain_visible_sources(&mut episodes, access, |ep| &ep.episode_id)
            .await?;
        Ok(episodes)
    }

    /// Computes graph insights once for a batch of entity links (reduced explain budget).
    async fn build_graph_insights_batched(
        &self,
        entity_links: &[String],
    ) -> Result<Option<GraphInsights>, MemoryError> {
        const MAX_GRAPH_INSIGHT_LINKED_ENTITIES: usize = 8;
        const MAX_GRAPH_INSIGHT_HUBS: i32 = 5;
        const MAX_GRAPH_INSIGHT_CONNECTIONS: usize = 5;

        let mut seen_linked_entities = HashSet::new();
        let linked_entities = entity_links
            .iter()
            .filter(|entity_id| entity_id.starts_with("entity:"))
            .filter(|entity_id| seen_linked_entities.insert((**entity_id).clone()))
            .take(MAX_GRAPH_INSIGHT_LINKED_ENTITIES)
            .cloned()
            .collect::<Vec<_>>();
        if linked_entities.is_empty() {
            self.logger.log(
                log_event(
                    "explain.graph_insights.skipped",
                    json!({}),
                    json!({"reason": "no_linked_entities"}),
                    None,
                    None,
                    None,
                ),
                LogLevel::Trace,
            );
            return Ok(None);
        }

        self.logger.log(
            log_event(
                "explain.graph_insights.start",
                json!({
                    "linked_entity_count": linked_entities.len(),
                }),
                json!({}),
                None,
                None,
                None,
            ),
            LogLevel::Debug,
        );

        let budget = crate::platform::traversal_budget::GraphTraversalBudget::EXPLAIN;
        let cutoff = now();
        // Read the communities once for the whole batch. The surprising-connection
        // scan needs them to seed each entity's community membership, and loading
        // them per linked entity meant up to eight full `community` table reads
        // inside a single explain request.
        let communities = self
            .knowledge_graph_store()
            .select_communities()
            .await?
            .into_iter()
            .filter_map(|record| {
                crate::memory::retrieval::graph_reads::graph_community_from_value(&record)
            })
            .collect::<Vec<_>>();
        let hub_entities = crate::memory::retrieval::graph_reads::find_hub_entities(
            self,
            cutoff,
            MAX_GRAPH_INSIGHT_HUBS,
            budget,
        )
        .await?
        .into_iter()
        .map(|hub| GraphHubEntity {
            entity_id: hub.entity_id,
            canonical_name: hub.canonical_name,
            degree: hub.degree,
        })
        .collect::<Vec<_>>();

        let mut surprising_connections = Vec::new();
        let mut seen_connections = HashSet::new();

        for entity_id in linked_entities {
            for connection in
                crate::memory::retrieval::graph_surprising::find_surprising_connections(
                    self,
                    &entity_id,
                    3,
                    budget,
                    &communities,
                )
                .await?
            {
                let key = format!(
                    "{}->{}",
                    connection.source_entity_id, connection.target_entity_id
                );
                if seen_connections.insert(key) {
                    surprising_connections.push(connection);
                }
                if surprising_connections.len() >= MAX_GRAPH_INSIGHT_CONNECTIONS {
                    break;
                }
            }

            if surprising_connections.len() >= MAX_GRAPH_INSIGHT_CONNECTIONS {
                break;
            }
        }

        surprising_connections.sort_by(|left, right| {
            left.hop_count
                .cmp(&right.hop_count)
                .then_with(|| left.target_entity_name.cmp(&right.target_entity_name))
                .then_with(|| left.target_entity_id.cmp(&right.target_entity_id))
        });

        self.logger.log(
            log_event(
                "explain.graph_insights.done",
                json!({}),
                json!({
                    "hub_entities": hub_entities.len(),
                    "surprising_connections": surprising_connections.len(),
                }),
                None,
                None,
                None,
            ),
            LogLevel::Trace,
        );

        Ok(Some(GraphInsights {
            hub_entities,
            surprising_connections,
        }))
    }

    /// Collects provenance sources for an explain item, using an episode-via-entity cache
    /// to avoid redundant `find_episodes_via_entity` calls for the same entity across items.
    async fn collect_provenance_sources_cached(
        &self,
        primary_episode: &crate::models::Episode,
        entity_links: &[String],
        access: &AccessPayload,
        cache: &mut HashMap<String, Vec<crate::models::Episode>>,
    ) -> Result<Vec<ProvenanceSource>, MemoryError> {
        let mut sources = Vec::new();

        // 1. Add direct source episode
        sources.push(ProvenanceSource {
            episode_id: primary_episode.episode_id.clone(),
            episode_content: primary_episode.content.clone(),
            episode_t_ref: primary_episode.t_ref.map(normalize_dt),
            relationship: "direct".to_string(),
            entity_path: None,
        });

        // 2. Traverse entity_links to find connected episodes (cache-aware)
        for entity_id in entity_links {
            let linked_episodes = if let Some(cached) = cache.get(entity_id) {
                cached.clone()
            } else {
                let episodes = self.find_episodes_via_entity(entity_id, access).await?;
                cache.insert(entity_id.clone(), episodes.clone());
                episodes
            };

            for ep in linked_episodes {
                // Skip if this is the primary source (already added)
                if ep.episode_id == primary_episode.episode_id {
                    continue;
                }

                sources.push(ProvenanceSource {
                    episode_id: ep.episode_id.clone(),
                    episode_content: ep.content.clone(),
                    episode_t_ref: ep.t_ref.map(normalize_dt),
                    relationship: "linked".to_string(),
                    entity_path: Some(format!("{} -> {}", primary_episode.episode_id, entity_id)),
                });
            }
        }

        // Sort: direct first, then by t_ref descending
        sources.sort_by(|a, b| {
            if a.relationship == "direct" {
                std::cmp::Ordering::Less
            } else if b.relationship == "direct" {
                std::cmp::Ordering::Greater
            } else {
                b.episode_t_ref.cmp(&a.episode_t_ref)
            }
        });

        Ok(sources)
    }
}
pub(super) fn conflict_quotes(
    pairs: &[[&str; 2]],
    rows: &[Value],
) -> Vec<[super::api::ConflictQuote; 2]> {
    let quotes = rows
        .iter()
        .filter_map(|row| {
            let source_id = row["source"].as_str()?;
            let claim_id = row["assertion"].as_str()?;
            let quote = row["quote"].as_str()?;
            if !super::episode_store::valid_source_id(source_id) || !claim_id.starts_with("claim_")
            {
                return None;
            }
            Some((
                row["claim_id"].as_str()?,
                super::api::ConflictQuote {
                    source_id: source_id.into(),
                    claim_id: claim_id.into(),
                    quote: (row["original"].as_str()?.contains(quote) && !quote.trim().is_empty())
                        .then(|| quote.to_owned()),
                },
            ))
        })
        .collect::<HashMap<_, _>>();
    pairs
        .iter()
        .filter_map(|[a, b]| {
            let mut pair = [quotes.get(a)?.clone(), quotes.get(b)?.clone()];
            pair.sort();
            Some(pair)
        })
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect()
}

#[cfg(test)]
mod tests {
    //! Tests: drive validation into the owner-scoped accessors
    //! behind `ExplanationService::find_episode_record` and
    //! `find_fact_record`. Each goes through the store that owns
    //! that record kind, so a cross-kind id is refused.

    use super::*;
    use crate::error::MemoryError;
    use crate::service::mock_db::MockDbClient;

    fn make_service() -> ExplanationService {
        ExplanationService::new(
            Arc::new(MockDbClient::new()),
            StdoutLogger::new("warn"),
            "org".to_string(),
        )
    }

    #[tokio::test]
    async fn find_episode_record_rejects_bare_hex() {
        let svc = make_service();
        let result = svc.find_episode_record("474b2d8b81b3feabf832ef08").await;
        std::assert_matches!(result, Err(MemoryError::Validation(_)));
    }

    #[tokio::test]
    async fn find_episode_record_rejects_empty_id_part() {
        let svc = make_service();
        let result = svc.find_episode_record("episode:").await;
        std::assert_matches!(result, Err(MemoryError::Validation(_)));
    }

    #[tokio::test]
    async fn find_fact_record_rejects_bare_hex() {
        let svc = make_service();
        let result = svc.find_fact_record("072d682d0d467aa94aad684d").await;
        std::assert_matches!(result, Err(MemoryError::Validation(_)));
    }

    #[test]
    fn a_wrong_kind_lookup_is_absorbed_but_a_storage_failure_is_not() {
        // The cross-kind refusal from an owner-scoped accessor is an
        // expected outcome and yields "no provenance for this item".
        let absorbed = provenance_lookup_error(MemoryError::Validation(
            "record_id 'task:obj' is not a episode record id".into(),
        ));
        std::assert_matches!(
            absorbed,
            Ok(None),
            "a wrong-kind id must degrade to no provenance, got {absorbed:?}"
        );

        // Anything else is a real failure. If a storage error were
        // absorbed here, a database outage would look like a
        // successful explain with empty provenance, which is exactly
        // the kind of silent degradation this policy must not allow.
        std::assert_matches!(
            provenance_lookup_error(MemoryError::Storage("connection refused".into())),
            Err(MemoryError::Storage(message)) if message == "connection refused",
            "a storage failure must propagate, not degrade to no provenance"
        );
        std::assert_matches!(
            provenance_lookup_error(MemoryError::ConfigInvalid("missing key".into())),
            Err(MemoryError::ConfigInvalid(message)) if message == "missing key",
            "a configuration failure must propagate, not degrade to no provenance"
        );
    }

    #[tokio::test]
    async fn find_fact_record_rejects_empty_id_part() {
        let svc = make_service();
        let result = svc.find_fact_record("fact:").await;
        std::assert_matches!(result, Err(MemoryError::Validation(_)));
    }

    #[tokio::test]
    async fn find_episode_record_accepts_wellformed_episode_id() {
        // Sanity: well-formed ids pass validation and reach the DB (mock returns None).
        let svc = make_service();
        let result = svc.find_episode_record("episode:doesnotexist").await;
        assert!(
            result.is_ok(),
            "well-formed id must pass validation: {result:?}"
        );
    }

    /// Counts every read of the `community` table.
    #[derive(Default)]
    struct CountingDbClient {
        community_selects: std::sync::atomic::AtomicUsize,
    }

    #[async_trait::async_trait]
    impl crate::storage::client::DbClient for CountingDbClient {
        async fn select_one(
            &self,
            record_id: &str,
            _ns: &str,
        ) -> Result<Option<Value>, MemoryError> {
            Ok(Some(
                json!({"entity_id": record_id, "canonical_name": record_id}),
            ))
        }

        async fn select_table(
            &self,
            table: crate::storage::table_scope::OwnedTable,
            _ns: &str,
        ) -> Result<Vec<Value>, MemoryError> {
            if table.as_str() == "community" {
                self.community_selects
                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
            Ok(vec![])
        }

        async fn create(
            &self,
            _: &str,
            _: Value,
            _: &str,
            _: &[&str],
        ) -> Result<Value, MemoryError> {
            Ok(Value::Null)
        }

        async fn update(
            &self,
            _: &str,
            _: Value,
            _: &str,
            _: &[&str],
        ) -> Result<Value, MemoryError> {
            Ok(Value::Null)
        }

        async fn query(
            &self,
            sql: &str,
            _vars: Option<Value>,
            _ns: &str,
        ) -> Result<Value, MemoryError> {
            if sql.contains("FROM edge") || sql.contains("FROM $candidates") {
                Ok(Value::Array(Vec::new()))
            } else {
                Ok(Value::Null)
            }
        }

        async fn apply_migrations(&self, _ns: &str) -> Result<(), MemoryError> {
            Ok(())
        }
    }

    #[tokio::test]
    async fn explain_batch_fetches_communities_once() {
        let db = Arc::new(CountingDbClient::default());
        let svc = ExplanationService::new(db.clone(), StdoutLogger::new("warn"), "org".to_string());
        // The batch's observable cost contract is how many times it reaches for
        // the community table: once for the whole batch, not once per linked
        // entity. The empty fake data keeps the traversal itself out of the way;
        // `.expect(...)` still requires the batch to have run against the links.
        let _insights = svc
            .build_graph_insights_batched(&[
                "entity:a".to_string(),
                "entity:b".to_string(),
                "entity:c".to_string(),
            ])
            .await
            .expect("insights")
            .expect("batch has linked entities");
        assert_eq!(
            db.community_selects
                .load(std::sync::atomic::Ordering::Relaxed),
            1,
            "one community load per batch, not one per entity"
        );
    }

    /// Records every `select_one` id so a test can assert how many times an
    /// item's episode or fact was fetched.
    #[derive(Default)]
    struct LookupCountingDbClient {
        selected_ids: std::sync::Mutex<Vec<String>>,
    }

    impl LookupCountingDbClient {
        fn select_one_count(&self, id: &str) -> usize {
            self.selected_ids
                .lock()
                .expect("lock")
                .iter()
                .filter(|seen| seen.as_str() == id)
                .count()
        }
    }

    #[async_trait::async_trait]
    impl crate::storage::client::DbClient for LookupCountingDbClient {
        async fn select_one(
            &self,
            record_id: &str,
            _ns: &str,
        ) -> Result<Option<Value>, MemoryError> {
            self.selected_ids
                .lock()
                .expect("lock")
                .push(record_id.to_string());
            if let Some(key) = record_id.strip_prefix("episode:") {
                Ok(Some(json!({
                    "episode_id": record_id,
                    "source_type": "email",
                    "source_id": format!("src-{key}"),
                    "content": format!("content {key}"),
                    "t_ref": "2026-01-01T00:00:00Z",
                    "t_ingested": "2026-01-01T00:00:00Z",
                })))
            } else if record_id.starts_with("fact:") {
                Ok(Some(json!({
                    "fact_id": record_id,
                    "entity_links": [],
                    "provenance": {},
                    "t_valid": "2026-01-01T00:00:00Z",
                    "confidence": 1.0,
                    "fact_type": "note",
                })))
            } else {
                Ok(None)
            }
        }

        async fn select_table(
            &self,
            _table: crate::storage::table_scope::OwnedTable,
            _ns: &str,
        ) -> Result<Vec<Value>, MemoryError> {
            Ok(vec![])
        }

        async fn create(
            &self,
            _: &str,
            _: Value,
            _: &str,
            _: &[&str],
        ) -> Result<Value, MemoryError> {
            Ok(Value::Null)
        }

        async fn update(
            &self,
            _: &str,
            _: Value,
            _: &str,
            _: &[&str],
        ) -> Result<Value, MemoryError> {
            Ok(Value::Null)
        }

        async fn query(
            &self,
            sql: &str,
            _vars: Option<Value>,
            _ns: &str,
        ) -> Result<Value, MemoryError> {
            if sql.contains("FROM edge") || sql.contains("FROM $candidates") {
                Ok(Value::Array(Vec::new()))
            } else {
                Ok(Value::Null)
            }
        }

        async fn apply_migrations(&self, _ns: &str) -> Result<(), MemoryError> {
            Ok(())
        }
    }

    fn explain_item(episode: &str, fact: &str) -> ExplainItem {
        ExplainItem {
            fact_id: Some(fact.to_string()),
            content: "item".to_string(),
            source_episode: episode.to_string(),
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn explain_fetches_each_unique_episode_and_fact_once() {
        let db = Arc::new(LookupCountingDbClient::default());
        let svc = ExplanationService::new(db.clone(), StdoutLogger::new("warn"), "org".to_string());
        // Two items share an episode and a fact; a third uses a distinct pair.
        // Each unique id must be resolved once for the whole call, however many
        // items reference it.
        svc.explain(
            ExplainRequest {
                context_pack: vec![
                    explain_item("episode:e1", "fact:f1"),
                    explain_item("episode:e1", "fact:f1"),
                    explain_item("episode:e2", "fact:f2"),
                ],
                compact: true,
            },
            None,
        )
        .await
        .expect("explain");

        assert_eq!(
            db.select_one_count("episode:e1"),
            1,
            "shared episode fetched once"
        );
        assert_eq!(
            db.select_one_count("episode:e2"),
            1,
            "distinct episode fetched once"
        );
        assert_eq!(
            db.select_one_count("fact:f1"),
            1,
            "shared fact fetched once"
        );
        assert_eq!(
            db.select_one_count("fact:f2"),
            1,
            "distinct fact fetched once"
        );
    }
}
