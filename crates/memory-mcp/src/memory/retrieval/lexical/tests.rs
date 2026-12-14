use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use serde_json::{Value, json};

use super::{
    FactQueryParams, LexicalAnchorProfile, build_lexical_fallback_queries, lexical_record_metrics,
    rank_lexical_records, search_query_terms, select_fact_records_for_query,
};

fn flatten_fixture_groups(groups: Value) -> Value {
    Value::Array(
        groups
            .as_array()
            .expect("fixture groups")
            .iter()
            .flat_map(|group| group.as_array().expect("fixture rows").iter().cloned())
            .collect(),
    )
}

#[test]
fn lexical_score_preserves_global_quote_boundary_empty_guard() {
    assert_eq!(
        super::lexical_query_score_for_text(r#"a"1-2.3"b"#, &["a12".into()]),
        0
    );
}

#[test]
fn repeated_identical_sentences_keep_the_single_best_span_score() {
    assert_eq!(
        super::lexical_query_score_for_text(
            &"archive source details. ".repeat(128),
            &["archive".into(), "source".into()]
        ),
        4
    );
}

fn reference_text_score(text: &str, query: &[String]) -> usize {
    fn score(terms: &[String], query: &[String]) -> usize {
        let unigram = query.iter().filter(|term| terms.contains(term)).count();
        let bigram = query
            .array_windows::<2>()
            .filter(|q| terms.array_windows::<2>().any(|c| c == *q))
            .count();
        let trigram = query
            .array_windows::<3>()
            .filter(|q| terms.array_windows::<3>().any(|c| c == *q))
            .count();
        unigram + 2 * bigram + 3 * trigram
    }
    let fallback = search_query_terms(text);
    if fallback.is_empty() || query.is_empty() {
        return score(&fallback, query);
    }
    // Literal old sentence traversal, independent of the streaming iterator.
    let mut segments = Vec::new();
    let mut current = String::new();
    for ch in text.trim().chars() {
        current.push(ch);
        if matches!(ch, '.' | '!' | '?' | ';' | '\n') {
            segments.push(std::mem::take(&mut current));
        }
    }
    segments.push(current);
    segments
        .iter()
        .map(|segment| search_query_terms(segment.trim()))
        .filter(|terms| !terms.is_empty())
        .map(|terms| score(&terms, query))
        .max()
        .unwrap_or_else(|| score(&fallback, query))
}

proptest::proptest! {
    #![proptest_config(proptest::test_runner::Config {
        cases:128, failure_persistence:None,
        rng_seed:proptest::test_runner::RngSeed::Fixed(20261126),
        ..proptest::test_runner::Config::default()
    })]
    #[test]
    fn streaming_scores_match_independent_whole_traversal(
        parts in proptest::collection::vec(proptest::sample::select(vec![
            "archive", "source", "details", "архив", "проектами", "R-0712", "episode:abc123",
            "AND", "a\"1-2.3\"b", " ", "\n", ".", "!", "?", ";", "\r\n", "\"", "échelle"
        ]),0..80),
        query in proptest::sample::select(vec!["archive source", "source archive source", "проект архив", "R-0712 details", "", "a12"])
    ) {
        let text = parts.join(" ");
        let terms = search_query_terms(query);
        proptest::prop_assert_eq!(super::lexical_query_score_for_text(&text,&terms), reference_text_score(&text,&terms));
        proptest::prop_assert_eq!(crate::shared::search::has_search_query_terms(&text), !search_query_terms(&text).is_empty());
    }
}

fn test_record(fact_id: &str, content: &str, t_valid: &str) -> Value {
    json!({
        "fact_id": fact_id,
        "content": content,
        "index_keys": [],
        "ft_score": 0.0,
        "t_valid": t_valid,
    })
}

#[test]
fn build_lexical_fallback_queries_skips_standalone_temporal_terms_for_month_year_queries() {
    let queries = build_lexical_fallback_queries(&[
        "requirement".to_string(),
        "created".to_string(),
        "july".to_string(),
        "2025".to_string(),
    ]);

    assert!(queries.contains(&"july 2025".to_string()));
    assert!(queries.contains(&"requirement".to_string()));
    assert!(queries.contains(&"created".to_string()));
    assert!(
        !queries.contains(&"july".to_string()),
        "month token should not be used as a standalone fallback when month/year is explicit"
    );
    assert!(
        !queries.contains(&"2025".to_string()),
        "year token should not be used as a standalone fallback when month/year is explicit"
    );
}

