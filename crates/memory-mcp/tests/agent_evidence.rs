#[path = "common/observation.rs"]
mod observation;
use observation::store_observation;
mod common;

use memory_mcp::models::{
    AccessPayload, AssembleContextRequest, ContextAssemblyResult, SnapshotEvidenceStatus,
    TemporalContextQuery,
};
use memory_mcp::service::memory_container_shims::memory_capabilities_assemble_context::AssembleContextCapability;
use memory_mcp::storage::DbClient;

async fn audit(memory: &common::TestMemory, tags: Option<Vec<String>>) -> ContextAssemblyResult {
    AssembleContextCapability::assemble_context_temporal_from_service(
        &memory.service,
        AssembleContextRequest {
            query: "Atlas budget".into(),
            as_of: None,
            budget: 8,
            fact_types: vec![],
            view_mode: None,
            window_start: None,
            window_end: None,
            access: Some(AccessPayload {
                allowed_tags: tags,
                ..Default::default()
            }),
            compact: false,
        },
        TemporalContextQuery {
            valid_at: Some("2026-09-01T00:00:00Z".parse().expect("as of")),
            ..Default::default()
        },
    )
    .await
    .expect("snapshot")
}

async fn conflicting_budget() -> common::TestMemory {
    let mut memory = common::TestMemory::new(false).await;
    memory.service = common::exposing_claims(memory.service).expect("evidence");
    for (id, value) in [("base", 30), ("challenge", 55)] {
        common::ingest_lineage_episode(
            &memory.service,
            &memory.db_client,
            &format!("episode:{id}"),
            id,
            id,
            &format!("subject: Atlas; dimension: budget; value: {value}"),
            "2026-04-01T00:00:00Z".parse().expect("observed"),
        )
        .await;
    }
    memory
}

#[tokio::test]
async fn stale_contradiction_cannot_turn_a_plan_into_an_actual_result() {
    let memory = conflicting_budget().await;
    // Simulate an older relation projection which overlooked a qualifier.
    memory.db_client.query("UPDATE claim SET qualifiers = { status: 'planned' } WHERE source_episode_id = 'episode:challenge'",None,"org").await.expect("legacy projection");
    let result = audit(&memory, None).await;
    assert_eq!(result.items.len(), 2);
    assert!(result.items.iter().all(|i| i.evidence_status
        != Some(SnapshotEvidenceStatus::Conflicting)
        && i.reconciliation.is_none()));
}

#[tokio::test]
async fn explicit_empty_grants_exclude_private_counterevidence() {
    let memory = conflicting_budget().await;
    memory
        .db_client
        .query(
            "UPDATE fact SET policy_tags = ['private'] WHERE source_episode = 'episode:challenge'",
            None,
            "org",
        )
        .await
        .expect("restrict");
    let unrestricted = audit(&memory, None).await;
    assert!(
        unrestricted
            .items
            .iter()
            .any(|i| i.evidence_status == Some(SnapshotEvidenceStatus::Conflicting))
    );
    let granted = audit(&memory, Some(vec!["private".into()])).await;
    assert_eq!(granted, unrestricted);
    let public = audit(&memory, Some(vec!["public".into()])).await;
    assert_eq!(public.items.len(), 1);
    assert_eq!(
        public.items[0].evidence_status,
        Some(SnapshotEvidenceStatus::Current)
    );
    let untagged = audit(&memory, Some(vec![])).await;
    assert_eq!(untagged, public);
}

#[tokio::test]
async fn hidden_candidates_are_indistinguishable_from_absence_at_scan_limit() {
    let memory = common::TestMemory::new(false).await;
    common::seed_fact_at(
        &memory.service,
        "base",
        "Atlas budget 30",
        "2026-03-01T00:00:00Z".parse().expect("start"),
    )
    .await;
    let absent = audit(&memory, Some(vec![])).await;
    assert_eq!(absent.items.len(), 1);
    // Keep the head and all public evidence identical in the two fixtures.
    let revision = absent
        .metadata
        .as_ref()
        .expect("snapshot")
        .snapshot
        .known_revision;
    memory
        .db_client
        .query(
            "FOR $i IN 0..251 {
            CREATE type::record('fact', $i) CONTENT {
                fact_id: 'fact:' + <string>$i, fact_type: 'note', content: 'Atlas budget 55',
                quote: 'Atlas budget 55', source_episode: 'episode:restricted',
                t_valid: d'2026-04-01T00:00:00Z', t_ingested: d'2026-04-01T00:00:00Z',
                confidence: 0.9, entity_links: [], policy_tags: ['private'],
                provenance: { ingestion_method: 'manual' }, known_revision: $revision
            };
        };",
            Some(serde_json::json!({"revision":revision})),
            "org",
        )
        .await
        .expect("seed hidden facts");
    let hidden = audit(&memory, Some(vec![])).await;
    assert_eq!(hidden, absent);
}

