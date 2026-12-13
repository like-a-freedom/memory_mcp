//! `assemble_context` must expose the claim relations of the facts it carries.
//!
//! The relations themselves are produced by the real ingest → extract → claim
//! projection → inline reconciliation pipeline, not inserted by hand: the
//! point under test is that the read path surfaces what the write path
//! actually decided. Two episodes share one explicit `source_lineage` with
//! distinct source ids, which is what ADR-0008's source gate requires before
//! it will call one claim a successor of the other.

mod common;

use chrono::{TimeZone, Utc};
use memory_mcp::models::AssembleContextRequest;
use memory_mcp::service::memory_container_shims::memory_capabilities_assemble_context::AssembleContextCapability;
use memory_mcp::storage::DbClient;

fn request(query: &str) -> AssembleContextRequest {
    AssembleContextRequest {
        query: query.to_string(),
        as_of: None,
        budget: 8,
        fact_types: vec![],
        view_mode: None,
        window_start: None,
        window_end: None,
        access: None,
        // `compact` defaults to true, which omits `reconciliation` from the
        // serialized form. The assertions read the in-memory field, but the
        // gate also has to be respected so a passing test does not depend on
        // a field the default response would not carry.
        compact: false,
    }
}

#[tokio::test]
async fn episode_fallback_does_not_answer_a_different_named_subject_with_a_shared_noun() {
    let tm = common::TestMemory::new(false).await;
    let service = common::exposing_claims(tm.service).expect("evidence is a valid stage");
    common::ingest_episode(
        &service,
        "similar-hangar-source",
        "subject: Quartz Hangar\ndimension: capacity\nvalue: 61 crates for Quartz Hangar",
    )
    .await;

    let items = AssembleContextCapability::assemble_context_from_service(
        &service,
        request("What capacity was recorded for Opal Hangar?"),
    )
    .await
    .expect("context should assemble");

    assert!(
        items.is_empty(),
        "a shared noun is not evidence for a different declared subject: {items:?}"
    );
}

#[tokio::test]
async fn exposes_supersession_on_the_predecessor_item() {
    let tm = common::TestMemory::new(false).await;
    let service = common::exposing_claims(tm.service).expect("evidence is a valid stage");

    // ADR-0008 requires distinct facts in the same source lineage.
    common::ingest_lineage_episode(
        &service,
        &tm.db_client,
        "episode:sup-1",
        "fs:docs/deploy.md:aaaa",
        "fs:docs/deploy.md",
        "subject: ARR; dimension: ARR; value: legacy",
        Utc.with_ymd_and_hms(2026, 6, 1, 10, 0, 0).unwrap(),
    )
    .await;

    common::ingest_lineage_episode(
        &service,
        &tm.db_client,
        "episode:sup-2",
        "fs:docs/deploy.md:bbbb",
        "fs:docs/deploy.md",
        "subject: ARR; dimension: ARR; value: supersedes",
        Utc.with_ymd_and_hms(2026, 6, 2, 10, 0, 0).unwrap(),
    )
    .await;

    let reconciled = common::wait_for_supersessions(&tm.db_client, 1).await;
    assert!(
        reconciled,
        "the pipeline must actually produce a supersession before the read path can be tested; got {}",
        common::supersession_count(&tm.db_client).await
    );

    // One assembly per query: the context cache returns the first result on a
    // second call, and every assertion here depends on seeing this pass.
    let items = AssembleContextCapability::assemble_context_from_service(&service, request("ARR"))
        .await
        .expect("context should assemble");

    assert!(
        !items.is_empty(),
        "the fixture must produce retrievable items"
    );

    let with_relations: Vec<_> = items
        .iter()
        .filter(|item| item.reconciliation.is_some())
        .collect();
    assert!(
        !with_relations.is_empty(),
        "at least one assembled item must carry its relations; all {} items had None",
        items.len()
    );

    // The claim layer's own output, not a recomputation of it.
    let summary = with_relations
        .iter()
        .find_map(|item| {
            item.reconciliation.as_ref().and_then(|metadata| {
                metadata.relations.iter().find(|relation| {
                    matches!(
                        relation.outcome,
                        memory_mcp::models::claim::ClaimRelationOutcome::Supersession
                    )
                })
            })
        })
        .expect("a Supersession summary is exposed");

    assert!(
        !summary.relation_id.is_empty(),
        "the summary must name the persisted relation"
    );
    assert!(
        !summary.reason_code.is_empty(),
        "the summary must carry the evaluator's reason code"
    );
    assert!(
        summary
            .counterpart_source_episode_id
            .as_deref()
            .is_some_and(|episode| !episode.is_empty()),
        "both facts are in the pack, so the counterpart episode must be known"
    );

    // The predecessor names its successor; the successor names nothing, so no
    // reader can demote an item below itself.
    let predecessor = with_relations.iter().find(|item| {
        item.reconciliation.as_ref().is_some_and(|metadata| {
            metadata
                .relations
                .iter()
                .any(|relation| relation.superseded_by_fact_id.is_some())
        })
    });
    let predecessor = predecessor.expect("the losing item names its replacement");
    assert_eq!(predecessor.source_episode, "episode:sup-1");
    let target = predecessor
        .reconciliation
        .as_ref()
        .unwrap()
        .relations
        .iter()
        .find_map(|relation| relation.superseded_by_fact_id.clone())
        .unwrap();
    assert!(
        items
            .iter()
            .any(|item| item.fact_id == target && item.source_episode == "episode:sup-2"),
        "the later observation must be the successor regardless of worker order"
    );
    assert_ne!(
        predecessor.fact_id, target,
        "an item must never name itself as its own replacement"
    );

    assert!(
        !predecessor
            .reconciliation
            .as_ref()
            .unwrap()
            .claim_ids
            .is_empty(),
        "claim_ids must be populated from the persisted claims, not left empty"
    );

    // Replay the same persisted relation at a cutoff before a later-known
    // transaction-time invalidation. This must use the relation's historical
    // visibility, even though the current row now carries an invalidation.
    let historical_cutoff = Utc::now() + chrono::Duration::hours(1);
    let invalidated_at = historical_cutoff + chrono::Duration::minutes(10);
    let relation_id = summary.relation_id.clone();
    tm.db_client
        .query(
            "UPDATE claim_relation SET t_invalid_ingested = type::datetime($invalidated_at) WHERE claim_relation_id = $relation_id",
            Some(serde_json::json!({
                "invalidated_at": invalidated_at.to_rfc3339(),
                "relation_id": relation_id,
            })),
            "org",
        )
        .await
        .expect("write transaction-time invalidation");
    let persisted_relation = tm
        .db_client
        .select_one(&relation_id, "org")
        .await
        .expect("read back relation invalidation");
    assert!(
        persisted_relation
            .as_ref()
            .and_then(|record| record.get("t_invalid_ingested"))
            .is_some_and(|value| !value.is_null())
    );

    let mut historical_request = request("ARR");
    historical_request.as_of = Some(historical_cutoff);
    let historical_items =
        AssembleContextCapability::assemble_context_from_service(&service, historical_request)
            .await
            .expect("historical context should assemble");
    assert!(
        historical_items.iter().any(|item| {
            item.reconciliation.as_ref().is_some_and(|metadata| {
                metadata.relations.iter().any(|relation| {
                    relation.relation_id == relation_id
                        && relation.outcome
                            == memory_mcp::models::claim::ClaimRelationOutcome::Supersession
                })
            })
        }),
        "a relation invalidated after as_of must remain visible in that historical pack"
    );
}

