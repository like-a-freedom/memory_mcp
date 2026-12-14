use super::*;
use crate::config::DEFAULT_EMBEDDING_DIMENSION;
use crate::service::EmbeddingProvider;
use crate::service::mock_db::MockDbClient;
use crate::storage::DbClient;
use async_trait::async_trait;
use chrono::{TimeZone, Utc};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

fn reads_fact_access(sql: &str) -> bool {
    sql.starts_with("SELECT ") && sql.contains("type::record('fact_access', $key)")
}

fn reads_blocked_sources(sql: &str) -> bool {
    sql.contains("FROM $candidates WHERE") && sql.contains("episode_id")
}

fn reads_linked_facts(sql: &str) -> bool {
    sql.contains("FROM fact") && sql.contains("entity_links CONTAINSANY $entity_links")
}

fn reads_revision_clock(sql: &str) -> bool {
    sql.contains("FROM knowledge_revision_clock:active")
}

fn initialized_revision() -> Value {
    json!([{"latest_revision": 1}])
}

fn retrieval_db() -> MockDbClient {
    MockDbClient::new()
        .expect_query_with(reads_revision_clock, |_, _| Ok(initialized_revision()))
        .expect_query_with(reads_blocked_sources, |_, _| Ok(json!([])))
        .expect_query_with(reads_fact_access, |_, _| Ok(json!([])))
}

fn grouped_rows(sql: &str, mut rows_for_index: impl FnMut(usize) -> Vec<Value>) -> Value {
    if sql.contains("array::min([term_rank") {
        return Value::Array(
            (0..sql.matches("content @1@ ").count())
                .flat_map(&mut rows_for_index)
                .collect(),
        );
    }
    let group_count = crate::service::mock_db::grouped_select_queries(sql).len();
    Value::Array(
        (0..group_count)
            .map(|index| Value::Array(rows_for_index(index)))
            .collect(),
    )
}

fn grouped_fts_rows(sql: &str, mut rows_for_term: impl FnMut(&str) -> Vec<Value>) -> Value {
    let terms = sql
        .split("content @1@ ")
        .skip(1)
        .map(|literal| {
            literal
                .strip_prefix('"')
                .and_then(|literal| literal.split('"').next())
                .expect("FTS term literal")
        })
        .collect::<Vec<_>>();
    assert!(!terms.is_empty(), "FTS query contains subqueries");
    if sql.contains("array::min([term_rank") {
        Value::Array(terms.into_iter().flat_map(&mut rows_for_term).collect())
    } else {
        Value::Array(
            terms
                .into_iter()
                .map(|term| Value::Array(rows_for_term(term)))
                .collect(),
        )
    }
}

#[test]
fn only_real_fact_ids_are_access_trackable() {
    // A real fact record: heat is recorded.
    assert!(is_fact_access_trackable("fact:abc123"));

    // Synthesised view ids. Each of these reaches
    // `track_fact_accesses` in production (map, facets and
    // episode-fallback views), and each is refused by the
    // fact-scoped access writer, so none may be recorded.
    for synthetic in [
        "map:hub:entity:58c3bf0176e35089f2dcce6d",
        "map:community:community:atlas-team",
        "facet:uncategorized",
        "facet:persona",
        "episode_fallback:episode:02f58543a58ded9a15e12912",
    ] {
        assert!(
            !is_fact_access_trackable(synthetic),
            "{synthetic} is a synthesised id and must not be access-tracked"
        );
    }

    // A record kind that is not a fact, reached through the
    // generic id space, is equally untrackable.
    for other in ["edge:abc", "episode:abc", "entity:abc", ""] {
        assert!(
            !is_fact_access_trackable(other),
            "{other} is not a fact record id and must not be access-tracked"
        );
    }
}

#[tokio::test]
async fn failed_middle_access_does_not_drop_duplicate_or_later_writes() {
    let attempts = Arc::new(AtomicUsize::new(0));
    let attempted_fact_ids = Arc::new(Mutex::new(Vec::new()));
    let responder_attempts = Arc::clone(&attempts);
    let responder_fact_ids = Arc::clone(&attempted_fact_ids);
    let db = crate::service::mock_db::MockDbClient::new().expect_query_with(
        |sql| sql.contains("access_count"),
        move |_sql, vars| {
            let fact_id = vars
                .and_then(|vars| vars.get("fact_id").cloned())
                .and_then(|value| value.as_str().map(str::to_owned))
                .expect("access update binds a fact id");
            responder_fact_ids
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .push(fact_id);
            let attempt = responder_attempts.fetch_add(1, Ordering::SeqCst);
            if attempt == 1 {
                Err(crate::error::MemoryError::Storage(
                    "injected middle access failure".to_string(),
                ))
            } else {
                Ok(Value::Array(Vec::new()))
            }
        },
    );
    let service = crate::service::MemoryService::new(
        Arc::new(db),
        "org".to_string(),
        "warn".to_string(),
        50,
        100,
    )
    .expect("service");
    let retrieval = crate::memory::retrieval_deps::AssembleContextDeps::from(&service);
    let items = ["fact:repeat", "fact:middle", "fact:repeat", "fact:later"]
        .into_iter()
        .map(|fact_id| AssembledContextItem {
            fact_id: fact_id.to_string(),
            ..AssembledContextItem::default()
        })
        .collect::<Vec<_>>();

    track_fact_accesses(&retrieval, &items, &crate::models::AccessPayload::default()).await;

    let attempted_fact_ids = attempted_fact_ids
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    assert_eq!(
        attempted_fact_ids.as_slice(),
        ["repeat", "middle", "repeat", "later"]
    );
    assert_eq!(attempts.load(Ordering::SeqCst), 4);
}