#[test]
fn build_lexical_fallback_queries_skips_generic_singletons_when_hard_anchor_exists() {
    let queries = build_lexical_fallback_queries(&[
        "work".to_string(),
        "item".to_string(),
        "9794206".to_string(),
        "requirement".to_string(),
        "product".to_string(),
        "business".to_string(),
        "context".to_string(),
    ]);

    assert!(
        queries.iter().any(|query| query.contains("9794206")),
        "expected anchor-preserving fallback queries, got {queries:?}"
    );
    assert!(queries.contains(&"9794206".to_string()));
    assert!(
        !queries.contains(&"requirement".to_string()),
        "generic singleton fallback should be skipped when a hard anchor exists: {queries:?}"
    );
    assert!(
        !queries.contains(&"product".to_string()),
        "generic singleton fallback should be skipped when a hard anchor exists: {queries:?}"
    );
}

#[test]
fn rank_lexical_records_prioritizes_hard_anchor_matches_over_generic_overlap() {
    let query_terms = crate::shared::search::search_query_terms("300k telemetry response");
    let ranked = rank_lexical_records(
        vec![
            test_record(
                "fact:generic",
                "Telemetry response workflow updated for the support team.",
                "2026-04-12T00:00:00Z",
            ),
            test_record(
                "fact:anchor",
                "300k telemetry sizing notes were approved for the deal.",
                "2026-04-01T00:00:00Z",
            ),
        ],
        &query_terms,
    );

    let first_fact_id = ranked[0]
        .get("fact_id")
        .and_then(Value::as_str)
        .expect("fact_id on ranked record");
    assert_eq!(
        first_fact_id, "fact:anchor",
        "hard numeric or mixed-alphanumeric anchors should outrank generic overlap noise"
    );
}

#[test]
fn rank_lexical_records_promotes_soft_anchor_matches_for_rare_lowercase_terms() {
    let query_terms = crate::shared::search::search_query_terms("openshift rollout");
    let ranked = rank_lexical_records(
        vec![
            test_record(
                "fact:generic-1",
                "Rollout checklist updated for regional launch.",
                "2026-04-12T00:00:00Z",
            ),
            test_record(
                "fact:generic-2",
                "Rollout timeline updated for support workflow.",
                "2026-04-11T00:00:00Z",
            ),
            test_record(
                "fact:anchor",
                "OpenShift migration exception approved for the platform cluster.",
                "2026-04-01T00:00:00Z",
            ),
        ],
        &query_terms,
    );

    let first_fact_id = ranked[0]
        .get("fact_id")
        .and_then(Value::as_str)
        .expect("fact_id on ranked record");
    assert_eq!(
        first_fact_id, "fact:anchor",
        "rare lower-case product/platform terms should behave like anchors when the candidate pool makes them distinctive"
    );
}

#[test]
fn lexical_record_metrics_are_bitwise_stable_for_identical_input() {
    let query_terms = [
        "anchor01", "anchor02", "anchor03", "soft01", "soft02", "soft03", "soft04", "soft05",
        "soft06", "soft07", "soft08",
    ]
    .into_iter()
    .map(str::to_string)
    .collect::<Vec<_>>();
    let record = test_record(
        "fact:stable",
        &query_terms.join(" "),
        "2026-04-12T00:00:00Z",
    );
    let anchor_profile = LexicalAnchorProfile {
        hard_anchor_terms: ["anchor01", "anchor02", "anchor03"]
            .into_iter()
            .map(str::to_string)
            .collect::<HashSet<_>>(),
        soft_anchor_terms: [
            "soft01", "soft02", "soft03", "soft04", "soft05", "soft06", "soft07", "soft08",
        ]
        .into_iter()
        .map(str::to_string)
        .collect::<HashSet<_>>(),
        term_weights: HashMap::from([
            ("anchor01".to_string(), 1.0e16),
            ("anchor02".to_string(), 1.0),
            ("anchor03".to_string(), 1.0),
            ("soft01".to_string(), 1.0),
            ("soft02".to_string(), 1.0),
            ("soft03".to_string(), 1.0),
            ("soft04".to_string(), 1.0),
            ("soft05".to_string(), 1.0),
            ("soft06".to_string(), 1.0),
            ("soft07".to_string(), 1.0),
            ("soft08".to_string(), 1.0),
        ]),
    };

    let signatures = (0..256)
        .map(|_| {
            let features = super::lexical_candidate_features(
                std::slice::from_ref(&record),
                &query_terms,
                #[cfg(feature = "eval-support")]
                None,
            );
            let metrics = lexical_record_metrics(&features[0], &query_terms, &anchor_profile);
            (
                metrics.weighted_overlap.to_bits(),
                metrics.hard_anchor_mass.to_bits(),
                metrics.soft_anchor_mass.to_bits(),
            )
        })
        .collect::<BTreeSet<_>>();

    assert_eq!(
        signatures.len(),
        1,
        "lexical metrics should be deterministic for identical input, got signatures: {signatures:?}"
    );
}