#[tokio::test]
async fn hidden_episodes_do_not_displace_raw_evidence_or_signal_truncation() {
    let memory = common::TestMemory::new(false).await;
    store_observation(&memory.service, "Atlas budget 30")
        .await
        .expect("remember");
    let absent = audit(&memory, Some(vec![])).await;
    assert_eq!(absent.items.len(), 1);
    let revision = absent
        .metadata
        .as_ref()
        .expect("snapshot")
        .snapshot
        .known_revision;
    memory.db_client.query(
        "FOR $i IN 0..251 {
            CREATE type::record('episode', $i) CONTENT {
                episode_id: 'episode:' + <string>$i, source_type: 'observation', source_id: <string>$i,
                content: 'Atlas budget 55', t_ref: d'2026-04-01T00:00:00Z',
                t_ingested: d'2026-04-01T00:00:00Z', policy_tags: ['private'], known_revision: $revision
            };
        };",Some(serde_json::json!({"revision":revision})),"org").await.expect("seed hidden episodes");
    let hidden = audit(&memory, Some(vec![])).await;
    assert_eq!(hidden, absent);
}

mod support {
    use memory_mcp::knowledge::api::{Acquisition, Support, Witness, assess_support};
    use memory_mcp::models::{EpisodeId, FactId, TrustClass, claim::*};
    use std::collections::BTreeMap;

    fn assertion(id: &str, dimension: &str, value: i64) -> Claim {
        let schema_ref = ClaimSchemaRef::new(ClaimSchemaFamily::Attribute, 1);
        let key = ComparisonKey::new(
            schema_ref,
            BTreeMap::from([("dimension".into(), dimension.into())]),
        )
        .expect("key");
        let at = "2026-03-01T00:00:00Z".parse().expect("instant");
        build_claim(ClaimBuildInput {
            namespace: "org",
            source_fact_id: &FactId::from(format!("fact:{id}")),
            source_episode_id: &EpisodeId::from(format!("episode:{id}")),
            policy_tags: &[],
            extractor_fingerprint: &ExtractorFingerprint::compute(1, "test"),
            t_ingested: at,
            draft: ClaimDraft {
                schema_ref,
                subject: ClaimSlot {
                    identity_version: ClaimIdentityVersion::V2,
                    namespace: "org".into(),
                    scope: None,
                    project_identity: None,
                    access_policy_fingerprint: PolicyFingerprint::compute_v2(&[]),
                    schema_ref,
                    subject_key: "atlas".into(),
                    comparison_key_hash: ComparisonKeyHash::compute(&key),
                    qualifier_hash: QualifierHash::compute(&BTreeMap::new()),
                },
                comparison_key: key,
                qualifiers: BTreeMap::new(),
                value: ClaimValue::Integer(value),
                cardinality: ClaimCardinality::SingleValued,
                observed_at: at,
                valid_from: Some(at),
                valid_to: None,
                validity_source: ClaimValiditySource::Explicit,
                source_lineage: None,
                source_span: None,
            },
        })
        .expect("claim")
    }