/// Seeds a `fact` record the way a real ingestion would, so the real
/// retrieval SQL (full-text `search::score`, bi-temporal visibility)
/// finds it identically to the canned mock records it replaces.
async fn seed_context_fact(
    db_client: &Arc<crate::storage::SurrealDbClient>,
    fact_id: &str,
    fact_type: &str,
    content: &str,
    t_valid: &str,
    source_episode: &str,
    index_keys: &[&str],
) {
    let now = normalize_dt(Utc::now());
    let embedding = vec![0.0f64; DEFAULT_EMBEDDING_DIMENSION];
    db_client
        .create(
            fact_id,
            json!({
                "fact_id": fact_id,
                "fact_type": fact_type,
                "content": content,
                "quote": content,
                "source_episode": format!("episode:{source_episode}"),
                "t_valid": crate::shared::temporal::normalize_dt(
                    chrono::DateTime::parse_from_rfc3339(t_valid)
                        .expect("t_valid")
                        .with_timezone(&Utc)
                ),
                "t_ingested": crate::shared::temporal::normalize_dt(
                    chrono::DateTime::parse_from_rfc3339(t_valid)
                        .expect("t_ingested")
                        .with_timezone(&Utc)
                ),
                "confidence": 0.8,
                "index_keys": index_keys,
                "access_count": 0,
                "entity_links": [],
                "scope": "org",
                "policy_tags": [],
                "provenance": {"source_episode": format!("episode:{source_episode}")},
                "embedding": embedding,
                "embedding_provider": "legacy-test",
                "embedding_model": "legacy-model",
                "embedding_dimension": DEFAULT_EMBEDDING_DIMENSION,
                "embedding_signature": Some("embsig:test"),
                "embedding_updated_at": now,
            }),
            "org",
            crate::knowledge::queries::FACT_TEMPORAL_FIELDS,
        )
        .await
        .expect("seed context fact");
}

#[tokio::test]
async fn assemble_context_marks_term_fallback_results_with_fallback_tier() {
    let service = crate::service::MemoryService::new(
        Arc::new(retrieval_db().expect_query_with(
            // The fallback is one ordered group per term. Return the
            // same row only for terms the original per-term query
            // would match.
            |sql| sql.contains("search::score"),
            |sql, vars| {
                if sql.starts_with("RETURN [") || sql.contains("array::min([term_rank") {
                    return Ok(grouped_fts_rows(sql, |term| match term {
                        "atlas" | "launch" | "checklist" => vec![json!({
                            "fact_id": "fact:fallback",
                            "fact_type": "note",
                            "content": "Atlas launch is scheduled.",
                            "quote": "Atlas launch is scheduled.",
                            "source_episode": "episode:1",
                            "t_valid": "2026-01-10T10:30:00Z",
                            "t_ingested": "2026-01-10T10:30:00Z",
                            "scope": "org"
                        })],
                        _ => vec![],
                    }));
                }
                let query = vars
                    .and_then(|vars| vars.get("query").cloned())
                    .and_then(|v| v.as_str().map(str::to_string));
                assert_eq!(query.as_deref(), Some("atlas launch checklist"));
                Ok(Value::Array(Vec::new()))
            },
        )),
        "org".to_string(),
        "warn".to_string(),
        50,
        100,
    )
    .expect("service");

    let items = assemble_context(
        &crate::memory::retrieval_deps::AssembleContextDeps::from(&service),
        AssembleContextRequest {
            query: "atlas launch checklist".to_string(),
            as_of: None,
            budget: 5,
            fact_types: vec![],
            view_mode: None,
            window_start: None,
            window_end: None,
            access: None,
            compact: crate::tools::parsers::default_compact(),
        },
    )
    .await
    .expect("assemble context with fallback result");

    assert_eq!(items.len(), 1);
    assert_eq!(items[0].retrieval_tier.as_deref(), Some("fallback"));
    assert!(items[0].rationale.contains("tier=fallback"));
}

#[tokio::test]
async fn assemble_context_falls_back_to_episode_content_when_no_facts_match() {
    let service = crate::service::MemoryService::new(
        Arc::new(retrieval_db().expect_query_with(
            |sql| {
                sql.starts_with("SELECT * FROM episode WHERE")
                    && sql.contains("string::contains(string::lowercase(content), $query)")
            },
            // The context store runs the episode-content fallback
            // through the core `query` op, so the assertion the old
            // fake made inline — that the query carries the user's
            // words — moves here rather than disappearing with it.
            |_sql, vars| {
                assert_eq!(
                    vars.and_then(|v| v.get("query")).cloned(),
                    Some(json!("hello world")),
                    "the episode fallback query must carry the user's words"
                );
                Ok(json!([{
                    "episode_id": "episode:doc",
                    "source_type": "document",
                    "source_id": "fixture:pdf",
                    "content": "Hello World from episode fallback.",
                    "t_ref": "2026-04-07T10:00:00Z",
                    "t_ingested": "2026-04-07T10:00:00Z",
                    "scope": "org",
                    "visibility_scope": "org",
                    "policy_tags": [],
                }]))
            },
        )),
        "org".to_string(),
        "warn".to_string(),
        50,
        100,
    )
    .expect("service");

    let items = assemble_context(
        &crate::memory::retrieval_deps::AssembleContextDeps::from(&service),
        AssembleContextRequest {
            query: "hello world".to_string(),
            as_of: Some(Utc::now()),
            budget: 5,
            fact_types: vec![],
            view_mode: None,
            window_start: None,
            window_end: None,
            access: None,
            compact: crate::tools::parsers::default_compact(),
        },
    )
    .await
    .expect("episode fallback context");

    assert_eq!(items.len(), 1);
    assert_eq!(items[0].source_episode, "episode:doc");
    assert_eq!(items[0].retrieval_tier.as_deref(), Some("fallback"));
    assert!(items[0].content.contains("Hello World"));
}