// -----------------------------------------------------------------------
// Tests relocated from context.rs — rank_lexical_records scenarios and
// select_fact_records_for_query DB-backed fallback behavior.
// -----------------------------------------------------------------------

use super::lexical_candidate_limit;
use crate::error::MemoryError;
use crate::storage::DbClient;
use async_trait::async_trait;

#[test]
fn rank_lexical_records_promotes_more_specific_query_overlap() {
    let query_terms = vec![
        "caroline".to_string(),
        "lgbtq".to_string(),
        "support".to_string(),
        "group".to_string(),
    ];

    let ranked = rank_lexical_records(
        vec![
            json!({
                "fact_id": "fact:generic",
                "content": "Caroline passed the adoption agency interviews last Friday.",
                "t_valid": "2026-01-10T10:30:00Z",
                "ft_score": 20.0
            }),
            json!({
                "fact_id": "fact:support",
                "content": "Caroline attended the LGBTQ support group recently.",
                "t_valid": "2026-01-09T10:30:00Z",
                "ft_score": 5.0
            }),
        ],
        &query_terms,
    );

    let fact_ids = ranked
        .iter()
        .filter_map(|record| record.get("fact_id").and_then(Value::as_str))
        .collect::<Vec<_>>();

    assert_eq!(fact_ids, vec!["fact:support", "fact:generic"]);
}

#[test]
fn rank_lexical_records_prefers_sentence_cohesion_over_cross_sentence_term_soup() {
    let query_terms = crate::shared::search::search_query_terms(
        "I recently attended an event where there was a unique blend of modern beats with Pacific sounds.",
    );

    let ranked = rank_lexical_records(
        vec![
            json!({
                "fact_id": "fact:term-soup",
                "content": "I recently updated my studio notes after an event planning session. The next experiment used modern beats in a new mix. A Pacific sound library added a unique texture to the blend.",
                "t_valid": "2026-01-10T10:30:00Z",
                "ft_score": 18.0
            }),
            json!({
                "fact_id": "fact:exact-sentence",
                "content": "I was so thrilled to see that fusion in action! The blend of traditional Pacific sounds with modern beats created a captivating experience that resonated deeply with the audience.",
                "t_valid": "2026-01-09T10:30:00Z",
                "ft_score": 8.0
            }),
        ],
        &query_terms,
    );

    let fact_ids = ranked
        .iter()
        .filter_map(|record| record.get("fact_id").and_then(Value::as_str))
        .collect::<Vec<_>>();

    assert_eq!(
        fact_ids,
        vec!["fact:exact-sentence", "fact:term-soup"],
        "exact sentence matches should outrank cross-sentence term soup even when the soup has a stronger raw ft_score"
    );
}

#[test]
fn lexical_candidate_limit_preserves_preexpanded_limits() {
    assert_eq!(lexical_candidate_limit(5), 25);
    assert_eq!(lexical_candidate_limit(50), 50);
    assert_eq!(lexical_candidate_limit(200), 200);
}