    fn measured<'a>(claim: &'a Claim, event: &'a str, basis: &'a str) -> Witness<'a> {
        Witness {
            claim,
            trust: TrustClass::LifecycleEvidence,
            acquisition: Acquisition::Measurement { event, basis },
        }
    }

    #[test]
    fn identical_independent_measurements_corroborate() {
        let a = assertion("a", "deployment", 1);
        let b = assertion("b", "deployment", 1);
        let report = assess_support(
            &a,
            a.observed_at,
            &[measured(&a, "1", "x"), measured(&b, "2", "y")],
        );
        assert_eq!(report.support, Support::Corroborated);
        assert_eq!(report.grounds.len(), 2);
    }

    #[test]
    fn withdrawal_changes_only_the_assessment_whose_visible_basis_changed() {
        let a = assertion("a", "deployment", 1);
        let b = assertion("b", "deployment", 1);
        // Visibility is resolved by the store before the policy is called.
        // A prior audit still authorized for both observations has both inputs.
        let prior = [measured(&a, "1", "x"), measured(&b, "2", "y")];
        let current = assess_support(&a, a.observed_at, &prior[..1]);
        let audit = assess_support(&a, a.observed_at, &prior);
        assert_eq!(current.support, Support::Supported);
        assert_eq!(current.grounds, vec![a.claim_id.clone()]);
        assert_eq!(audit.support, Support::Corroborated);
        assert_eq!(audit.grounds.len(), 2);
    }

    #[test]
    fn different_events_quoting_one_probe_share_a_basis() {
        let a = assertion("a", "deployment", 1);
        let b = assertion("b", "deployment", 1);
        let report = assess_support(
            &a,
            a.observed_at,
            &[measured(&a, "1", "x"), measured(&b, "2", "x")],
        );
        assert_eq!(report.support, Support::Supported);
    }

    #[test]
    fn twenty_copies_retain_attribution_without_promoting_a_probe() {
        let a = assertion("a", "deployment", 1);
        let copies: Vec<_> = (0..20)
            .map(|id| assertion(&id.to_string(), "deployment", 1))
            .collect();
        let parents = [a.claim_id.clone()];
        let mut evidence = vec![measured(&a, "1", "x")];
        evidence.extend(copies.iter().map(|claim| Witness {
            claim,
            trust: TrustClass::LifecycleEvidence,
            acquisition: Acquisition::Derived(&parents),
        }));
        let report = assess_support(&a, a.observed_at, &evidence);
        assert_eq!(report.support, Support::Supported);
        assert_eq!(report.grounds.len(), 21);
        assert!(!report.partial);
    }

    #[test]
    fn conflict_outranks_ten_independent_measurements() {
        let probes: Vec<_> = (0..10)
            .map(|id| assertion(&id.to_string(), "deployment", 1))
            .collect();
        let other = assertion("other", "deployment", 2);
        let mut evidence: Vec<_> = probes
            .iter()
            .map(|p| measured(p, p.claim_id.as_ref(), p.source_episode_id.as_ref()))
            .collect();
        evidence.push(measured(&other, "challenge", "other"));
        let report = assess_support(&probes[0], other.observed_at, &evidence);
        assert_eq!(report.support, Support::Disputed);
        assert_eq!(report.grounds.len(), 10);
        assert_eq!(report.alternatives, vec![other.claim_id]);
    }

    #[test]
    fn decision_is_not_evidence_of_deployment() {
        let deployment = assertion("a", "deployment", 1);
        let plan = assertion("b", "decision", 1);
        let report = assess_support(&deployment, plan.observed_at, &[measured(&plan, "1", "x")]);
        assert_eq!(report.support, Support::Unverified);
        assert!(report.grounds.is_empty());
    }
    #[test]
    fn circular_summaries_do_not_establish_a_basis() {
        let a = assertion("a", "deployment", 1);
        let b = assertion("b", "deployment", 1);
        let report = assess_support(
            &a,
            a.observed_at,
            &[
                Witness {
                    claim: &a,
                    trust: TrustClass::LifecycleEvidence,
                    acquisition: Acquisition::Derived(std::slice::from_ref(&b.claim_id)),
                },
                Witness {
                    claim: &b,
                    trust: TrustClass::LifecycleEvidence,
                    acquisition: Acquisition::Derived(std::slice::from_ref(&a.claim_id)),
                },
            ],
        );
        assert!(report.partial);
        assert_eq!(report.support, Support::Unverified);
    }
    #[test]
    fn verified_personal_preference_is_sufficient() {
        let a = assertion("a", "preference", 1);
        let report = assess_support(
            &a,
            a.observed_at,
            &[Witness {
                claim: &a,
                trust: TrustClass::LifecycleEvidence,
                acquisition: Acquisition::Preference { actor: "atlas" },
            }],
        );
        assert_eq!(report.support, Support::Supported);
    }
    #[test]
    fn unknown_copy_does_not_promote_a_verified_source() {
        let a = assertion("a", "deployment", 1);
        let b = assertion("b", "deployment", 1);
        let report = assess_support(
            &a,
            a.observed_at,
            &[
                measured(&a, "1", "x"),
                Witness {
                    claim: &b,
                    trust: TrustClass::LifecycleEvidence,
                    acquisition: Acquisition::Unknown,
                },
            ],
        );
        assert_eq!(report.support, Support::Supported);
    }
    #[test]
    fn agent_declared_measurement_has_no_authority() {
        let a = assertion("a", "deployment", 1);
        let report = assess_support(
            &a,
            a.observed_at,
            &[Witness {
                trust: TrustClass::AgentInference,
                ..measured(&a, "1", "x")
            }],
        );
        assert_eq!(report.support, Support::Unverified);
    }
    #[test]
    fn incompatible_units_neither_support_nor_dispute() {
        let quantity = |id: &str, unit: &str| {
            let mut c = assertion(id, "capacity", 1);
            c.value = ClaimValue::Quantity {
                value: CanonicalDecimal::parse("1").expect("quantity"),
                unit: CanonicalUnit {
                    family: unit.into(),
                    symbol: unit.into(),
                },
            };
            c
        };
        let a = quantity("a", "kg");
        let b = quantity("b", "s");
        let report = assess_support(
            &a,
            a.observed_at,
            &[measured(&a, "1", "x"), measured(&b, "2", "y")],
        );
        assert_eq!(report.grounds, vec![a.claim_id]);
        assert!(report.alternatives.is_empty());
    }
    #[test]
    fn revoked_basis_cannot_survive_through_a_summary() {
        let a = assertion("a", "deployment", 1);
        let b = assertion("b", "deployment", 1);
        let report = assess_support(
            &b,
            b.observed_at,
            &[Witness {
                claim: &b,
                trust: TrustClass::LifecycleEvidence,
                acquisition: Acquisition::Derived(&[a.claim_id]),
            }],
        );
        assert!(report.partial);
        assert_eq!(report.support, Support::Unverified);
    }
    #[test]
    fn unresolved_derivation_cannot_manufacture_a_conflict() {
        let a = assertion("a", "deployment", 1);
        let b = assertion("b", "deployment", 2);
        let report = assess_support(
            &a,
            a.observed_at,
            &[
                measured(&a, "1", "x"),
                Witness {
                    claim: &b,
                    trust: TrustClass::LifecycleEvidence,
                    acquisition: Acquisition::Derived(&[]),
                },
            ],
        );
        assert_eq!(report.support, Support::Supported);
        assert!(report.partial);
    }
    #[test]
    fn measurement_cannot_establish_a_personal_preference() {
        let a = assertion("a", "preference", 1);
        let report = assess_support(&a, a.observed_at, &[measured(&a, "1", "x")]);
        assert_eq!(report.support, Support::Unverified);
    }
    #[test]
    fn one_acquisition_cannot_be_split_to_invent_independence() {
        let a = assertion("a", "deployment", 1);
        let b = assertion("b", "deployment", 1);
        let report = assess_support(
            &a,
            a.observed_at,
            &[measured(&a, "same", "x"), measured(&b, "same", "y")],
        );
        assert_eq!(report.support, Support::Supported);
    }
    #[test]
    fn contradictory_summary_is_not_a_second_observation() {
        let a = assertion("a", "deployment", 1);
        let b = assertion("b", "deployment", 2);
        let report = assess_support(
            &a,
            a.observed_at,
            &[
                measured(&a, "1", "x"),
                Witness {
                    claim: &b,
                    trust: TrustClass::LifecycleEvidence,
                    acquisition: Acquisition::Derived(std::slice::from_ref(&a.claim_id)),
                },
            ],
        );
        assert_eq!(report.support, Support::Supported);
        assert!(report.partial);
    }
}