#[tokio::test]
async fn assemble_context_uses_db_side_community_lookup_for_summary_matches() {
    /// Stays a hand-written `DbClient`, deliberately.
    ///
    /// This is the one retrieval fake the consolidation does not absorb,
    /// and the reason is the assertion rather than the responses: the test
    /// counts how many times each query shape is issued and asserts both
    /// counts, which is how it proves the summary path goes through the
    /// indexed community lookup and not through a per-fact fallback.
    /// `MockDbClient`'s responders are stateless — they see a SQL and
    /// answer — and a stateless responder has nowhere to record that it was
    /// called.
    ///
    /// Making it expressible would mean giving a responder a shared
    /// counter, which is a capability with no second user today. When one
    /// arrives, migrate this fake then; do not build the counter earlier.
    struct CommunityLookupDbClient {
        community_lookup_calls: AtomicUsize,
        entity_link_fact_calls: AtomicUsize,
    }

    #[async_trait::async_trait]
    impl DbClient for CommunityLookupDbClient {
        async fn select_one(
            &self,
            _record_id: &str,
            _namespace: &str,
        ) -> Result<Option<Value>, MemoryError> {
            Ok(None)
        }

        async fn select_table(
            &self,
            table: crate::storage::table_scope::OwnedTable,
            _namespace: &str,
        ) -> Result<Vec<Value>, MemoryError> {
            assert_eq!(table.as_str(), "fact");
            Ok(vec![])
        }

        #[allow(clippy::too_many_arguments)]
        async fn create(
            &self,
            _record_id: &str,
            _content: Value,
            _namespace: &str,
            _temporal_fields: &[&str],
        ) -> Result<Value, MemoryError> {
            Ok(Value::Null)
        }

        async fn update(
            &self,
            _record_id: &str,
            _content: Value,
            _namespace: &str,
            _temporal_fields: &[&str],
        ) -> Result<Value, MemoryError> {
            Ok(Value::Null)
        }

        async fn query(
            &self,
            sql: &str,
            vars: Option<Value>,
            _namespace: &str,
        ) -> Result<Value, MemoryError> {
            if sql.starts_with("RETURN [") || sql.contains("array::min([term_rank") {
                return Ok(grouped_rows(sql, |_| Vec::new()));
            }
            if reads_revision_clock(sql) {
                return Ok(initialized_revision());
            }
            if reads_fact_access(sql) || reads_blocked_sources(sql) {
                return Ok(json!([]));
            }
            // The context store now runs the indexed community lookup and the
            // entity-link fact expansion through the core `query` op; serve
            // both here so the test can assert the DB-side paths are used.
            if sql.contains("FROM community") {
                self.community_lookup_calls.fetch_add(1, Ordering::SeqCst);
                if let Some(vars) = vars {
                    assert_eq!(vars["query"], json!("alice atlas"));
                }
                return Ok(json!([{
                    "community_id": "community:atlas",
                    "summary": "Alice and the Atlas project team",
                    "member_entities": ["entity:alice"]
                }]));
            }
            if sql.contains("search::score") {
                return Ok(json!([]));
            }
            if reads_linked_facts(sql) {
                self.entity_link_fact_calls.fetch_add(1, Ordering::SeqCst);
                if let Some(vars) = vars {
                    assert_eq!(vars["entity_links"], json!(["entity:alice"]));
                }
                return Ok(json!([
                    {
                        "fact_id": "fact:community",
                        "fact_type": "note",
                        "content": "Alice works on project Atlas",
                        "quote": "Alice works on project Atlas",
                        "source_episode": "episode:1",
                        "t_valid": "2026-01-15T10:30:00Z",
                        "t_ingested": "2026-01-15T10:30:00Z",
                        "scope": "org",
                        "entity_links": ["entity:alice"],
                        "policy_tags": [],
                        "provenance": {"source_episode": "episode:1"}
                    },
                    {
                        "fact_id": "fact:other",
                        "fact_type": "note",
                        "content": "Mallory works elsewhere",
                        "quote": "Mallory works elsewhere",
                        "source_episode": "episode:2",
                        "t_valid": "2026-01-15T10:30:00Z",
                        "t_ingested": "2026-01-15T10:30:00Z",
                        "scope": "org",
                        "entity_links": ["entity:mallory"],
                        "policy_tags": [],
                        "provenance": {"source_episode": "episode:2"}
                    }
                ]));
            }
            if sql.contains("FROM fact") && sql.contains("scope = $scope") {
                panic!(
                    "community fact expansion should not use unfiltered select_facts_filtered fallback"
                );
            }
            Ok(Value::Null)
        }

        async fn apply_migrations(&self, _namespace: &str) -> Result<(), MemoryError> {
            Ok(())
        }
    }

    let db_client = Arc::new(CommunityLookupDbClient {
        community_lookup_calls: AtomicUsize::new(0),
        entity_link_fact_calls: AtomicUsize::new(0),
    });
    let service = crate::service::MemoryService::new(
        db_client.clone(),
        "org".to_string(),
        "warn".to_string(),
        50,
        100,
    )
    .expect("service");

    let results = assemble_context(
        &crate::memory::retrieval_deps::AssembleContextDeps::from(&service),
        crate::models::AssembleContextRequest {
            query: "alice atlas".to_string(),
            as_of: Some(Utc::now()),
            budget: 5,
            fact_types: vec![],
            view_mode: None,
            window_start: None,
            window_end: None,
            access: None,
            compact: crate::tools::parsers::default_compact(),
        },
    )
    .await
    .expect("assemble context");

    assert_eq!(db_client.community_lookup_calls.load(Ordering::SeqCst), 1);
    assert_eq!(db_client.entity_link_fact_calls.load(Ordering::SeqCst), 1);
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].fact_id, "fact:community");
    assert!(results[0].rationale.contains("community:atlas"));
}