#[tokio::test]
async fn term_order_preserves_dedup_winner() {
    struct DedupFallbackDbClient;

    #[async_trait]
    impl DbClient for DedupFallbackDbClient {
        async fn select_one(
            &self,
            _record_id: &str,
            _namespace: &str,
        ) -> Result<Option<Value>, MemoryError> {
            Ok(None)
        }

        async fn select_table(
            &self,
            _table: crate::storage::table_scope::OwnedTable,
            _namespace: &str,
        ) -> Result<Vec<Value>, MemoryError> {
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
            // The context store now runs the full-text fact retrieval through
            // the core `query` op; serve the canned per-term records here.
            if sql.contains("search::score") {
                if sql.contains("array::min([term_rank") {
                    return Ok(flatten_fixture_groups(json!([
                        [],
                        [],
                        [],
                        [
                            {
                                "fact_id": "fact:shared",
                                "fact_type": "note",
                                "content": "Atlas launch is scheduled.",
                                "quote": "Atlas launch is scheduled.",
                                "source_episode": "episode:first-term",
                                "t_valid": "2026-01-10T10:30:00Z",
                                "t_ingested": "2026-01-10T10:30:00Z",
                                "scope": "org"
                            },
                            {
                                "fact_id": "fact:atlas-only",
                                "fact_type": "note",
                                "content": "Atlas has a risk review.",
                                "quote": "Atlas has a risk review.",
                                "source_episode": "episode:2",
                                "t_valid": "2026-01-09T10:30:00Z",
                                "t_ingested": "2026-01-09T10:30:00Z",
                                "scope": "org"
                            }
                        ],
                        [{
                            "fact_id": "fact:shared",
                            "fact_type": "note",
                            "content": "Atlas launch is scheduled.",
                            "quote": "Atlas launch is scheduled.",
                            "source_episode": "episode:later-term",
                            "t_valid": "2026-01-10T10:30:00Z",
                            "t_ingested": "2026-01-10T10:30:00Z",
                            "scope": "org"
                        }, {
                            "fact_id": "fact:launch-only",
                            "fact_type": "note",
                            "content": "Launch checklist is ready.",
                            "quote": "Launch checklist is ready.",
                            "source_episode": "episode:3",
                            "t_valid": "2026-01-08T10:30:00Z",
                            "t_ingested": "2026-01-08T10:30:00Z",
                            "scope": "org"
                        }],
                        [{
                            "fact_id": "fact:launch-only",
                            "fact_type": "note",
                            "content": "Launch checklist is ready.",
                            "quote": "Launch checklist is ready.",
                            "source_episode": "episode:3",
                            "t_valid": "2026-01-08T10:30:00Z",
                            "t_ingested": "2026-01-08T10:30:00Z",
                            "scope": "org"
                        }]
                    ])));
                }
                let query = vars.and_then(|vars| vars["query"].as_str().map(str::to_string));
                return Ok(Value::Array(match query.as_deref() {
                    Some("atlas launch checklist") => vec![],
                    Some("atlas") => vec![
                        json!({
                            "fact_id": "fact:shared",
                            "fact_type": "note",
                            "content": "Atlas launch is scheduled.",
                            "quote": "Atlas launch is scheduled.",
                            "source_episode": "episode:1",
                            "t_valid": "2026-01-10T10:30:00Z",
                            "t_ingested": "2026-01-10T10:30:00Z",
                            "scope": "org"
                        }),
                        json!({
                            "fact_id": "fact:atlas-only",
                            "fact_type": "note",
                            "content": "Atlas has a risk review.",
                            "quote": "Atlas has a risk review.",
                            "source_episode": "episode:2",
                            "t_valid": "2026-01-09T10:30:00Z",
                            "t_ingested": "2026-01-09T10:30:00Z",
                            "scope": "org"
                        }),
                    ],
                    Some("launch") => vec![
                        json!({
                            "fact_id": "fact:shared",
                            "fact_type": "note",
                            "content": "Atlas launch is scheduled.",
                            "quote": "Atlas launch is scheduled.",
                            "source_episode": "episode:1",
                            "t_valid": "2026-01-10T10:30:00Z",
                            "t_ingested": "2026-01-10T10:30:00Z",
                            "scope": "org"
                        }),
                        json!({
                            "fact_id": "fact:launch-only",
                            "fact_type": "note",
                            "content": "Launch checklist is ready.",
                            "quote": "Launch checklist is ready.",
                            "source_episode": "episode:3",
                            "t_valid": "2026-01-08T10:30:00Z",
                            "t_ingested": "2026-01-08T10:30:00Z",
                            "scope": "org"
                        }),
                    ],
                    Some("checklist") => vec![json!({
                        "fact_id": "fact:launch-only",
                        "fact_type": "note",
                        "content": "Launch checklist is ready.",
                        "quote": "Launch checklist is ready.",
                        "source_episode": "episode:3",
                        "t_valid": "2026-01-08T10:30:00Z",
                        "t_ingested": "2026-01-08T10:30:00Z",
                        "scope": "org"
                    })],
                    _ => vec![],
                }));
            }
            Ok(Value::Null)
        }

        async fn apply_migrations(&self, _namespace: &str) -> Result<(), MemoryError> {
            Ok(())
        }
    }

    let service = crate::service::MemoryService::new(
        Arc::new(DedupFallbackDbClient),
        "org".to_string(),
        "warn".to_string(),
        50,
        100,
    )
    .expect("service");

    let retrieval = crate::memory::retrieval_deps::AssembleContextDeps::from(&service);
    let lexical_result = select_fact_records_for_query(
        &retrieval,
        FactQueryParams {
            cutoff_iso: "2026-01-15T10:30:00Z",
            query_opt: Some("atlas launch checklist"),
            limit: 10,
            fact_types: &[],
            #[cfg(feature = "eval-support")]
            trace: None,
        },
    )
    .await
    .expect("fallback records");

    let fact_ids = lexical_result
        .records
        .iter()
        .filter_map(|record| record.get("fact_id").and_then(Value::as_str))
        .collect::<Vec<_>>();

    assert!(lexical_result.native_fact_ids.is_empty());
    assert_eq!(
        fact_ids,
        vec!["fact:shared", "fact:launch-only", "fact:atlas-only"]
    );
    let shared = lexical_result
        .records
        .iter()
        .find(|record| record["fact_id"] == "fact:shared")
        .expect("shared fact survives fallback deduplication");
    assert_eq!(
        shared["source_episode"], "episode:first-term",
        "the earliest term group remains the source of a deduplicated record"
    );
}