struct Local;
#[async_trait::async_trait]
impl memory_mcp::memory::api::RememberAuthority for Local {
    fn reference_tags(&self) -> Option<&[String]> {
        Some(&[])
    }
    fn owner(&self) -> &str {
        "local"
    }
    async fn authorize(&self) -> Result<(), memory_mcp::MemoryError> {
        Ok(())
    }
}

#[tokio::test]
async fn procedure_recall_preserves_failure_beside_success_and_separates_interpretation() {
    use memory_mcp::memory::api::{
        PolicyTagVisibility, RememberBatch, RememberItem, remember_batch,
    };
    use memory_mcp::memory::episode_store::AgentItemOutcome::Stored;
    use memory_mcp::storage::EpisodeStoreClient;
    let memory = common::TestMemory::new(false).await;
    let failure = "Atlas staging rebuild failed while the writer was active.";
    let success = "Atlas staging rebuild succeeded after the writer stopped.";
    let command = RememberBatch {
        items: vec![
            RememberItem {
                origin: Some("tool_observation".into()),
                source_ref: Some("run-01".into()),
                interpretation: Some("Maybe a lock race.".into()),
                ..failure.into()
            },
            success.into(),
        ],
        idempotency_key: None,
    };
    let receipts = remember_batch(&memory.service, &Local, &command)
        .await
        .expect("save");
    let [Stored(first), Stored(second)] = receipts.as_slice() else {
        panic!("receipts {receipts:?}")
    };
    let store = EpisodeStoreClient::new(memory.db_client, "org");
    let view = store
        .observation_snapshot(TemporalContextQuery::default())
        .await
        .expect("snapshot");
    let access = PolicyTagVisibility::new(vec![]);
    let result = view
        .search_sources(&access, "Atlas staging rebuild", 2)
        .await
        .expect("recall");
    let [new, old] = result.selection.items.as_slice() else {
        panic!("both outcomes required")
    };
    assert_eq!((&new.source_id, new.content.as_str()), (second, success));
    assert_eq!((&old.source_id, old.content.as_str()), (first, failure));
    assert_eq!(
        old.attribution.interpretation.as_deref(),
        Some("Maybe a lock race.")
    );
    assert_eq!(
        old.attribution.declared_origin.as_deref(),
        Some("tool_observation")
    );
    assert_eq!(old.attribution.source_ref.as_deref(), Some("run-01"));
    assert_eq!(new.attribution.interpretation, None);
    let addressed = view
        .read_sources(&access, std::slice::from_ref(first))
        .await
        .expect("addressed");
    use memory_mcp::memory::api::RecallDetail::{Brief, Full, Standard};
    let rendered = addressed.render(Brief);
    let excerpt = rendered.items[0].as_ref().expect("failure");
    assert_eq!(excerpt.content, failure);
    assert_eq!(excerpt.attribution, &old.attribution);
    assert_eq!(
        result.render(Standard).items[1]
            .as_ref()
            .expect("standard")
            .content,
        failure
    );
    assert_eq!(
        result.render(Full).items[1].as_ref().expect("full").content,
        failure
    );
    assert_eq!(addressed.selection[0].as_ref(), Some(old));
}