#[tokio::test]
async fn assemble_context_without_lexical_or_graph_matches_returns_empty() {
    let db_client = Arc::new(retrieval_db());
    let service = crate::service::MemoryService::new(
        db_client.clone(),
        "org".to_string(),
        "warn".to_string(),
        50,
        100,
    )
    .expect("service");

    let results = assemble_context(
        &crate::memory::retrieval_deps::AssembleContextDeps::from(&service),
        crate::models::AssembleContextRequest {
            query: "alice platform".to_string(),
            as_of: Some(Utc::now()),
            budget: 5,
            fact_types: vec![],
            view_mode: None,
            window_start: None,
            window_end: None,
            access: None,
            compact: crate::tools::parsers::default_compact(),
        },
    )
    .await
    .expect("assemble context");

    assert!(
        results.is_empty(),
        "without lexical or graph matches, assemble_context should return no results"
    );
}

#[tokio::test]
async fn assemble_context_rejects_one_term_graph_expansion_for_content_query() {
    let service = crate::service::MemoryService::new(
        Arc::new(
            retrieval_db()
                // The entity-link fact expansion runs through the core
                // `query` op; serve the community-linked fact here. The
                // `entity_links` assertion moves into the responder, which
                // is the part of the old `query` body that had teeth.
                .expect_query_with(reads_linked_facts, |_sql, vars| {
                    assert_eq!(
                        vars.and_then(|v| v.get("entity_links")).cloned(),
                        Some(json!(["entity:atlas"])),
                        "the entity-link expansion must be bound to the anchor entity"
                    );
                    Ok(json!([{
                        "fact_id": "fact:community",
                        "fact_type": "note",
                        "content": "Atlas team sync moved to Friday.",
                        "quote": "Atlas team sync moved to Friday.",
                        "source_episode": "episode:community",
                        "t_valid": "2026-01-15T10:30:00Z",
                        "t_ingested": "2026-01-15T10:30:00Z",
                        "scope": "org",
                        "entity_links": ["entity:atlas"],
                        "policy_tags": [],
                        "provenance": {"source_episode": "episode:community"}
                    }]))
                })
                .expect_query_with(
                    |sql| sql.contains("search::score"),
                    |sql, vars| {
                        if sql.starts_with("RETURN [") || sql.contains("array::min([term_rank") {
                            return Ok(grouped_rows(sql, |_| Vec::new()));
                        }
                        let query = vars
                            .and_then(|vars| vars.get("query").cloned())
                            .and_then(|v| v.as_str().map(str::to_string));
                        Ok(Value::Array(match query.as_deref() {
                            Some("atlas launch") => vec![json!({
                                "fact_id": "fact:direct",
                                "fact_type": "note",
                                "content": "Atlas launch checklist is blocked on DNS cutover.",
                                "quote": "Atlas launch checklist is blocked on DNS cutover.",
                                "source_episode": "episode:direct",
                                "t_valid": "2026-01-10T10:30:00Z",
                                "t_ingested": "2026-01-10T10:30:00Z",
                                "scope": "org",
                                "entity_links": ["entity:atlas"],
                                "policy_tags": [],
                                "provenance": {"source_episode": "episode:direct"},
                                "ft_score": 100.0
                            })],
                            Some("atlas") | Some("launch") => vec![],
                            other => panic!("unexpected fallback query: {other:?}"),
                        }))
                    },
                ),
        ),
        "org".to_string(),
        "warn".to_string(),
        50,
        100,
    )
    .expect("service");

    let results = assemble_context(
        &crate::memory::retrieval_deps::AssembleContextDeps::from(&service),
        crate::models::AssembleContextRequest {
            query: "atlas launch".to_string(),
            as_of: Some(Utc::now()),
            budget: 5,
            fact_types: vec![],
            view_mode: None,
            window_start: None,
            window_end: None,
            access: None,
            compact: crate::tools::parsers::default_compact(),
        },
    )
    .await
    .expect("assemble context");

    assert_eq!(results.len(), 1);
    assert_eq!(results[0].fact_id, "fact:direct");
    assert!(
        results[0].rationale.contains("lexical"),
        "direct lexical result should explain itself as a lexical match, got: {}",
        results[0].rationale
    );
}

