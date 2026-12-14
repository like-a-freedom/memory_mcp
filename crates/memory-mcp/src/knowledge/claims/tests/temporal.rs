use super::*;

#[tokio::test]
async fn withdrawn_counterpart_cannot_consume_the_only_relation_slot() {
    let store = embedded_claim_store().await;
    seed_claims(
        &store,
        vec![
            fact_claim("base", "fact:base", "episode:base"),
            fact_claim("hidden", "fact:hidden", "episode:hidden"),
            fact_claim("open", "fact:open", "episode:open"),
        ],
    )
    .await;
    for (name, other) in [("a", "hidden"), ("b", "open")] {
        let mut relation = fact_relation(
            name,
            "base",
            other,
            crate::models::claim::ClaimRelationOutcome::Supersession,
            Some("base"),
            Some(other),
            None,
        );
        relation.left_fact_id = Some(FactId::from("fact:base"));
        relation.right_fact_id = Some(FactId::from(format!("fact:{other}")));
        relation.schema_family = Some(crate::models::claim::ClaimSchemaFamily::Attribute);
        seed_relation(&store, &relation).await;
    }
    store.db.query("CREATE agent_source_identity SET public_id='src_hidden',episode_id='episode:hidden',withdrawal_revision=1",None).await.expect("withdraw");
    let facts = [FactId::from("fact:base")];
    let historical = store
        .relations_by_claim_ids_at(
            &["claim:base".into()],
            "2030-01-01T00:00:00Z",
            None,
            None,
            1,
        )
        .await
        .expect("snapshot");
    assert_eq!(historical.len(), 1);
    assert_eq!(historical[0].right_claim_id.as_ref(), "claim:open");
    let current = store
        .select_relations_for_facts(RelationsForFactsQuery { fact_ids: &facts })
        .await
        .expect("current");
    assert_eq!(current.len(), 1);
    assert_eq!(current[0].right_claim_id.as_ref(), "claim:open");
    let counts = store.count_active_relations().await.expect("counts");
    assert_eq!(counts.len(), 1);
    assert_eq!(counts[0].count, 1);
}

#[tokio::test]
async fn maps_supersession_direction_to_facts() {
    let store = embedded_claim_store().await;
    // The relation's left claim is the *newer* one, so a reader that derived
    // direction from the unordered storage columns would swap the pair.
    seed_claims(
        &store,
        vec![
            fact_claim("old", "fact:old", "ep:old"),
            fact_claim("new", "fact:new", "ep:new"),
        ],
    )
    .await;
    seed_relation(
        &store,
        &fact_relation(
            "sup",
            "new",
            "old",
            crate::models::claim::ClaimRelationOutcome::Supersession,
            Some("old"),
            Some("new"),
            None,
        ),
    )
    .await;

    let result = read_temporal_relations_for_facts(
        &store,
        vec![FactId::from("fact:old"), FactId::from("fact:new")],
    )
    .await;
    let relations = &result.relations;

    assert_eq!(relations.len(), 1, "exactly one relation expected");
    assert_eq!(
        relations[0].outcome,
        crate::models::claim::ClaimRelationOutcome::Supersession
    );
    assert_eq!(
        relations[0].predecessor_fact_id,
        Some(FactId::from("fact:old")),
        "predecessor is the fact whose claim lost"
    );
    assert_eq!(
        relations[0].successor_fact_id,
        Some(FactId::from("fact:new")),
        "successor is the fact whose claim replaced it"
    );
    assert!(relations[0].participants.iter().any(|participant| {
        participant.fact_id == FactId::from("fact:old")
            && participant.source_episode_id == EpisodeId::from("ep:old")
    }));
    assert!(relations[0].participants.iter().any(|participant| {
        participant.fact_id == FactId::from("fact:new")
            && participant.source_episode_id == EpisodeId::from("ep:new")
    }));
}