#[tokio::test]
async fn newer_derivation_cannot_displace_primary_observation_and_keeps_its_reference() {
    use memory_mcp::memory::api::{
        PolicyTagVisibility, RememberBatch, RememberItem, remember_batch,
    };
    use memory_mcp::memory::episode_store::AgentItemOutcome::Stored;
    use memory_mcp::storage::EpisodeStoreClient;
    let memory = common::TestMemory::new(false).await;
    let primary = store_observation(&memory.service, "Atlas deployment probe returned v2")
        .await
        .expect("primary")
        .source_id;
    let command = RememberBatch {
        items: vec![RememberItem {
            based_on: Some(vec![primary.clone()]),
            .."Atlas deployment report based on probe v2".into()
        }],
        idempotency_key: None,
    };
    let receipts = remember_batch(&memory.service, &Local, &command)
        .await
        .expect("save");
    let [Stored(derived)] = receipts.as_slice() else {
        panic!("receipts {receipts:?}")
    };
    let store = EpisodeStoreClient::new(memory.db_client, "org");
    let view = store
        .observation_snapshot(TemporalContextQuery::default())
        .await
        .expect("snapshot");
    let access = PolicyTagVisibility::new(vec![]);
    let top = view
        .search_sources(&access, "Atlas deployment", 1)
        .await
        .expect("top");
    assert_eq!(top.selection.items[0].source_id, primary);
    let all = view
        .search_sources(&access, "Atlas deployment", 2)
        .await
        .expect("all");
    assert_eq!(all.selection.items[1].attribution.based_on, vec![primary]);
    let addressed = view
        .read_sources(&access, std::slice::from_ref(derived))
        .await
        .expect("addressed");
    assert_eq!(
        addressed.selection[0].as_ref(),
        Some(&all.selection.items[1])
    );
}