#[tokio::test]
async fn assemble_context_orders_community_facts_by_matching_summary_relevance() {
    let service = crate::service::MemoryService::new(
        Arc::new(
            retrieval_db()
                // The indexed community lookup runs through the core
                // `query` op; serve ranked communities so the ranking
                // pipeline can order their member facts by summary
                // relevance. The `entity_links` assertion the old fake
                // made inline is now inside the responder, so it still
                // fails the test rather than disappearing with the body.
                .expect_query_with(reads_linked_facts, |_sql, vars| {
                    assert_eq!(
                        vars.and_then(|v| v.get("entity_links")).cloned(),
                        Some(json!(["entity:alpha", "entity:beta"])),
                        "the member-fact expansion must be bound to both anchors"
                    );
                    Ok(json!([
                        {
                            "fact_id": "fact:beta",
                            "fact_type": "note",
                            "content": "Beta launch note.",
                            "quote": "Beta launch note.",
                            "source_episode": "episode:beta",
                            "t_valid": "2026-01-20T10:30:00Z",
                            "t_ingested": "2026-01-20T10:30:00Z",
                            "scope": "org",
                            "entity_links": ["entity:beta"],
                            "policy_tags": [],
                            "provenance": {"source_episode": "episode:beta"}
                        },
                        {
                            "fact_id": "fact:alpha",
                            "fact_type": "note",
                            "content": "Alpha launch note.",
                            "quote": "Alpha launch note.",
                            "source_episode": "episode:alpha",
                            "t_valid": "2026-01-10T10:30:00Z",
                            "t_ingested": "2026-01-10T10:30:00Z",
                            "scope": "org",
                            "entity_links": ["entity:alpha"],
                            "policy_tags": [],
                            "provenance": {"source_episode": "episode:alpha"}
                        }
                    ]))
                })
                .expect_query_with(
                    |sql| sql.contains("FROM community"),
                    |_sql, _| {
                        Ok(json!([
                            {
                                "community_id": "community:alpha",
                                "summary": "Alpha launch workstream",
                                "member_entities": ["entity:alpha"],
                                "ft_score": 20.0
                            },
                            {
                                "community_id": "community:beta",
                                "summary": "Beta launch workstream",
                                "member_entities": ["entity:beta"],
                                "ft_score": 10.0
                            }
                        ]))
                    },
                ),
        ),
        "org".to_string(),
        "warn".to_string(),
        50,
        100,
    )
    .expect("service");

    let results = assemble_context(
        &crate::memory::retrieval_deps::AssembleContextDeps::from(&service),
        crate::models::AssembleContextRequest {
            query: "launch workstream".to_string(),
            as_of: Some(Utc::now()),
            budget: 5,
            fact_types: vec![],
            view_mode: None,
            window_start: None,
            window_end: None,
            access: None,
            compact: crate::tools::parsers::default_compact(),
        },
    )
    .await
    .expect("assemble context");

    assert_eq!(results.len(), 2);
    assert_eq!(results[0].fact_id, "fact:alpha");
    assert!(results[0].rationale.contains("community:alpha"));
    assert_eq!(
        results[0].provenance["retrieval_admission"]["basis"],
        "community_summary"
    );
    assert_eq!(
        results[0].provenance["retrieval_admission"]["community"]["community_id"],
        "community:alpha"
    );
    assert_eq!(
        results[0].provenance["retrieval_admission"]["community"]["matched_summary_terms"],
        json!(["launch", "workstream"])
    );
    assert_eq!(results[1].fact_id, "fact:beta");
}