#[tokio::test]
async fn excludes_invalidated_relations() {
    let store = embedded_claim_store().await;
    seed_claims(
        &store,
        vec![
            fact_claim("old2", "fact:old2", "ep:old2"),
            fact_claim("new2", "fact:new2", "ep:new2"),
        ],
    )
    .await;
    seed_relation(
        &store,
        &fact_relation(
            "retracted",
            "old2",
            "new2",
            crate::models::claim::ClaimRelationOutcome::Supersession,
            Some("old2"),
            Some("new2"),
            Some(chrono::Utc::now()),
        ),
    )
    .await;

    let result = read_temporal_relations_for_facts(
        &store,
        vec![FactId::from("fact:old2"), FactId::from("fact:new2")],
    )
    .await;
    let relations = &result.relations;

    assert!(
        relations.is_empty(),
        "a relation whose t_invalid_ingested is set must not demote anything"
    );
}

// Distinct values for the same subject and applicable interval.
fn competing_claim(name: &str, value: i64) -> Claim {
    let mut claim = fact_claim(name, &format!("fact:{name}"), &format!("ep:{name}"));
    claim.subject_key = "entity:shared".into();
    claim.subject.subject_key = claim.subject_key.clone();
    claim.slot_fingerprint = "test:test:__none__:1:entity:shared".into();
    claim.value = crate::models::claim::ClaimValue::Integer(value);
    claim.valid_from = Some(chrono::DateTime::UNIX_EPOCH);
    claim
}

#[tokio::test]
async fn omits_direction_for_undirected_outcomes() {
    let store = embedded_claim_store().await;
    seed_claims(
        &store,
        vec![competing_claim("a", 1), competing_claim("b", 2)],
    )
    .await;
    seed_relation(
        &store,
        &fact_relation(
            "contra",
            "a",
            "b",
            crate::models::claim::ClaimRelationOutcome::Contradiction,
            Some("a"),
            Some("b"),
            None,
        ),
    )
    .await;

    let result = read_temporal_relations_for_facts(
        &store,
        vec![FactId::from("fact:a"), FactId::from("fact:b")],
    )
    .await;
    let relations = &result.relations;

    assert_eq!(relations.len(), 1, "the contradiction is still reported");
    assert_eq!(
        relations[0].outcome,
        crate::models::claim::ClaimRelationOutcome::Contradiction
    );
    assert_eq!(
        relations[0].predecessor_fact_id, None,
        "Contradiction has no winner, so no direction"
    );
    assert_eq!(relations[0].successor_fact_id, None);
}

#[tokio::test]
async fn ignores_relations_for_absent_facts() {
    let store = embedded_claim_store().await;
    seed_claims(
        &store,
        vec![
            fact_claim("c", "fact:c", "ep:c"),
            fact_claim("d", "fact:d", "ep:d"),
        ],
    )
    .await;
    seed_relation(
        &store,
        &fact_relation(
            "unrelated",
            "c",
            "d",
            crate::models::claim::ClaimRelationOutcome::Supersession,
            Some("c"),
            Some("d"),
            None,
        ),
    )
    .await;

    let result = read_temporal_relations_for_facts(&store, vec![FactId::from("fact:absent")]).await;
    let relations = &result.relations;

    assert!(
        relations.is_empty(),
        "a fact id the query does not drive must not produce a phantom entry"
    );
}