#[tokio::test]
async fn select_fact_records_for_query_prefers_term_fallback_with_better_overlap() {
    struct FallbackPreferenceDbClient;

    #[async_trait]
    impl DbClient for FallbackPreferenceDbClient {
        async fn select_one(
            &self,
            _record_id: &str,
            _namespace: &str,
        ) -> Result<Option<Value>, MemoryError> {
            Ok(None)
        }

        async fn select_table(
            &self,
            _table: crate::storage::table_scope::OwnedTable,
            _namespace: &str,
        ) -> Result<Vec<Value>, MemoryError> {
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
            // The context store now runs the full-text fact retrieval through
            // the core `query` op; serve the canned per-term records here.
            if sql.contains("search::score") {
                if sql.contains("array::min([term_rank") {
                    let support_group = json!({
                        "fact_id": "fact:support-group",
                        "fact_type": "note",
                        "content": "Caroline attended the LGBTQ support group recently.",
                        "quote": "Caroline attended the LGBTQ support group recently.",
                        "source_episode": "episode:1",
                        "t_valid": "2026-01-09T10:30:00Z",
                        "t_ingested": "2026-01-09T10:30:00Z",
                        "scope": "org",
                        "ft_score": 5.0
                    });
                    let generic_support = json!({
                        "fact_id": "fact:generic-support",
                        "fact_type": "note",
                        "content": "Customer support team added a new channel.",
                        "quote": "Customer support team added a new channel.",
                        "source_episode": "episode:2",
                        "t_valid": "2026-01-08T10:30:00Z",
                        "t_ingested": "2026-01-08T10:30:00Z",
                        "scope": "org",
                        "ft_score": 3.0
                    });
                    let generic_group = json!({
                        "fact_id": "fact:generic-group",
                        "fact_type": "note",
                        "content": "Project group met to finalize the roadmap.",
                        "quote": "Project group met to finalize the roadmap.",
                        "source_episode": "episode:3",
                        "t_valid": "2026-01-07T10:30:00Z",
                        "t_ingested": "2026-01-07T10:30:00Z",
                        "scope": "org",
                        "ft_score": 3.0
                    });
                    return Ok(flatten_fixture_groups(json!([
                        [support_group.clone()],
                        [support_group.clone()],
                        [support_group],
                        [],
                        [generic_support],
                        [generic_group]
                    ])));
                }
                let query = vars.and_then(|vars| vars["query"].as_str().map(str::to_string));
                return Ok(Value::Array(match query.as_deref() {
                    Some("lgbtq support group") => vec![json!({
                        "fact_id": "fact:support-group",
                        "fact_type": "note",
                        "content": "Caroline attended the LGBTQ support group recently.",
                        "quote": "Caroline attended the LGBTQ support group recently.",
                        "source_episode": "episode:1",
                        "t_valid": "2026-01-09T10:30:00Z",
                        "t_ingested": "2026-01-09T10:30:00Z",
                        "scope": "org",
                        "ft_score": 5.0
                    })],
                    Some("support group") => vec![json!({
                        "fact_id": "fact:support-group",
                        "fact_type": "note",
                        "content": "Caroline attended the LGBTQ support group recently.",
                        "quote": "Caroline attended the LGBTQ support group recently.",
                        "source_episode": "episode:1",
                        "t_valid": "2026-01-09T10:30:00Z",
                        "t_ingested": "2026-01-09T10:30:00Z",
                        "scope": "org",
                        "ft_score": 5.0
                    })],
                    Some("support") => vec![json!({
                        "fact_id": "fact:generic-support",
                        "fact_type": "note",
                        "content": "Customer support team added a new channel.",
                        "quote": "Customer support team added a new channel.",
                        "source_episode": "episode:2",
                        "t_valid": "2026-01-08T10:30:00Z",
                        "t_ingested": "2026-01-08T10:30:00Z",
                        "scope": "org",
                        "ft_score": 3.0
                    })],
                    Some("group") => vec![json!({
                        "fact_id": "fact:generic-group",
                        "fact_type": "note",
                        "content": "Project group met to finalize the roadmap.",
                        "quote": "Project group met to finalize the roadmap.",
                        "source_episode": "episode:3",
                        "t_valid": "2026-01-07T10:30:00Z",
                        "t_ingested": "2026-01-07T10:30:00Z",
                        "scope": "org",
                        "ft_score": 3.0
                    })],
                    _ => vec![],
                }));
            }
            Ok(Value::Null)
        }

        async fn apply_migrations(&self, _namespace: &str) -> Result<(), MemoryError> {
            Ok(())
        }
    }

    let service = crate::service::MemoryService::new(
        Arc::new(FallbackPreferenceDbClient),
        "org".to_string(),
        "warn".to_string(),
        50,
        100,
    )
    .expect("service");

    let retrieval = crate::memory::retrieval_deps::AssembleContextDeps::from(&service);
    let lexical_result = select_fact_records_for_query(
        &retrieval,
        FactQueryParams {
            cutoff_iso: "2026-01-15T10:30:00Z",
            query_opt: Some("lgbtq support group"),
            limit: 10,
            fact_types: &[],
            #[cfg(feature = "eval-support")]
            trace: None,
        },
    )
    .await
    .expect("fallback preference records");

    let fact_ids = lexical_result
        .records
        .iter()
        .filter_map(|record| record.get("fact_id").and_then(Value::as_str))
        .collect::<Vec<_>>();

    assert_eq!(fact_ids.first().copied(), Some("fact:support-group"));
}