#[tokio::test]
async fn assemble_context_prefers_extracted_community_paths_over_higher_ranked_inferred_ones() {
    let service = crate::service::MemoryService::new(
        Arc::new(
            retrieval_db()
                .expect_query_with(reads_linked_facts, |_sql, vars| {
                    assert_eq!(
                        vars.and_then(|v| v.get("entity_links")).cloned(),
                        Some(json!(["entity:alpha", "entity:beta"])),
                        "the member-fact expansion must be bound to both anchors"
                    );
                    Ok(json!([
                        {
                            "fact_id": "fact:beta",
                            "fact_type": "note",
                            "content": "Beta launch note.",
                            "quote": "Beta launch note.",
                            "source_episode": "episode:beta",
                            "t_valid": "2026-01-15T10:30:00Z",
                            "t_ingested": "2026-01-15T10:30:00Z",
                            "scope": "org",
                            "entity_links": ["entity:beta"],
                            "policy_tags": [],
                            "confidence": 1.0,
                            "provenance": {"source_episode": "episode:beta"}
                        },
                        {
                            "fact_id": "fact:alpha",
                            "fact_type": "note",
                            "content": "Alpha launch note.",
                            "quote": "Alpha launch note.",
                            "source_episode": "episode:alpha",
                            "t_valid": "2026-01-15T10:30:00Z",
                            "t_ingested": "2026-01-15T10:30:00Z",
                            "scope": "org",
                            "entity_links": ["entity:alpha"],
                            "policy_tags": [],
                            "confidence": 1.0,
                            "provenance": {"source_episode": "episode:alpha"}
                        }
                    ]))
                })
                // The inferred edge is served for `entity:beta` and the
                // extracted one for `entity:alpha`, keyed on
                // `vars["node_id"]` — the variable the traversal binds, not
                // the table. This is the one fake that needed the
                // responder to see the bound variables, which is why
                // `expect_query_with` takes a predicate and a responder
                // rather than one closure with an internal match.
                .expect_query_with(
                    |sql| sql.contains("FROM edge"),
                    |_sql, vars| {
                        let node_id = vars
                            .as_ref()
                            .map_or_default(|v| crate::shared::record::bound_node_id(v));
                        Ok(Value::Array(match node_id.as_str() {
                            "entity:alpha" => vec![json!({
                                "edge_id": "edge:alpha-extracted",
                                "in": "entity:alpha",
                                "relation": "knows",
                                "out": "entity:anchor_alpha",
                                "origin": "extracted",
                                "confidence": 0.9,
                                "t_valid": "2026-01-10T10:30:00Z",
                                "t_ingested": "2026-01-10T10:30:00Z"
                            })],
                            "entity:beta" => vec![json!({
                                "edge_id": "edge:beta-inferred",
                                "in": "entity:beta",
                                "relation": "knows",
                                "out": "entity:anchor_beta",
                                "origin": "inferred",
                                "confidence": 0.2,
                                "t_valid": "2026-01-10T10:30:00Z",
                                "t_ingested": "2026-01-10T10:30:00Z"
                            })],
                            _ => vec![],
                        }))
                    },
                )
                .expect_query_with(
                    |sql| sql.contains("FROM community"),
                    |_sql, _| {
                        Ok(json!([
                            {
                                "community_id": "community:beta",
                                "summary": "Beta launch workstream",
                                "member_entities": ["entity:beta"],
                                "ft_score": 20.0
                            },
                            {
                                "community_id": "community:alpha",
                                "summary": "Alpha launch workstream",
                                "member_entities": ["entity:alpha"],
                                "ft_score": 10.0
                            }
                        ]))
                    },
                ),
        ),
        "org".to_string(),
        "warn".to_string(),
        50,
        100,
    )
    .expect("service");

    let results = assemble_context(
        &crate::memory::retrieval_deps::AssembleContextDeps::from(&service),
        crate::models::AssembleContextRequest {
            query: "launch workstream".to_string(),
            as_of: Some(Utc::now()),
            budget: 5,
            fact_types: vec![],
            view_mode: None,
            window_start: None,
            window_end: None,
            access: None,
            compact: crate::tools::parsers::default_compact(),
        },
    )
    .await
    .expect("assemble context");

    assert_eq!(results.len(), 2);
    assert_eq!(results[0].fact_id, "fact:alpha");
    assert_eq!(results[1].fact_id, "fact:beta");
}

#[tokio::test]
async fn assemble_context_uses_provider_backed_semantic_similarity() {
    // The ANN retrieval runs through the core `query` op; serve the
    // semantically-similar fact so the provider-backed path is exercised
    // end to end. `expect_select_table_panic` carries the second half of
    // the old fake's contract: semantic retrieval must not fall back to
    // scanning the whole `fact` table.
    let semantic_db = retrieval_db()
        .expect_select_table_panic("fact")
        .expect_query_with(
            |sql| sql.contains("vector::similarity"),
            |_sql, _| {
                let mut embedding = vec![0.0; DEFAULT_EMBEDDING_DIMENSION];
                embedding[0] = 1.0;
                Ok(json!([{
                    "fact_id": "fact:semantic",
                    "fact_type": "note",
                    "content": "Compensation increase approved for the engineering team",
                    "quote": "Compensation increase approved",
                    "source_episode": "episode:semantic",
                    "t_valid": "2026-01-15T10:30:00Z",
                    "t_ingested": "2026-01-15T10:30:00Z",
                    "scope": "org",
                    "entity_links": [],
                    "policy_tags": [],
                    "confidence": 0.9,
                    "provenance": {},
                    "embedding": embedding,
                    "sem_score": 0.99,
                }]))
            },
        );

    struct SemanticEmbeddingProvider;

    #[async_trait]
    impl EmbeddingProvider for SemanticEmbeddingProvider {
        fn is_enabled(&self) -> bool {
            true
        }

        fn provider_name(&self) -> &'static str {
            "test"
        }

        fn dimension(&self) -> usize {
            DEFAULT_EMBEDDING_DIMENSION
        }

        async fn embed(&self, _input: &str) -> Result<Vec<f64>, MemoryError> {
            let mut embedding = vec![0.0; DEFAULT_EMBEDDING_DIMENSION];
            embedding[0] = 1.0;
            Ok(embedding)
        }
    }

    let service = crate::service::MemoryService::new_with_embedding_provider(
        Arc::new(semantic_db),
        "org".to_string(),
        "warn".to_string(),
        50,
        100,
        Arc::new(SemanticEmbeddingProvider),
        crate::config::DEFAULT_EMBEDDING_SIMILARITY_THRESHOLD,
        Arc::new(crate::service::AnnoEntityExtractor::new().expect("anno extractor")),
    )
    .expect("service");

    let results = assemble_context(
        &crate::memory::retrieval_deps::AssembleContextDeps::from(&service),
        crate::models::AssembleContextRequest {
            query: "salary raise".to_string(),
            as_of: Some(Utc::now()),
            budget: 5,
            fact_types: vec![],
            view_mode: None,
            window_start: None,
            window_end: None,
            access: None,
            compact: crate::tools::parsers::default_compact(),
        },
    )
    .await
    .expect("assemble context");

    assert_eq!(results.len(), 1);
    assert_eq!(results[0].fact_id, "fact:semantic");
    assert!(results[0].rationale.contains("semantic similarity"));
}