async fn projected_observations(derived: bool) -> common::TestMemory {
    let mut memory = common::TestMemory::new(false).await;
    memory.service = common::exposing_claims(memory.service).expect("enable evidence");
    let atlas = common::resolve_entity(&memory.service, "project", "Atlas")
        .await
        .expect("Atlas");
    let mut previous = None;
    for value in [30, 55] {
        let content = format!("subject: Atlas; dimension: budget; value: {value}");
        let source_id = if let Some(parent) = previous.take() {
            use memory_mcp::memory::api::{RememberBatch, RememberItem, remember_batch};
            use memory_mcp::memory::episode_store::AgentItemOutcome::Stored;
            let receipts = remember_batch(
                &memory.service,
                &Local,
                &RememberBatch {
                    items: vec![RememberItem {
                        based_on: Some(vec![parent]),
                        ..content.as_str().into()
                    }],
                    idempotency_key: None,
                },
            )
            .await
            .expect("derive");
            let [Stored(id)] = receipts.as_slice() else {
                panic!("missing report")
            };
            id.clone()
        } else {
            store_observation(&memory.service, &content)
                .await
                .expect("store")
                .source_id
        };
        previous = derived.then(|| source_id.clone());
        let ids = memory
            .db_client
            .query(
                "SELECT VALUE episode_id FROM agent_source_identity WHERE public_id=$id",
                Some(serde_json::json!({"id":source_id})),
                "org",
            )
            .await
            .expect("lookup");
        let episode = ids[0].as_str().expect("episode");
        memory
            .service
            .add_fact(
                "attribute",
                &content,
                &content,
                episode,
                "2026-03-01T00:00:00Z".parse().expect("observed"),
                1.0,
                vec![atlas.clone()],
                vec![],
                memory_mcp::models::Provenance::agent_observation(episode),
            )
            .await
            .expect("project");
    }
    memory
}

#[tokio::test]
async fn oversized_conflicting_quotes_leave_room_for_the_selected_source() {
    use memory_mcp::memory::api::{
        PolicyTagVisibility, RecallDetail, RecallPages, SourceLimitation,
    };
    use memory_mcp::storage::EpisodeStoreClient;
    let memory = projected_observations(false).await;
    let body = "Atlas budget ".to_owned() + &"\"".repeat(9000);
    memory
        .db_client
        .query(
            "UPDATE episode SET content=$text; UPDATE fact SET quote=$text",
            Some(serde_json::json!({"text":body})),
            "org",
        )
        .await
        .unwrap();
    let ids = memory
        .db_client
        .query(
            "SELECT VALUE public_id FROM agent_source_identity LIMIT 1",
            None,
            "org",
        )
        .await
        .unwrap();
    let pages = RecallPages::new(EpisodeStoreClient::from(&memory.service));
    let page = pages
        .addressed(
            "local",
            &PolicyTagVisibility::new(vec![]),
            &[ids[0].as_str().unwrap().to_owned()],
            RecallDetail::Full,
        )
        .await
        .unwrap();
    assert!(
        page.read.selection[0]
            .as_ref()
            .is_some_and(|s| !s.content.is_empty())
    );
    let [pair] = page.read.conflicts.as_slice() else {
        panic!("missing dispute")
    };
    assert!(pair.iter().all(|side| {
        side.quote
            .as_ref()
            .is_some_and(|q| !q.is_empty() && body.starts_with(q))
    }));
    assert!(
        page.read
            .limitations
            .contains(&SourceLimitation::IncompleteCitation)
    );
    assert!(page.cursor.is_some());
}

#[tokio::test]
async fn migrated_conflict_retains_both_quotes_only_while_authorized() {
    use memory_mcp::memory::api::{PolicyTagVisibility, RecallDetail, RecallPages};
    use memory_mcp::storage::EpisodeStoreClient;
    let memory = projected_observations(false).await;
    memory.db_client.query("UPDATE episode SET known_revision=NONE; UPDATE fact SET known_revision=NONE; UPDATE claim SET known_revision=NONE; UPDATE claim_relation SET known_revision=NONE;",None,"org").await.unwrap();
    let pages = RecallPages::new(EpisodeStoreClient::from(&memory.service));
    let access = PolicyTagVisibility::new(vec![]);
    let found = pages
        .search("local", &access, "Atlas budget", RecallDetail::Brief, None)
        .await
        .unwrap();
    let [pair] = found.read.conflicts.as_slice() else {
        panic!("missing conflict")
    };
    assert!(pair[0].quote.is_some() && pair[1].quote.is_some());
    memory
        .db_client
        .query("UPDATE fact SET policy_tags=['restricted']", None, "org")
        .await
        .unwrap();
    let next = pages
        .search(
            "local",
            &access,
            "Atlas budget",
            RecallDetail::Brief,
            Some(&found.snapshot),
        )
        .await
        .unwrap();
    assert!(next.read.conflicts.is_empty());
}