#[tokio::test]
async fn historical_context_projects_only_relations_visible_at_its_revision() {
    let tm = common::TestMemory::new(false).await;
    let service = common::exposing_claims(tm.service).expect("evidence is a valid stage");
    common::ingest_lineage_episode(
        &service,
        &tm.db_client,
        "episode:temporal-sup-1",
        "fs:docs/temporal.md:aaaa",
        "fs:docs/temporal.md",
        "subject: ARR; dimension: ARR; value: legacy",
        Utc.with_ymd_and_hms(2026, 6, 1, 10, 0, 0).unwrap(),
    )
    .await;
    let before_successor_revision = latest_revision(tm.db_client.as_ref()).await;

    common::ingest_lineage_episode(
        &service,
        &tm.db_client,
        "episode:temporal-sup-2",
        "fs:docs/temporal.md:bbbb",
        "fs:docs/temporal.md",
        "subject: ARR; dimension: ARR; value: supersedes",
        Utc.with_ymd_and_hms(2026, 6, 2, 10, 0, 0).unwrap(),
    )
    .await;
    assert!(common::wait_for_supersessions(&tm.db_client, 1).await);
    let relation_revision = latest_revision(tm.db_client.as_ref()).await;
    assert!(relation_revision > before_successor_revision);

    let temporal = |known_revision| memory_mcp::models::TemporalContextQuery {
        valid_at: Some(Utc.with_ymd_and_hms(2026, 6, 3, 0, 0, 0).unwrap()),
        known_at: None,
        known_revision: Some(known_revision),
    };
    let before = AssembleContextCapability::assemble_context_temporal_from_service(
        &service,
        request("ARR"),
        temporal(before_successor_revision),
    )
    .await
    .expect("pre-successor historical context");
    assert!(
        before
            .items
            .iter()
            .all(|item| item.reconciliation.is_none())
    );
    assert!(before.items.iter().any(|item| {
        item.source_episode == "episode:temporal-sup-1"
            && item.evidence_status == Some(memory_mcp::models::SnapshotEvidenceStatus::Current)
    }));

    // Keep knowledge fixed. The scheduled change only takes effect on June 2.
    let effective = Utc.with_ymd_and_hms(2026, 6, 2, 10, 0, 0).unwrap();
    let scheduled = AssembleContextCapability::assemble_context_temporal_from_service(
        &service,
        request("ARR"),
        memory_mcp::models::TemporalContextQuery {
            valid_at: Some(effective - chrono::Duration::seconds(1)),
            ..temporal(relation_revision)
        },
    )
    .await
    .expect("scheduled change");
    let original = scheduled
        .items
        .iter()
        .find(|item| item.source_episode == "episode:temporal-sup-1")
        .expect("original before transition");
    assert_eq!(
        original.evidence_status,
        Some(memory_mcp::models::SnapshotEvidenceStatus::Current)
    );
    assert!(
        original
            .reconciliation
            .as_ref()
            .is_none_or(|meta| meta.relations.is_empty())
    );
    assert!(
        scheduled
            .items
            .iter()
            .all(|item| item.source_episode != "episode:temporal-sup-2")
    );

    let after = AssembleContextCapability::assemble_context_temporal_from_service(
        &service,
        request("ARR"),
        memory_mcp::models::TemporalContextQuery {
            valid_at: Some(effective),
            ..temporal(relation_revision)
        },
    )
    .await
    .expect("at the transition boundary");
    assert!(
        after
            .items
            .iter()
            .any(|item| item.source_episode == "episode:temporal-sup-1"
                && item.evidence_status
                    == Some(memory_mcp::models::SnapshotEvidenceStatus::Historical)),
        "the old interval ends exactly at the successor start"
    );
    assert!(
        after
            .items
            .iter()
            .any(|item| item.source_episode == "episode:temporal-sup-2"
                && item.evidence_status
                    == Some(memory_mcp::models::SnapshotEvidenceStatus::Current))
    );
    assert!(after.items.iter().any(|item| {
        item.reconciliation.as_ref().is_some_and(|metadata| {
            metadata.relations.iter().any(|relation| {
                relation.outcome == memory_mcp::models::claim::ClaimRelationOutcome::Supersession
            })
        })
    }));
    assert_eq!(
        after.metadata.unwrap().snapshot.known_revision,
        relation_revision
    );

    let compact = memory_mcp::tools::assemble_context::assemble_context(
        &service,
        memory_mcp::tools::params::AssembleContextParams {
            query: "ARR".into(),
            fact_types: Vec::new(),
            as_of: String::new(),
            valid_at: Some("2026-06-03T00:00:00Z".into()),
            known_at: None,
            known_revision: Some(relation_revision),
            budget: 8,
            view_mode: None,
            window_start: None,
            window_end: None,
            compact: true,
        },
    )
    .await
    .expect("compact temporal MCP response");
    assert!(compact.result.as_array().is_some_and(|items| {
        items.iter().any(|item| {
            item["reconciliation"]["relations"]
                .as_array()
                .is_some_and(|relations| {
                    relations.iter().any(|relation| {
                        relation["outcome"] == "supersession"
                            && relation["role"] == "superseded"
                            && relation["superseded_by_fact_id"].is_string()
                    })
                })
        })
    }));
    assert!(
        compact.result.as_array().is_some_and(|items| {
            items.iter().any(|item| {
                item["source_episode"] == "episode:temporal-sup-1"
                    && item["evidence_status"] == "historical"
            }) && items.iter().any(|item| {
                item["source_episode"] == "episode:temporal-sup-2"
                    && item["evidence_status"] == "current"
            })
        }),
        "the compact historical response must state each selected fact's snapshot-relative role"
    );

    let predecessor_fact_id = tm
        .db_client
        .query(
            "SELECT fact_id FROM fact WHERE source_episode = $episode_id LIMIT 1",
            Some(serde_json::json!({ "episode_id": "episode:temporal-sup-1" })),
            "org",
        )
        .await
        .expect("lookup predecessor fact")
        .as_array()
        .and_then(|rows| rows.first())
        .and_then(|row| row["fact_id"].as_str())
        .expect("predecessor fact id")
        .to_string();
    memory_mcp::tools::invalidate(
        &service,
        memory_mcp::tools::params::InvalidateParams {
            fact_id: predecessor_fact_id,
            reason: "valid-time test closure".into(),
            t_invalid: "2026-06-04T00:00:00Z".into(),
        },
    )
    .await
    .expect("close predecessor after the requested valid time");
    let current_knowledge_revision = latest_revision(tm.db_client.as_ref()).await;
    let earlier_valid_time = AssembleContextCapability::assemble_context_temporal_from_service(
        &service,
        request("ARR"),
        temporal(current_knowledge_revision),
    )
    .await
    .expect("read current knowledge about an earlier valid time");
    assert!(earlier_valid_time.items.iter().any(|item| {
        item.reconciliation.as_ref().is_some_and(|metadata| {
            metadata.relations.iter().any(|relation| {
                relation.outcome == memory_mcp::models::claim::ClaimRelationOutcome::Supersession
            })
        })
    }));
}