#[tokio::test]
async fn assemble_context_preserves_timeline_order_after_reranking() {
    let db = retrieval_db().expect_query_with(
        |sql| sql.contains("search::score"),
        |sql, _vars| {
            let rows = json!([
                {
                    "fact_id": "fact:timeline-early",
                    "fact_type": "note",
                    "content": "Atlas project kickoff: early checkpoint completed.",
                    "quote": "early checkpoint completed",
                    "source_episode": "episode:timeline-early",
                    "t_valid": "2026-01-10T10:00:00Z",
                    "t_ingested": "2026-01-10T10:00:00Z",
                    "scope": "org",
                    "entity_links": [],
                    "policy_tags": [],
                    "provenance": {"source_episode": "episode:timeline-early"},
                    "ft_score": 10.0
                },
                {
                    "fact_id": "fact:timeline-late",
                    "fact_type": "note",
                    "content": "Atlas project launch: late checkpoint completed.",
                    "quote": "late checkpoint completed",
                    "source_episode": "episode:timeline-late",
                    "t_valid": "2026-02-10T10:00:00Z",
                    "t_ingested": "2026-02-10T10:00:00Z",
                    "scope": "org",
                    "entity_links": [],
                    "policy_tags": [],
                    "provenance": {"source_episode": "episode:timeline-late"},
                    "ft_score": 9.0
                }
            ])
            .as_array()
            .expect("timeline fact rows")
            .clone();
            if sql.starts_with("RETURN [") || sql.contains("array::min([term_rank") {
                Ok(grouped_rows(sql, |_| rows.clone()))
            } else {
                Ok(Value::Array(rows))
            }
        },
    );

    struct TimelineRerankingProvider;

    #[async_trait]
    impl EmbeddingProvider for TimelineRerankingProvider {
        fn is_enabled(&self) -> bool {
            true
        }

        fn provider_name(&self) -> &'static str {
            "timeline-test"
        }

        fn dimension(&self) -> usize {
            DEFAULT_EMBEDDING_DIMENSION
        }

        async fn embed(&self, _input: &str) -> Result<Vec<f64>, MemoryError> {
            let mut embedding = vec![0.0; DEFAULT_EMBEDDING_DIMENSION];
            embedding[0] = 1.0;
            Ok(embedding)
        }

        async fn rerank(
            &self,
            _query: &str,
            documents: &[String],
        ) -> Result<Option<Vec<f64>>, MemoryError> {
            Ok(Some(
                documents
                    .iter()
                    .map(|document| {
                        if document.contains("late checkpoint") {
                            2.0
                        } else {
                            1.0
                        }
                    })
                    .collect(),
            ))
        }

        fn reranking_signature(&self) -> Option<&str> {
            Some("timeline-test-reranker-v1")
        }
    }

    let service = crate::service::MemoryService::new_with_embedding_provider(
        Arc::new(db),
        "org".to_string(),
        "warn".to_string(),
        50,
        100,
        Arc::new(TimelineRerankingProvider),
        crate::config::DEFAULT_EMBEDDING_SIMILARITY_THRESHOLD,
        Arc::new(crate::service::AnnoEntityExtractor::new().expect("anno extractor")),
    )
    .expect("service");

    let results = assemble_context(
        &crate::memory::retrieval_deps::AssembleContextDeps::from(&service),
        crate::models::AssembleContextRequest {
            query: "Atlas project timeline".to_string(),
            as_of: Some(Utc.with_ymd_and_hms(2026, 3, 1, 0, 0, 0).unwrap()),
            budget: 5,
            fact_types: vec![],
            view_mode: Some("timeline".to_string()),
            window_start: None,
            window_end: None,
            access: None,
            compact: crate::tools::parsers::default_compact(),
        },
    )
    .await
    .expect("assemble timeline context");

    assert_eq!(
        results
            .iter()
            .map(|item| item.fact_id.as_str())
            .collect::<Vec<_>>(),
        ["fact:timeline-early", "fact:timeline-late"]
    );
}

#[tokio::test]
async fn community_expansion_returns_empty_when_no_entity_links_match() {
    let service = crate::service::MemoryService::new(
        Arc::new(retrieval_db()),
        "org".to_string(),
        "warn".to_string(),
        50,
        100,
    )
    .expect("service");

    let results = assemble_context(
        &crate::memory::retrieval_deps::AssembleContextDeps::from(&service),
        crate::models::AssembleContextRequest {
            query: "orphan community query".to_string(),
            as_of: Some(Utc::now()),
            budget: 5,
            fact_types: vec![],
            view_mode: None,
            window_start: None,
            window_end: None,
            access: None,
            compact: crate::tools::parsers::default_compact(),
        },
    )
    .await
    .expect("assemble context should not panic on empty community expansion");

    assert!(
        results.is_empty(),
        "community expansion with no matching entity_links should produce no results, got {}",
        results.len()
    );
}