#[tokio::test]
async fn one_source_budget_preserves_both_conflict_quotes_and_public_references() {
    use memory_mcp::memory::api::PolicyTagVisibility;
    use memory_mcp::storage::EpisodeStoreClient;
    let memory = projected_observations(false).await;
    memory.db_client.query("UPDATE episode SET agent_interpretation = 'subject: Atlas; dimension: budget; value: 55'",None,"org").await.unwrap();
    let store = EpisodeStoreClient::from(&memory.service);
    let view = store
        .observation_snapshot(TemporalContextQuery::default())
        .await
        .expect("pin");
    let access = PolicyTagVisibility::new(vec![]);
    let page = view
        .search_sources(&access, "Atlas budget", 1)
        .await
        .expect("query");
    assert_eq!(page.selection.items.len(), 1);
    let [pair] = page.conflicts.as_slice() else {
        panic!("missing conflict: {page:?}")
    };
    assert_ne!(pair[0].source_id, pair[1].source_id);
    assert_ne!(pair[0].quote, pair[1].quote);
    assert!(
        pair.iter()
            .all(|side| side.claim_id.starts_with("claim_") && side.source_id.starts_with("src_"))
    );
    use memory_mcp::memory::api::RecallDetail::{Brief, Full, Standard};
    assert_eq!(page.render(Brief).conflicts, page.conflicts);
    assert_eq!(page.render(Standard).conflicts, page.conflicts);
    assert_eq!(page.render(Full).conflicts, page.conflicts);
    let ids = pair.clone().map(|side| side.source_id);
    let addressed = view.read_sources(&access, &ids).await.expect("ids");
    let status_for = |value: &str| {
        let item = addressed
            .selection
            .iter()
            .flatten()
            .find(|item| item.content.ends_with(value))
            .unwrap();
        serde_json::json!(item.attribution)["interpretation_status"].clone()
    };
    assert_eq!(status_for("30"), "conflicts_with_source");
    assert_eq!(status_for("55"), "verbatim");
    assert_eq!(addressed.conflicts, page.conflicts);
    assert_eq!(
        addressed.selection[0].as_ref().expect("first").content,
        pair[0].quote.as_deref().expect("verified")
    );
    assert_eq!(
        addressed.selection[1].as_ref().expect("second").content,
        pair[1].quote.as_deref().expect("verified")
    );
}

#[tokio::test]
async fn conflict_citations_recheck_fact_permissions_on_pinned_reads() {
    use memory_mcp::memory::api::PolicyTagVisibility;
    use memory_mcp::storage::EpisodeStoreClient;
    let memory = projected_observations(false).await;
    let store = EpisodeStoreClient::from(&memory.service);
    let view = store
        .observation_snapshot(TemporalContextQuery::default())
        .await
        .expect("pin");
    let access = PolicyTagVisibility::new(vec![]);
    let page = view
        .search_sources(&access, "Atlas budget", 1)
        .await
        .expect("query");
    let [pair] = page.conflicts.as_slice() else {
        panic!("missing conflict")
    };
    memory
        .db_client
        .query(
            "UPDATE fact SET policy_tags=['private'] WHERE quote=$text",
            Some(serde_json::json!({"text":pair[1].quote})),
            "org",
        )
        .await
        .expect("restrict");
    let addressed = view
        .read_sources(&access, std::slice::from_ref(&pair[0].source_id))
        .await
        .expect("read");
    assert!(addressed.conflicts.is_empty());
    assert!(addressed.selection[0].is_some());
}