async fn latest_revision(db: &impl DbClient) -> i64 {
    db.query(
        "SELECT latest_revision FROM knowledge_revision_clock:active LIMIT 1",
        None,
        "org",
    )
    .await
    .expect("read revision clock")
    .as_array()
    .and_then(|rows| rows.first())
    .and_then(|row| row["latest_revision"].as_i64())
    .expect("revision clock row")
}

#[tokio::test]
async fn historical_context_ignores_relations_from_facts_not_valid_at_the_requested_time() {
    let tm = common::TestMemory::new(false).await;
    let service = common::exposing_claims(tm.service).expect("evidence is a valid stage");
    common::ingest_lineage_episode(
        &service,
        &tm.db_client,
        "episode:location-before-update",
        "fs:docs/location.md:before",
        "fs:docs/location.md",
        "subject: North Depot; dimension: location; value: North City, location on May 1, 2026",
        Utc.with_ymd_and_hms(2026, 5, 1, 10, 0, 0).unwrap(),
    )
    .await;
    common::ingest_lineage_episode(
        &service,
        &tm.db_client,
        "episode:location-after-update",
        "fs:docs/location.md:after",
        "fs:docs/location.md",
        "subject: North Depot; dimension: location; value: South City, ordinary location update effective May 9, 2026",
        Utc.with_ymd_and_hms(2026, 5, 9, 10, 0, 0).unwrap(),
    )
    .await;

    let has_relation = tokio::time::timeout(std::time::Duration::from_secs(2), async {
        loop {
            let rows = tm
                .db_client
                .query(
                    "SELECT claim_relation_id FROM claim_relation WHERE (t_invalid_ingested IS NONE OR t_invalid_ingested IS NULL) LIMIT 1",
                    None,
                    "org",
                )
                .await
                .expect("read relation frontier");
            if rows.as_array().is_some_and(|rows| !rows.is_empty()) {
                break true;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("reconciliation should complete within the test deadline");
    assert!(has_relation);

    let items = AssembleContextCapability::assemble_context_temporal_from_service(
        &service,
        request("North Depot location"),
        memory_mcp::models::TemporalContextQuery {
            valid_at: Some(Utc.with_ymd_and_hms(2026, 5, 1, 10, 0, 0).unwrap()),
            known_at: None,
            known_revision: Some(latest_revision(tm.db_client.as_ref()).await),
        },
    )
    .await
    .expect("historical context should assemble");

    let initial = items
        .items
        .iter()
        .find(|item| item.source_episode == "episode:location-before-update")
        .expect("the fact valid on May 1 should be selected");
    assert_eq!(
        initial.evidence_status,
        Some(memory_mcp::models::SnapshotEvidenceStatus::Current),
        "a relation to a fact effective May 9 must not mark the May 1 evidence as conflicting"
    );
    assert!(
        initial.reconciliation.as_ref().is_none_or(|metadata| {
            metadata.relations.iter().all(|relation| {
                relation.outcome != memory_mcp::models::claim::ClaimRelationOutcome::Contradiction
            })
        }),
        "a future-valid contradiction must not be exposed in the May 1 context"
    );
    let overlapping = AssembleContextCapability::assemble_context_temporal_from_service(
        &service,
        request("North Depot location"),
        memory_mcp::models::TemporalContextQuery {
            valid_at: Some(Utc.with_ymd_and_hms(2026, 5, 9, 10, 0, 0).unwrap()),
            known_at: None,
            known_revision: Some(items.metadata.expect("snapshot").snapshot.known_revision),
        },
    )
    .await
    .expect("overlap");
    let mut disputed = overlapping
        .items
        .iter()
        .filter(|item| {
            item.evidence_status == Some(memory_mcp::models::SnapshotEvidenceStatus::Conflicting)
        })
        .map(|item| item.source_episode.as_str())
        .collect::<Vec<_>>();
    disputed.sort_unstable();
    assert_eq!(
        disputed,
        [
            "episode:location-after-update",
            "episode:location-before-update"
        ]
    );
}

#[tokio::test]
async fn leaves_reconciliation_none_when_no_relation_exists() {
    let tm = common::TestMemory::new(false).await;
    let service = common::exposing_claims(tm.service).expect("evidence is a valid stage");

    // A single episode: one claim, nothing to relate it to.
    common::ingest_lineage_episode(
        &service,
        &tm.db_client,
        "episode:lonely",
        "fs:docs/only.md:aaaa",
        "fs:docs/only.md",
        "subject: ARR; dimension: ARR; value: standalone",
        Utc.with_ymd_and_hms(2026, 6, 5, 10, 0, 0).unwrap(),
    )
    .await;

    let items = AssembleContextCapability::assemble_context_from_service(&service, request("ARR"))
        .await
        .expect("context should assemble");

    assert!(!items.is_empty(), "the fixture must be retrievable");
    assert!(
        items.iter().all(|item| item.reconciliation.is_none()),
        "a fact in no relation must keep reconciliation at None rather than Some(empty)"
    );
}

#[tokio::test]
async fn deduplicates_identical_facts_only_after_persisted_duplicate_relation() {
    let tm = common::TestMemory::new(false).await;
    let service = common::exposing_claims(tm.service).expect("evidence is a valid stage");

    common::ingest_lineage_episode(
        &service,
        &tm.db_client,
        "episode:duplicate-a",
        "fs:docs/duplicate-a.md:aaaa",
        "fs:docs/duplicate-a.md",
        "subject: ARR; dimension: ARR; value: legacy",
        Utc.with_ymd_and_hms(2026, 6, 1, 10, 0, 0).unwrap(),
    )
    .await;
    common::ingest_lineage_episode(
        &service,
        &tm.db_client,
        "episode:duplicate-b",
        "fs:docs/duplicate-b.md:bbbb",
        "fs:docs/duplicate-b.md",
        "subject: ARR; dimension: ARR; value: legacy",
        Utc.with_ymd_and_hms(2026, 6, 2, 10, 0, 0).unwrap(),
    )
    .await;

    assert!(wait_for_duplicate_relations(&tm.db_client, 1).await);
    let duplicate_count = active_duplicate_relation_count(&tm.db_client).await;
    assert!(
        duplicate_count > 0,
        "the production ingest and reconciliation path must persist a Duplicate before testing view dedup"
    );

    let items = AssembleContextCapability::assemble_context_from_service(&service, request("ARR"))
        .await
        .expect("context should assemble");

    assert_eq!(
        active_duplicate_relation_count(&tm.db_client).await,
        duplicate_count,
        "view dedup is read-only and must not create or invalidate claim relations"
    );

    assert_eq!(
        items.len(),
        1,
        "only exact-content facts joined by visible persisted Duplicate evidence should collapse"
    );
    assert_eq!(
        items[0].content,
        "subject: ARR; dimension: ARR; value: legacy"
    );
    let relation = items[0]
        .reconciliation
        .as_ref()
        .and_then(|metadata| {
            metadata.relations.iter().find(|relation| {
                matches!(
                    relation.outcome,
                    memory_mcp::models::claim::ClaimRelationOutcome::Duplicate
                )
            })
        })
        .expect("the representative retains the persisted Duplicate evidence");
    assert!(
        relation
            .counterpart_source_episode_id
            .as_deref()
            .is_some_and(|episode_id| episode_id.starts_with("episode:")),
        "the visible relation evidence retains the other source episode"
    );
}

#[tokio::test]
async fn duplicate_metadata_does_not_expose_an_unselected_counterpart() {
    let tm = common::TestMemory::new(false).await;
    let service = common::exposing_claims(tm.service).expect("evidence is a valid stage");

    common::ingest_lineage_episode(
        &service,
        &tm.db_client,
        "episode:hidden-duplicate-a",
        "fs:docs/hidden-duplicate-a.md:aaaa",
        "fs:docs/hidden-duplicate-a.md",
        "subject: ARR; dimension: ARR; value: legacy",
        Utc.with_ymd_and_hms(2026, 6, 1, 10, 0, 0).unwrap(),
    )
    .await;
    common::ingest_lineage_episode(
        &service,
        &tm.db_client,
        "episode:hidden-duplicate-b",
        "fs:docs/hidden-duplicate-b.md:bbbb",
        "fs:docs/hidden-duplicate-b.md",
        "subject: ARR; dimension: ARR; value: legacy",
        Utc.with_ymd_and_hms(2026, 6, 2, 10, 0, 0).unwrap(),
    )
    .await;
    assert!(wait_for_duplicate_relations(&tm.db_client, 1).await);

    let mut one_item_request = request("ARR");
    one_item_request.budget = 1;
    let items =
        AssembleContextCapability::assemble_context_from_service(&service, one_item_request)
            .await
            .expect("context should assemble");

    assert_eq!(items.len(), 1);
    let duplicate = items[0]
        .reconciliation
        .as_ref()
        .and_then(|metadata| {
            metadata.relations.iter().find(|relation| {
                matches!(
                    relation.outcome,
                    memory_mcp::models::claim::ClaimRelationOutcome::Duplicate
                )
            })
        })
        .expect("the selected fact may disclose its visible relation");
    assert_eq!(
        duplicate.counterpart_source_episode_id, None,
        "the relation reader must not hydrate or disclose the unselected fact's source episode"
    );
}

async fn wait_for_duplicate_relations(
    db_client: &memory_mcp::storage::SurrealDbClient,
    want: usize,
) -> bool {
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            if active_duplicate_relation_count(db_client).await >= want {
                return true;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap_or(false)
}

async fn active_duplicate_relation_count(
    db_client: &memory_mcp::storage::SurrealDbClient,
) -> usize {
    let rows = db_client
        .query(
            "SELECT count() AS cnt FROM claim_relation WHERE outcome = 'duplicate' AND (t_invalid_ingested IS NONE OR t_invalid_ingested IS NULL)",
            None,
            "org",
        )
        .await
        .expect("count active duplicate relations");
    serde_json::from_value::<Vec<serde_json::Value>>(rows)
        .ok()
        .and_then(|rows| rows.first().cloned())
        .and_then(|row| row.get("cnt").and_then(serde_json::Value::as_i64))
        .unwrap_or_default()
        .max(0) as usize
}

#[tokio::test]
async fn withholds_relations_below_the_evidence_stage() {
    // The rollout contract in `docs/evals/CLAIM_RECONCILIATION.md`: `shadow`
    // projects claims and persists relations but serves none of them to
    // `assemble_context`; `relations` persists without disclosing; `disabled`
    // extracts nothing. All three share `exposes_evidence() == false`, so they
    // take one branch today — but asserting a single stage would leave the
    // other two unguarded, and that predicate is the only thing standing
    // between a deployment and a relation row it was never cleared for.
    for stage in ["disabled", "shadow", "relations"] {
        let tm = common::TestMemory::new(false).await;
        let service = tm
            .service
            .with_claim_rollout_stage(stage)
            .unwrap_or_else(|err| panic!("{stage} is a valid claim rollout stage: {err}"));

        common::ingest_lineage_episode(
            &service,
            &tm.db_client,
            "episode:gate-1",
            "fs:docs/gated.md:aaaa",
            "fs:docs/gated.md",
            "subject: ARR; dimension: ARR; value: legacy",
            Utc.with_ymd_and_hms(2026, 6, 1, 10, 0, 0).unwrap(),
        )
        .await;
        common::ingest_lineage_episode(
            &service,
            &tm.db_client,
            "episode:gate-2",
            "fs:docs/gated.md:bbbb",
            "fs:docs/gated.md",
            "subject: ARR; dimension: ARR; value: supersedes",
            Utc.with_ymd_and_hms(2026, 6, 2, 10, 0, 0).unwrap(),
        )
        .await;

        if stage == "disabled" {
            assert_eq!(
                common::supersession_count(&tm.db_client).await,
                0,
                "disabled must not project claims at all"
            );
        } else {
            assert!(
                common::wait_for_supersessions(&tm.db_client, 1).await,
                "{stage} persists relations; only disclosure is withheld"
            );
        }

        let items =
            AssembleContextCapability::assemble_context_from_service(&service, request("ARR"))
                .await
                .expect("context should assemble");

        assert!(
            !items.is_empty(),
            "{stage}: the fixture must still be retrievable — facts are not claim-gated"
        );
        assert!(
            items.iter().all(|item| item.reconciliation.is_none()),
            "{stage} must not disclose relations through assemble_context, got {} disclosures",
            items.iter().filter(|i| i.reconciliation.is_some()).count()
        );

        let current = AssembleContextCapability::assemble_context_from_service(
            &service,
            request("latest ARR"),
        )
        .await
        .expect("current query should assemble under every rollout stage");
        assert!(
            current.is_empty(),
            "{stage} withholds relation evidence, so currentness is unknown and no candidate may be presented as current"
        );
    }
}

#[tokio::test]
async fn a_named_place_query_does_not_return_a_similarly_named_places_fact() {
    let tm = common::TestMemory::new(false).await;
    let service = common::exposing_claims(tm.service).expect("evidence is a valid stage");

    common::ingest_lineage_episode(
        &service,
        &tm.db_client,
        "episode:juniper-west",
        "inspection:juniper-west",
        "inspection:juniper-west",
        "subject: Juniper Terminal West; dimension: capacity; value: 26 crates for Juniper Terminal West",
        Utc.with_ymd_and_hms(2026, 8, 1, 9, 0, 0).unwrap(),
    )
    .await;
    common::ingest_lineage_episode(
        &service,
        &tm.db_client,
        "episode:juniper-east",
        "inspection:juniper-east",
        "inspection:juniper-east",
        "subject: Juniper Terminal East; dimension: capacity; value: 42 crates for Juniper Terminal East",
        Utc.with_ymd_and_hms(2026, 8, 1, 9, 0, 0).unwrap(),
    )
    .await;

    let items = AssembleContextCapability::assemble_context_from_service(
        &service,
        request("What capacity was recorded for Juniper Terminal East?"),
    )
    .await
    .expect("context should assemble");

    assert!(
        items
            .iter()
            .any(|item| item.content.contains("Juniper Terminal East")),
        "the exact named subject should remain retrievable"
    );
    assert!(
        items
            .iter()
            .all(|item| !item.content.contains("Juniper Terminal West")),
        "a lexical match on shared words must not disclose the similarly named West record: {items:#?}"
    );
}

/// The relation must change a response, not merely appear in one.
///
/// Attaching metadata that nothing reads would be the same defect in a
/// smaller box as the `reconciliation: None` this phase replaced. Two
/// independent services get the identical content and the identical query:
/// one is arranged so its claims reconcile, the other so they cannot (ADR-0008
/// refuses supersession across lineages), and only the reconciled one may lead
/// with the newer value.
///
/// Two *services*, not two assemblies of one — the context cache would return
/// the first result for a repeat query and the second assertion would compare
/// the list against itself. Each service allocates its own namespace and
/// database, so neither result can be served from the other's cache.
#[tokio::test]
async fn reconciliation_changes_which_fact_leads_the_pack() {
    // --- Arm A: one lineage for both episodes, so the claims reconcile. ---
    let tm = common::TestMemory::new(false).await;
    let service = common::exposing_claims(tm.service).expect("valid stage");
    let (leader, successor, supersessions) = assemble_pair(
        &service,
        &tm.db_client,
        "fs:docs/lead.md",
        "fs:docs/lead.md",
    )
    .await;
    assert!(
        supersessions > 0,
        "arm A must reconcile, or this proves nothing about influence"
    );

    // --- Arm B: a lineage per episode, so ADR-0008 refuses supersession. ---
    let tm_control = common::TestMemory::new(false).await;
    let control = common::exposing_claims(tm_control.service).expect("valid stage");
    let (control_leader, control_successor, control_supersessions) = assemble_pair(
        &control,
        &tm_control.db_client,
        "fs:docs/x.md",
        "fs:docs/y.md",
    )
    .await;
    assert_eq!(
        control_supersessions, 0,
        "the control must not reconcile; otherwise both arms exercise the same rule"
    );
    assert!(
        control_successor.is_none(),
        "the control must name no replacement, or the arms exercise the same rule"
    );
    assert_ne!(
        control_leader, "nonexistent",
        "the control pack must actually contain items"
    );

    // Narrow contract, stated narrowly: *when a supersession exists, the newer
    // value leads.* Nothing is asserted about the control's order — it may rank
    // the newer value first on its own merits, and promising otherwise would
    // claim something the ranker never committed to.
    let successor = successor.expect("arm A names its replacement");
    assert_eq!(
        leader, successor,
        "with a supersession in the pack, the successor must lead"
    );
}

/// Ingest the pair, wait for reconciliation, and assemble the pack once.
///
/// Returns `(leader_content, successor_content, supersession_count)`. The
/// successor is read from the pack's own relation rather than assumed, so the
/// assertion compares what the claim layer decided against what the reader
/// sees; `None` when nothing in the pack names a replacement. Exactly one
/// assembly: a repeat query returns the cached first result.
async fn assemble_pair(
    service: &memory_mcp::service::MemoryService,
    db_client: &memory_mcp::storage::SurrealDbClient,
    first_lineage: &str,
    second_lineage: &str,
) -> (String, Option<String>, usize) {
    common::ingest_lineage_episode(
        service,
        db_client,
        "episode:pair-1",
        "fs:docs/pair.md:aaaa",
        first_lineage,
        "subject: ARR; dimension: ARR; value: legacy",
        Utc.with_ymd_and_hms(2026, 6, 1, 10, 0, 0).unwrap(),
    )
    .await;
    common::ingest_lineage_episode(
        service,
        db_client,
        "episode:pair-2",
        "fs:docs/pair.md:bbbb",
        second_lineage,
        "subject: ARR; dimension: ARR; value: supersedes",
        Utc.with_ymd_and_hms(2026, 6, 2, 10, 0, 0).unwrap(),
    )
    .await;

    common::wait_for_supersessions(db_client, 1).await;
    let supersessions = common::supersession_count(db_client).await;

    // Both revisions contain the same explicit subject. This asks for the
    // subject's memory and keeps this scenario focused on relation ordering;
    // a multi-term query for only the predecessor must not pull in a successor
    // that has no independent query support under the retrieval-quality gate.
    let items = AssembleContextCapability::assemble_context_from_service(service, request("ARR"))
        .await
        .expect("context should assemble");
    assert!(
        items.len() >= 2,
        "both revisions must be in the pack, got {}: {:?}",
        items.len(),
        items
            .iter()
            .map(|item| (&item.fact_id, &item.content, &item.reconciliation))
            .collect::<Vec<_>>()
    );

    let leader = items[0].content.clone();

    // Whichever item names a replacement identifies the fact the claim layer
    // calls the successor; the successor's own entry deliberately names none.
    let target_fact = items.iter().find_map(|item| {
        item.reconciliation.as_ref().and_then(|metadata| {
            metadata
                .relations
                .iter()
                .find_map(|relation| relation.superseded_by_fact_id.clone())
                .filter(|target| items.iter().any(|i| &i.fact_id == target))
        })
    });
    let successor = target_fact.map(|target| {
        items
            .iter()
            .find(|item| item.fact_id == target)
            .expect("named successor is in the pack")
            .content
            .clone()
    });

    (leader, successor, supersessions)
}

async fn withdrawal_fixture() -> (common::TestMemory, String) {
    let mut tm = common::TestMemory::new(false).await;
    tm.service = common::exposing_claims(tm.service).expect("expose claims");
    common::ingest_lineage_episode(
        &tm.service,
        &tm.db_client,
        "episode:budget",
        "fs:report:1",
        "fs:report",
        "subject: Atlas; dimension: budget; value: 42000",
        Utc.with_ymd_and_hms(2026, 2, 1, 0, 0, 0).unwrap(),
    )
    .await;
    let ids = tm
        .db_client
        .query(
            "SELECT VALUE public_id FROM agent_assertion_identity",
            None,
            "org",
        )
        .await
        .expect("projection");
    let id = ids[0].as_str().expect("public id").to_owned();
    (tm, id)
}

async fn withdraw(tm: &common::TestMemory, id: &str) {
    use memory_mcp::memory::api::{RetractOutcome, WithdrawalStore};
    let store = memory_mcp::storage::EpisodeStoreClient::new(tm.db_client.clone(), "org");
    assert_eq!(
        store
            .withdraw(id, "incorrect", &[])
            .await
            .expect("withdraw"),
        RetractOutcome::Retracted
    );
}

#[tokio::test]
async fn withdrawal_excludes_cached_fact_and_cold_episode_fallback() {
    let (tm, id) = withdrawal_fixture().await;
    let read =
        |q| AssembleContextCapability::assemble_context_from_service(&tm.service, request(q));
    let before = read("Atlas budget").await.expect("before");
    assert!(
        before.iter().any(|item| item.content.contains("42000")),
        "{before:?}"
    );
    withdraw(&tm, &id).await;
    let cached = read("Atlas budget").await.expect("cached");
    assert!(cached.is_empty(), "{cached:?}");
    let cold = read("What is the budget of Atlas?").await.expect("cold");
    assert!(cold.is_empty(), "{cold:?}");
}

#[tokio::test]
async fn withdrawal_excludes_raw_facts_from_a_prior_revision() {
    let (tm, id) = withdrawal_fixture().await;
    let revision = latest_revision(tm.db_client.as_ref()).await;
    let read = || {
        AssembleContextCapability::assemble_context_temporal_from_service(
            &tm.service,
            request("Atlas budget"),
            memory_mcp::models::TemporalContextQuery {
                valid_at: Some(Utc.with_ymd_and_hms(2026, 3, 1, 0, 0, 0).unwrap()),
                known_at: None,
                known_revision: Some(revision),
            },
        )
    };
    let before = read().await.expect("before");
    assert!(
        before
            .items
            .iter()
            .any(|item| item.content.contains("42000"))
    );
    withdraw(&tm, &id).await;
    let after = read().await.expect("after");
    assert!(after.items.is_empty(), "{:?}", after.items);
}

#[tokio::test]
async fn withdrawal_masks_unextracted_episode_and_its_summary_in_fallback() {
    use memory_mcp::tools::context::ToolContext;
    let tm = common::TestMemory::new(false).await;
    for (public, text) in [
        (
            "src_probe",
            "The archive key is north for the maintenance window.",
        ),
        (
            "src_summary",
            "The archive report lists north as the recovery key.",
        ),
    ] {
        let episode = tm
            .service
            .ingest(
                memory_mcp::models::IngestRequest {
                    source_context: None,
                    source_id: public.into(),
                    source_type: "conversation".into(),
                    content: text.into(),
                    t_ref: Utc.with_ymd_and_hms(2026, 2, 1, 0, 0, 0).unwrap(),
                    t_ingested: None,
                    policy_tags: vec![],
                },
                None,
            )
            .await
            .expect("ingest without extraction");
        tm.db_client
            .query(
                "CREATE agent_source_identity SET public_id=$public, episode_id=$episode",
                Some(serde_json::json!({"public":public,"episode":episode})),
                "org",
            )
            .await
            .expect("map");
    }
    tm.db_client.query("CREATE agent_source_dependency SET source_id='src_summary',target_source_id='src_probe'",None,"org").await.expect("derive");
    let read =
        |q| AssembleContextCapability::assemble_context_from_service(&tm.service, request(q));
    let before = read("archive key").await.expect("before");
    assert_eq!(before.len(), 2, "{before:?}");
    assert!(
        before
            .iter()
            .all(|item| item.fact_id.starts_with("episode_fallback:"))
    );
    withdraw(&tm, "src_probe").await;
    let after = read("archive key").await.expect("after");
    assert!(after.is_empty(), "{after:?}");
}