#[tokio::test]
async fn lexical_scan_fallback_observes_bitemporal_ingestion_and_invalidation() {
    let query = "Orion launch mission";
    let cutoff = "2026-01-15T00:00:00Z";
    let future_ingested = json!({
        "fact_id": "fact:future-ingested",
        "fact_type": "note",
        "content": "Orion launch mission begins soon.",
        "quote": "Orion launch mission begins soon.",
        "t_valid": "2025-12-01T00:00:00Z",
        "t_ingested": "2026-04-01T00:00:00Z",
        "t_invalid": null,
        "t_invalid_ingested": null,
    });
    let invalidation_ingested_later = json!({
        "fact_id": "fact:late-invalidation",
        "fact_type": "note",
        "content": "Orion launch mission remains valid until its invalidation is known.",
        "quote": "Orion launch mission remains valid until its invalidation is known.",
        "t_valid": "2025-12-01T00:00:00Z",
        "t_ingested": "2025-12-01T00:00:00Z",
        "t_invalid": "2026-01-10T00:00:00Z",
        "t_invalid_ingested": "2026-04-01T00:00:00Z",
    });
    let scan_rows = vec![future_ingested, invalidation_ingested_later.clone()];
    let db = crate::service::mock_db::MockDbClient::new().expect_query_with(
        |sql| sql.contains("FROM fact"),
        move |sql, _vars| {
            if sql.contains("array::min([term_rank") {
                return Ok(Value::Array(Vec::new()));
            }
            if sql.contains("search::score") {
                return Ok(Value::Array(Vec::new()));
            }
            if sql.contains("t_ingested IS NONE")
                && sql.contains("t_invalid_ingested > type::datetime($cutoff)")
            {
                return Ok(json!([invalidation_ingested_later]));
            }
            Ok(json!(scan_rows))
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

    let result = select_fact_records_for_query(
        &retrieval,
        FactQueryParams {
            cutoff_iso: cutoff,
            query_opt: Some(query),
            limit: 10,
            fact_types: &[],
            #[cfg(feature = "eval-support")]
            trace: None,
        },
    )
    .await
    .expect("select temporal lexical fallback");

    let fact_ids = result
        .records
        .iter()
        .filter_map(|record| record.get("fact_id").and_then(Value::as_str))
        .collect::<Vec<_>>();
    assert_eq!(fact_ids, vec!["fact:late-invalidation"]);
}

#[tokio::test]
async fn initial_and_fallback_ties_keep_same_tier() {
    let query = "Orion launch July";
    let query_terms = search_query_terms(query);
    let fallback_group_count = build_lexical_fallback_queries(&query_terms).len();
    assert!(fallback_group_count > 0);

    let record = json!({
        "fact_id": "fact:tie",
        "fact_type": "note",
        "content": query,
        "quote": query,
        "source_episode": "episode:tie",
        "t_valid": "2026-01-10T10:30:00Z",
        "t_ingested": "2026-01-10T10:30:00Z",
        "scope": "org",
        "ft_score": 1.0
    });
    let initial_record = record.clone();
    let fallback_record = record;
    let db = crate::service::mock_db::MockDbClient::new()
        .expect_query_with(
            |sql| sql.contains("search::score") && !sql.contains("array::min([term_rank"),
            move |_, _| Ok(json!([initial_record.clone()])),
        )
        .expect_query_with(
            |sql| sql.contains("array::min([term_rank") && sql.contains("search::score"),
            move |_, _| Ok(Value::Array(vec![fallback_record.clone()])),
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

    let result = select_fact_records_for_query(
        &retrieval,
        FactQueryParams {
            cutoff_iso: "2026-01-15T10:30:00Z",
            query_opt: Some(query),
            limit: 10,
            fact_types: &[],
            #[cfg(feature = "eval-support")]
            trace: None,
        },
    )
    .await
    .expect("tied lexical channels should be ranked");

    assert!(!result.native_fact_ids.is_empty());
    assert_eq!(result.records.len(), 1);
    assert_eq!(result.records[0]["fact_id"], "fact:tie");
}

#[tokio::test]
async fn select_fact_records_for_short_query_uses_term_fallback() {
    struct ShortQueryFallbackDbClient;

    #[async_trait]
    impl DbClient for ShortQueryFallbackDbClient {
        async fn select_one(
            &self,
            _record_id: &str,
            _namespace: &str,
        ) -> Result<Option<Value>, MemoryError> {
            Ok(None)
        }

        async fn select_table(
            &self,
            _table: crate::storage::table_scope::OwnedTable,
            _namespace: &str,
        ) -> Result<Vec<Value>, MemoryError> {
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
            // The context store now runs the full-text fact retrieval through
            // the core `query` op; serve the canned per-term records here.
            if sql.contains("search::score") {
                if sql.contains("array::min([term_rank") {
                    let answer = json!({
                        "fact_id": "fact:answer",
                        "fact_type": "note",
                        "content": "I will graduate with a degree in Business Administration.",
                        "quote": "I will graduate with a degree in Business Administration.",
                        "source_episode": "episode:1",
                        "t_valid": "2026-01-10T10:30:00Z",
                        "t_ingested": "2026-01-10T10:30:00Z",
                        "scope": "org",
                        "ft_score": 4.0
                    });
                    let generic = json!({
                        "fact_id": "fact:generic",
                        "fact_type": "note",
                        "content": "The degree committee met to review course requirements.",
                        "quote": "The degree committee met to review course requirements.",
                        "source_episode": "episode:2",
                        "t_valid": "2026-01-09T10:30:00Z",
                        "t_ingested": "2026-01-09T10:30:00Z",
                        "scope": "org",
                        "ft_score": 8.0
                    });
                    return Ok(flatten_fixture_groups(json!([
                        [answer.clone()],
                        [generic, answer.clone()],
                        [answer]
                    ])));
                }
                let query = vars.and_then(|vars| vars["query"].as_str().map(str::to_string));
                return Ok(Value::Array(match query.as_deref() {
                    Some("What degree did I graduate with?") => vec![],
                    Some("degree graduate") => vec![json!({
                        "fact_id": "fact:answer",
                        "fact_type": "note",
                        "content": "I will graduate with a degree in Business Administration.",
                        "quote": "I will graduate with a degree in Business Administration.",
                        "source_episode": "episode:1",
                        "t_valid": "2026-01-10T10:30:00Z",
                        "t_ingested": "2026-01-10T10:30:00Z",
                        "scope": "org",
                        "ft_score": 4.0
                    })],
                    Some("degree") => vec![
                        json!({
                            "fact_id": "fact:generic",
                            "fact_type": "note",
                            "content": "The degree committee met to review course requirements.",
                            "quote": "The degree committee met to review course requirements.",
                            "source_episode": "episode:2",
                            "t_valid": "2026-01-09T10:30:00Z",
                            "t_ingested": "2026-01-09T10:30:00Z",
                            "scope": "org",
                            "ft_score": 8.0
                        }),
                        json!({
                            "fact_id": "fact:answer",
                            "fact_type": "note",
                            "content": "I will graduate with a degree in Business Administration.",
                            "quote": "I will graduate with a degree in Business Administration.",
                            "source_episode": "episode:1",
                            "t_valid": "2026-01-10T10:30:00Z",
                            "t_ingested": "2026-01-10T10:30:00Z",
                            "scope": "org",
                            "ft_score": 4.0
                        }),
                    ],
                    Some("graduate") => vec![json!({
                        "fact_id": "fact:answer",
                        "fact_type": "note",
                        "content": "I will graduate with a degree in Business Administration.",
                        "quote": "I will graduate with a degree in Business Administration.",
                        "source_episode": "episode:1",
                        "t_valid": "2026-01-10T10:30:00Z",
                        "t_ingested": "2026-01-10T10:30:00Z",
                        "scope": "org",
                        "ft_score": 4.0
                    })],
                    _ => vec![],
                }));
            }
            Ok(Value::Null)
        }

        async fn apply_migrations(&self, _namespace: &str) -> Result<(), MemoryError> {
            Ok(())
        }
    }

    let service = crate::service::MemoryService::new(
        Arc::new(ShortQueryFallbackDbClient),
        "org".to_string(),
        "warn".to_string(),
        50,
        100,
    )
    .expect("service");

    let retrieval = crate::memory::retrieval_deps::AssembleContextDeps::from(&service);
    let lexical_result = select_fact_records_for_query(
        &retrieval,
        FactQueryParams {
            cutoff_iso: "2026-01-15T10:30:00Z",
            query_opt: Some("What degree did I graduate with?"),
            limit: 5,
            fact_types: &[],
            #[cfg(feature = "eval-support")]
            trace: None,
        },
    )
    .await
    .expect("short-query fallback records");

    let fact_ids = lexical_result
        .records
        .iter()
        .filter_map(|record| record.get("fact_id").and_then(Value::as_str))
        .collect::<Vec<_>>();

    assert!(lexical_result.native_fact_ids.is_empty());
    assert_eq!(fact_ids.first().copied(), Some("fact:answer"));
}