#[tokio::test]
async fn unverifiable_conflict_quote_retains_public_references_with_partial_coverage() {
    use memory_mcp::memory::api::{PolicyTagVisibility, SourceLimitation};
    use memory_mcp::storage::EpisodeStoreClient;
    let memory = projected_observations(false).await;
    memory
        .db_client
        .query(
            "UPDATE fact SET quote='unverified' WHERE string::ends_with(quote,'55')",
            None,
            "org",
        )
        .await
        .expect("bad quote");
    let store = EpisodeStoreClient::from(&memory.service);
    let view = store
        .observation_snapshot(TemporalContextQuery::default())
        .await
        .expect("pin");
    let page = view
        .search_sources(&PolicyTagVisibility::new(vec![]), "Atlas budget", 1)
        .await
        .expect("query");
    let [pair] = page.conflicts.as_slice() else {
        panic!("lost conflict")
    };
    assert_eq!(pair.iter().filter(|side| side.quote.is_none()).count(), 1);
    assert!(
        page.limitations
            .contains(&SourceLimitation::IncompleteCitation)
    );
}

#[tokio::test]
async fn derived_claim_cannot_manufacture_a_conflict_with_its_own_basis() {
    use memory_mcp::memory::api::PolicyTagVisibility;
    use memory_mcp::storage::EpisodeStoreClient;
    let memory = projected_observations(true).await;
    let store = EpisodeStoreClient::from(&memory.service);
    let view = store
        .observation_snapshot(TemporalContextQuery::default())
        .await
        .expect("pin");
    let page = view
        .search_sources(&PolicyTagVisibility::new(vec![]), "Atlas budget", 2)
        .await
        .expect("query");
    assert_eq!(page.selection.items.len(), 2);
    assert!(page.conflicts.is_empty());
    assert!(
        page.limitations
            .contains(&memory_mcp::memory::api::SourceLimitation::UnverifiedBasis)
    );
}

#[tokio::test]
async fn source_detail_bounds_verbatim_text_and_reports_scalar_continuation() {
    use memory_mcp::memory::api::{PolicyTagVisibility, RecallDetail::*, SourceLimitation};
    use memory_mcp::storage::EpisodeStoreClient;
    let memory = common::TestMemory::new(false).await;
    let text = "🔍ёж".repeat(500);
    let source = store_observation(&memory.service, &text)
        .await
        .expect("store");
    let store = EpisodeStoreClient::from(&memory.service);
    let view = store
        .observation_snapshot(TemporalContextQuery::default())
        .await
        .expect("pin");
    let read = view
        .read_sources(&PolicyTagVisibility::new(vec![]), &[source.source_id])
        .await
        .expect("read");
    let brief = read.render(Brief);
    let standard = read.render(Standard);
    let full = read.render(Full);
    let first = brief.items[0].as_ref().expect("brief");
    let second = standard.items[0].as_ref().expect("standard");
    let third = full.items[0].as_ref().expect("full");
    assert!(text.starts_with(first.content));
    assert!(text.starts_with(second.content));
    assert!(
        first.content.len() < second.content.len() && second.content.len() < third.content.len()
    );
    assert_eq!(first.next_offset, Some(first.content.chars().count()));
    assert_eq!(second.next_offset, Some(second.content.chars().count()));
    assert!(brief.limitations.contains(&SourceLimitation::Truncated));
    assert_eq!(third.content, text);
    assert_eq!(third.next_offset, None);
    assert!(!full.limitations.contains(&SourceLimitation::Truncated));
}

#[tokio::test]
async fn full_detail_accounts_for_json_escape_expansion_before_cutting_a_source() {
    use memory_mcp::memory::api::{PolicyTagVisibility, RecallDetail};
    use memory_mcp::storage::EpisodeStoreClient;
    let memory = common::TestMemory::new(false).await;
    let text = "a\u{1f}".repeat(4000);
    let source = store_observation(&memory.service, &text)
        .await
        .expect("store");
    let store = EpisodeStoreClient::from(&memory.service);
    let view = store
        .observation_snapshot(TemporalContextQuery::default())
        .await
        .expect("pin");
    let read = view
        .read_sources(&PolicyTagVisibility::new(vec![]), &[source.source_id])
        .await
        .expect("read");
    let full = read.render(RecallDetail::Full);
    let item = full.items[0].as_ref().expect("excerpt");
    let end = item.next_offset.expect("escape budget");
    assert_eq!(item.content, text.chars().take(end).collect::<String>());
    assert!(serde_json::to_vec(item.content).expect("json").len() - 2 <= 20 * 1024);
    assert!(
        serde_json::to_vec(&text.chars().take(end + 1).collect::<String>())
            .expect("json")
            .len()
            - 2
            > 20 * 1024
    );
}