#[tokio::test]
async fn assemble_context_promotes_relevant_experience_candidates_into_primary_ranking() {
    let db_client = Arc::new(
        crate::storage::SurrealDbClient::connect_in_memory_with_namespaces(
            &format!(
                "experience_ranking_test_{}",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ),
            &["org".to_string()],
            "warn",
        )
        .await
        .expect("connect in memory db"),
    );
    db_client
        .apply_migrations("org")
        .await
        .expect("apply migrations");

    seed_context_fact(
        &db_client,
        "fact:generic-note",
        "note",
        "I need a hotel that can host our annual conference during the trip.",
        "2026-02-12T10:00:00Z",
        "generic-note",
        &[],
    )
    .await;
    seed_context_fact(
            &db_client,
            "fact:experience",
            "experience",
            "I usually prefer quieter hotels away from the city center, because I avoid nightlife-heavy properties.",
            "2026-02-13T10:00:00Z",
            "experience",
            &["hotel", "quiet", "nightlife"],
        )
        .await;

    let service = crate::service::MemoryService::new(
        db_client,
        "org".to_string(),
        "warn".to_string(),
        50,
        100,
    )
    .expect("service");

    let results = assemble_context(
        &crate::memory::retrieval_deps::AssembleContextDeps::from(&service),
        crate::models::AssembleContextRequest {
            query: "Which hotel is better if I want somewhere quieter away from nightlife?"
                .to_string(),
            as_of: Some(
                chrono::DateTime::parse_from_rfc3339("2026-02-14T10:00:00Z")
                    .expect("timestamp")
                    .with_timezone(&Utc),
            ),
            budget: 1,
            fact_types: vec![],
            view_mode: None,
            window_start: None,
            window_end: None,
            access: None,
            compact: crate::tools::parsers::default_compact(),
        },
    )
    .await
    .expect("assemble context should succeed");

    assert_eq!(results.len(), 1);
    assert_eq!(results[0].fact_id, "fact:experience");
}

#[tokio::test]
async fn assemble_context_uses_repeated_direct_topics_to_surface_implicit_preferences() {
    let db_client = Arc::new(
        crate::storage::SurrealDbClient::connect_in_memory_with_namespaces(
            &format!(
                "implicit_experience_topic_test_{}",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ),
            &["org".to_string()],
            "warn",
        )
        .await
        .expect("connect in memory db"),
    );
    db_client
        .apply_migrations("org")
        .await
        .expect("apply migrations");

    seed_context_fact(
        &db_client,
        "fact:conference-hotel",
        "note",
        "I'm heading to a conference next month and need to book a hotel.",
        "2026-02-12T10:00:00Z",
        "conference-hotel",
        &[],
    )
    .await;
    seed_context_fact(
        &db_client,
        "fact:conference-hotel-shape",
        "note",
        "For the conference, I want a hotel that is not too tall.",
        "2026-02-11T10:00:00Z",
        "conference-hotel-shape",
        &[],
    )
    .await;
    seed_context_fact(
            &db_client,
            "fact:experience",
            "experience",
            "I usually prefer quieter hotels away from the city center, because I avoid nightlife-heavy properties.",
            "2026-02-13T10:00:00Z",
            "experience",
            &["hotel", "conference", "quiet", "nightlife"],
        )
        .await;

    let stored_records = crate::knowledge::KnowledgeStoreClient::new(db_client.clone(), "org")
        .select_active_facts(500)
        .await
        .expect("read seeded facts back from embedded storage");
    let direct_topic_facts = super::filtering::filter_facts_by_constraints(
        stored_records,
        &crate::models::AccessPayload::default(),
        &[],
    );
    let query_evidence = super::admission::build_query_evidence(
        Some("Which venue would work best for my conference?"),
        Vec::new(),
        &[],
        &super::query_mode::QueryFlags::default(),
    );
    let repeated_topics =
        super::experience::repeated_topic_evidence_for_query(&query_evidence, &direct_topic_facts);
    assert!(
        repeated_topics
            .iter()
            .any(|topic| { topic.term == "hotel" && topic.supporting_fact_ids.len() == 2 }),
        "embedded readback should retain the repeated hotel topic and both direct source facts"
    );

    let service = crate::service::MemoryService::new(
        db_client,
        "org".to_string(),
        "warn".to_string(),
        50,
        100,
    )
    .expect("service");

    let results = assemble_context(
        &crate::memory::retrieval_deps::AssembleContextDeps::from(&service),
        crate::models::AssembleContextRequest {
            query: "Which venue would work best for my conference?".to_string(),
            as_of: Some(
                chrono::DateTime::parse_from_rfc3339("2026-02-14T10:00:00Z")
                    .expect("timestamp")
                    .with_timezone(&Utc),
            ),
            budget: 1,
            fact_types: vec![],
            view_mode: None,
            window_start: None,
            window_end: None,
            access: None,
            compact: crate::tools::parsers::default_compact(),
        },
    )
    .await
    .expect("assemble context should succeed");

    assert_eq!(results.len(), 1);
    assert_eq!(results[0].fact_id, "fact:experience");
    assert_eq!(
        results[0].provenance["retrieval_admission"]["basis"],
        "repeated_topic"
    );
    assert_eq!(
        results[0].provenance["retrieval_admission"]["repeated_topic"]["matched_repeated_topics"],
        json!(["hotel"])
    );
    assert_eq!(
        results[0].provenance["retrieval_admission"]["repeated_topic"]["supporting_fact_ids"],
        json!(["fact:conference-hotel", "fact:conference-hotel-shape"])
    );
}