#[tokio::test]
async fn derived_claim_loses_support_at_all_read_boundaries_after_ancestor_withdrawal() {
    let store = embedded_claim_store().await;
    seed_claims(
        &store,
        vec![fact_claim("budget", "fact:copy", "episode:copy")],
    )
    .await;
    store.db.query("CREATE episode:origin SET episode_id='episode:origin', source_type='document', source_id='origin', content='source', t_ingested=time::now(), policy_tags=[];
            CREATE agent_source_identity SET public_id='src_origin',episode_id='episode:origin';
            CREATE agent_source_identity SET public_id='src_copy',episode_id='episode:copy';
            CREATE agent_source_dependency SET source_id='src_copy',target_source_id='src_origin'",None).await.expect("basis");
    let facts = [FactId::from("fact:copy")];
    let read = || store.select_claims_for_facts(ClaimsForFactsQuery { fact_ids: &facts });
    assert_eq!(read().await.expect("before").len(), 1);
    let cutoff = normalize_dt(chrono::DateTime::UNIX_EPOCH);
    let ids = ["claim:budget".into()];
    let snapshot = || {
        store.claims_by_ids_at(
            &ids,
            &cutoff,
            Some(crate::knowledge::api::ReadRevision::exact(1)),
            None,
            1,
        )
    };
    assert_eq!(snapshot().await.expect("prior").len(), 1);
    store.db.query("UPDATE agent_source_identity SET withdrawal_revision=2,withdrawal_reason='retired' WHERE public_id='src_origin'",None).await.expect("withdraw");
    assert!(read().await.expect("current").is_empty());
    assert!(snapshot().await.expect("audit cutoff").is_empty());
}

// Embedded integration fixture. A still-open fact cannot resurrect its
// corrected claim through the revision fallback used for succession.
#[tokio::test]
async fn correction_revision_preserves_sibling_and_preceding_snapshot() {
    let store = embedded_claim_store().await;
    let when = chrono::DateTime::UNIX_EPOCH;
    seed_fact(
        &store,
        &test_fact(
            "fact:report",
            "episode:report",
            "budget and location",
            when,
            &[],
        ),
    )
    .await;
    seed_claims(
        &store,
        vec![
            fact_claim("budget", "fact:report", "episode:report"),
            fact_claim("location", "fact:report", "episode:report"),
        ],
    )
    .await;
    store.db.query("UPDATE fact:report SET known_revision=1;
            UPDATE claim:budget SET corrected_by='src_fix', closed_revision=3, t_invalid_ingested=time::now()",None).await.expect("correction boundary");
    let facts = [FactId::from("fact:report")];
    let cutoff = normalize_dt(when);
    let before = store
        .claims_by_facts_at(
            &facts,
            &cutoff,
            Some(crate::knowledge::api::ReadRevision::exact(2)),
            None,
            10,
        )
        .await
        .expect("preceding snapshot");
    assert_eq!(before.len(), 2);
    let after = store
        .claims_by_facts_at(
            &facts,
            &cutoff,
            Some(crate::knowledge::api::ReadRevision::exact(3)),
            None,
            10,
        )
        .await
        .expect("corrected snapshot");
    assert_eq!(
        after
            .iter()
            .map(|c| c.claim_id.as_ref())
            .collect::<Vec<_>>(),
        ["claim:location"]
    );
    let addressed = store
        .claims_by_ids_at(
            &["claim:budget".into()],
            &cutoff,
            Some(crate::knowledge::api::ReadRevision::exact(3)),
            None,
            1,
        )
        .await
        .expect("addressed lookup");
    assert!(addressed.is_empty());
}

#[tokio::test]
async fn temporal_relation_reads_apply_relation_ingestion_cutoff() {
    use chrono::TimeZone;

    let store = embedded_claim_store().await;
    let ingested = chrono::Utc.with_ymd_and_hms(2026, 1, 10, 0, 0, 0).unwrap();
    let invalidated = chrono::Utc.with_ymd_and_hms(2026, 1, 20, 0, 0, 0).unwrap();
    let before_invalidation = chrono::Utc.with_ymd_and_hms(2026, 1, 15, 0, 0, 0).unwrap();
    let after_invalidation = chrono::Utc.with_ymd_and_hms(2026, 1, 25, 0, 0, 0).unwrap();

    let mut predecessor = fact_claim("historical-old", "fact:historical-old", "ep:old");
    predecessor.t_ingested = ingested;
    let mut successor = fact_claim("historical-new", "fact:historical-new", "ep:new");
    successor.t_ingested = ingested;
    seed_claims(&store, vec![predecessor, successor]).await;

    let mut relation = fact_relation(
        "historical",
        "historical-old",
        "historical-new",
        crate::models::claim::ClaimRelationOutcome::Supersession,
        Some("historical-old"),
        Some("historical-new"),
        Some(invalidated),
    );
    relation.t_ingested = ingested;
    relation.evaluated_at = ingested;
    seed_relation(&store, &relation).await;
    seed_fact(
        &store,
        &test_fact("fact:historical-old", "ep:old", "old fact", ingested, &[]),
    )
    .await;
    seed_fact(
        &store,
        &test_fact("fact:historical-new", "ep:new", "new fact", ingested, &[]),
    )
    .await;

    let before_ingestion = crate::knowledge::api::temporal_relations_from_store(
        &store,
        crate::knowledge::api::TemporalRelationsQuery {
            fact_ids: vec![FactId::from("fact:historical-old")],
            known_revision: None,
            cutoff: chrono::Utc.with_ymd_and_hms(2026, 1, 5, 0, 0, 0).unwrap(),
            policy_tags: None,
            counterpart_limit: 32,
            max_relation_depth: 1,
        },
    )
    .await
    .expect("pre-ingestion relation query succeeds");
    assert!(before_ingestion.relations.is_empty());
    assert!(before_ingestion.counterpart_facts.is_empty());

    let before = crate::knowledge::api::temporal_relations_from_store(
        &store,
        crate::knowledge::api::TemporalRelationsQuery {
            fact_ids: vec![FactId::from("fact:historical-old")],
            known_revision: None,
            cutoff: before_invalidation,
            policy_tags: None,
            counterpart_limit: 32,
            max_relation_depth: 1,
        },
    )
    .await
    .expect("historical relation query succeeds");
    assert_eq!(before.relations.len(), 1);
    assert_eq!(before.counterpart_facts.len(), 1);
    assert_eq!(
        before.relations[0].successor_fact_id,
        Some(FactId::from("fact:historical-new"))
    );

    let after = crate::knowledge::api::temporal_relations_from_store(
        &store,
        crate::knowledge::api::TemporalRelationsQuery {
            fact_ids: vec![FactId::from("fact:historical-old")],
            known_revision: None,
            cutoff: after_invalidation,
            policy_tags: None,
            counterpart_limit: 32,
            max_relation_depth: 1,
        },
    )
    .await
    .expect("current relation query succeeds");
    assert!(after.relations.is_empty());
    assert!(after.counterpart_facts.is_empty());
}

#[tokio::test]
async fn temporal_relation_reads_do_not_hydrate_policy_denied_counterparts() {
    use chrono::TimeZone;

    let store = embedded_claim_store().await;
    let cutoff = chrono::Utc.with_ymd_and_hms(2026, 2, 1, 0, 0, 0).unwrap();
    let mut predecessor = fact_claim("visible-old", "fact:visible-old", "ep:visible-old");
    predecessor.t_ingested = cutoff;
    let mut successor = fact_claim("private-new", "fact:private-new", "ep:private-new");
    successor.t_ingested = cutoff;
    successor.policy_tags = vec!["private".to_string()];
    let mut public_claim_private_fact = fact_claim(
        "public-claim-private-fact",
        "fact:private-fact",
        "ep:private-fact",
    );
    public_claim_private_fact.t_ingested = cutoff;
    seed_claims(
        &store,
        vec![predecessor, successor, public_claim_private_fact],
    )
    .await;

    seed_fact(
        &store,
        &test_fact(
            "fact:visible-old",
            "ep:visible-old",
            "visible source fact",
            cutoff,
            &[],
        ),
    )
    .await;
    seed_fact(
        &store,
        &test_fact(
            "fact:private-fact",
            "ep:private-fact",
            "private fact-level counterpart content",
            cutoff,
            &["private"],
        ),
    )
    .await;
    seed_fact(
        &store,
        &test_fact(
            "fact:private-new",
            "ep:private-new",
            "private counterpart content",
            cutoff,
            &["private"],
        ),
    )
    .await;
    let mut relation = fact_relation(
        "policy-filtered",
        "visible-old",
        "private-new",
        crate::models::claim::ClaimRelationOutcome::Supersession,
        Some("visible-old"),
        Some("private-new"),
        None,
    );
    relation.t_ingested = cutoff;
    relation.evaluated_at = cutoff;
    seed_relation(&store, &relation).await;
    let mut fact_denied_relation = fact_relation(
        "fact-policy-filtered",
        "visible-old",
        "public-claim-private-fact",
        crate::models::claim::ClaimRelationOutcome::Supersession,
        Some("visible-old"),
        Some("public-claim-private-fact"),
        None,
    );
    fact_denied_relation.t_ingested = cutoff;
    fact_denied_relation.evaluated_at = cutoff;
    seed_relation(&store, &fact_denied_relation).await;

    let result = crate::knowledge::api::temporal_relations_from_store(
        &store,
        crate::knowledge::api::TemporalRelationsQuery {
            fact_ids: vec![FactId::from("fact:visible-old")],
            known_revision: None,
            cutoff,
            policy_tags: Some(vec!["public".to_string()]),
            counterpart_limit: 32,
            max_relation_depth: 1,
        },
    )
    .await
    .expect("policy-filtered relation query succeeds");

    // A private successor cannot reveal its existence through a
    // one-sided supersession, an unresolved ID or a truncation flag.
    assert!(result.counterpart_facts.is_empty());
    assert!(result.relations.is_empty());
    assert!(result.unresolved_fact_ids.is_empty());
    assert!(!result.truncated);
}

#[tokio::test]
async fn temporal_relation_hydration_caps_counterparts_and_batches_database_reads() {
    use chrono::TimeZone;

    let (store, query_count) = embedded_counting_claim_store().await;
    let cutoff = chrono::Utc.with_ymd_and_hms(2026, 3, 1, 0, 0, 0).unwrap();
    let mut root = competing_claim("batch-root", 0);
    root.t_ingested = cutoff;
    let mut claims = vec![root];
    let mut relations = Vec::new();
    let mut facts = Vec::new();

    for index in 0..33 {
        let suffix = format!("{index:02}");
        let claim_id = format!("batch-counterpart-{suffix}");
        let fact_id = format!("fact:{claim_id}");
        let episode_id = format!("ep:{claim_id}");
        let mut claim = competing_claim(&claim_id, index + 1);
        claim.t_ingested = cutoff;
        claims.push(claim);

        let mut relation = fact_relation(
            &format!("batch-relation-{suffix}"),
            "batch-root",
            &claim_id,
            crate::models::claim::ClaimRelationOutcome::Contradiction,
            None,
            None,
            None,
        );
        relation.t_ingested = cutoff;
        relation.evaluated_at = cutoff;
        relations.push(relation);
        facts.push(test_fact(
            &fact_id,
            &episode_id,
            &format!("counterpart content {suffix}"),
            cutoff,
            &[],
        ));
    }

    seed_claims(&store, claims).await;
    for relation in &relations {
        seed_relation(&store, relation).await;
    }
    for fact in &facts {
        seed_fact(&store, fact).await;
    }
    query_count.store(0, Ordering::SeqCst);

    let result = crate::knowledge::api::temporal_relations_from_store(
        &store,
        crate::knowledge::api::TemporalRelationsQuery {
            fact_ids: vec![FactId::from("fact:batch-root")],
            known_revision: None,
            cutoff,
            policy_tags: None,
            counterpart_limit: 100,
            max_relation_depth: 1,
        },
    )
    .await
    .expect("batch relation read succeeds");

    assert_eq!(
        result.counterpart_facts.len(),
        crate::knowledge::api::TEMPORAL_RELATION_MAX_COUNTERPARTS
    );
    assert!(result.truncated, "overflow must be explicit");
    let statuses = crate::knowledge::api::temporal_evidence_status_by_fact(
        &result,
        &[FactId::from("fact:batch-root")],
    );
    assert_eq!(
        statuses["fact:batch-root"],
        crate::models::SnapshotEvidenceStatus::Conflicting,
        "a partial scan cannot erase an already verified contradiction"
    );
    assert_eq!(query_count.load(Ordering::SeqCst), 4);
}

#[tokio::test]
async fn temporal_relation_reader_withholds_rows_below_evidence_stage() {
    use chrono::TimeZone;

    let store = embedded_claim_store().await;
    let cutoff = chrono::Utc.with_ymd_and_hms(2026, 4, 1, 0, 0, 0).unwrap();
    let mut predecessor = fact_claim("stage-old", "fact:stage-old", "ep:stage-old");
    predecessor.t_ingested = cutoff;
    let mut successor = fact_claim("stage-new", "fact:stage-new", "ep:stage-new");
    successor.t_ingested = cutoff;
    seed_claims(&store, vec![predecessor, successor]).await;
    seed_fact(
        &store,
        &test_fact("fact:stage-old", "ep:stage-old", "old", cutoff, &[]),
    )
    .await;
    seed_fact(
        &store,
        &test_fact("fact:stage-new", "ep:stage-new", "new", cutoff, &[]),
    )
    .await;
    let mut relation = fact_relation(
        "stage-gated",
        "stage-old",
        "stage-new",
        crate::models::claim::ClaimRelationOutcome::Supersession,
        Some("stage-old"),
        Some("stage-new"),
        None,
    );
    relation.t_ingested = cutoff;
    relation.evaluated_at = cutoff;
    seed_relation(&store, &relation).await;

    let db = Arc::clone(&store.db.db);
    let shadow_reader =
        crate::knowledge::api::SurrealRelationReader::new(Arc::clone(&db), "org", false);
    let shadow = crate::knowledge::api::RelationReadPort::temporal_relations(
        &shadow_reader,
        crate::knowledge::api::TemporalRelationsQuery {
            fact_ids: vec![FactId::from("fact:stage-old")],
            known_revision: None,
            cutoff,
            policy_tags: None,
            counterpart_limit: 32,
            max_relation_depth: 1,
        },
    )
    .await
    .expect("shadow stage read succeeds");
    assert!(shadow.relations.is_empty());
    assert!(shadow.counterpart_facts.is_empty());

    let enabled_reader = crate::knowledge::api::SurrealRelationReader::new(db, "org", true);
    let enabled = crate::knowledge::api::RelationReadPort::temporal_relations(
        &enabled_reader,
        crate::knowledge::api::TemporalRelationsQuery {
            fact_ids: vec![FactId::from("fact:stage-old")],
            known_revision: None,
            cutoff,
            policy_tags: None,
            counterpart_limit: 32,
            max_relation_depth: 1,
        },
    )
    .await
    .expect("evidence stage read succeeds");
    assert_eq!(enabled.relations.len(), 1);
    assert_eq!(enabled.counterpart_facts.len(), 1);
}

#[tokio::test]
async fn temporal_relation_traversal_stops_at_four_hops() {
    use chrono::TimeZone;

    let (store, query_count) = embedded_counting_claim_store().await;
    let cutoff = chrono::Utc.with_ymd_and_hms(2026, 5, 1, 0, 0, 0).unwrap();
    let mut claims = Vec::new();
    let mut facts = Vec::new();
    let mut relations = Vec::new();
    for index in 0..6 {
        let name = format!("depth-{index}");
        let fact_id = format!("fact:{name}");
        let episode_id = format!("ep:{name}");
        let mut claim = competing_claim(&name, index);
        claim.t_ingested = cutoff;
        claims.push(claim);
        facts.push(test_fact(&fact_id, &episode_id, &name, cutoff, &[]));
    }
    for index in 0..5 {
        let mut relation = fact_relation(
            &format!("depth-edge-{index}"),
            &format!("depth-{index}"),
            &format!("depth-{}", index + 1),
            crate::models::claim::ClaimRelationOutcome::Contradiction,
            None,
            None,
            None,
        );
        relation.t_ingested = cutoff;
        relation.evaluated_at = cutoff;
        relations.push(relation);
    }

    seed_claims(&store, claims).await;
    for fact in &facts {
        seed_fact(&store, fact).await;
    }
    for relation in &relations {
        seed_relation(&store, relation).await;
    }
    query_count.store(0, Ordering::SeqCst);

    let result = crate::knowledge::api::temporal_relations_from_store(
        &store,
        crate::knowledge::api::TemporalRelationsQuery {
            fact_ids: vec![FactId::from("fact:depth-0")],
            known_revision: None,
            cutoff,
            policy_tags: None,
            counterpart_limit: 32,
            max_relation_depth: 12,
        },
    )
    .await
    .expect("bounded-depth relation read succeeds");

    assert_eq!(
        result.counterpart_facts.len(),
        crate::knowledge::api::TEMPORAL_RELATION_MAX_DEPTH
    );
    assert_eq!(
        result.relations.len(),
        crate::knowledge::api::TEMPORAL_RELATION_MAX_DEPTH
    );
    assert!(result.truncated);
    assert_eq!(
        query_count.load(Ordering::SeqCst),
        crate::knowledge::api::TEMPORAL_RELATION_MAX_DEPTH * 4
    );
}
