use super::*;

#[test]
fn assertion_identity_survives_reprojection_with_another_extractor() {
    let original = fact_claim("one", "fact:one", "episode:one");
    let mut rebuilt = original.clone();
    rebuilt.claim_id = crate::models::ClaimId::from_raw("claim:rebuilt".to_string());
    rebuilt.extractor_fingerprint =
        crate::models::claim::ExtractorFingerprint::compute(2, "new-extractor");
    rebuilt.derivation.extractor_fingerprint = rebuilt.extractor_fingerprint.clone();
    rebuilt.t_ingested += chrono::Duration::seconds(1);

    assert_eq!(
        stable_assertion_key(&original).unwrap(),
        stable_assertion_key(&rebuilt).unwrap()
    );
}

#[test]
fn assertion_identity_v1_encoding_remains_compatible() {
    let mut claim = fact_claim("one", "fact:one", "episode:one");
    claim.observed_at = chrono::DateTime::parse_from_rfc3339("2026-01-01T00:00:00Z")
        .expect("fixed time")
        .to_utc();
    assert_eq!(
        stable_assertion_key(&claim).unwrap(),
        "v1:a8a231893db3d113f1b7b4f208cd0548de96ce1c3fcbd644dfcaa80eb7301905"
    );
}

#[test]
fn assertion_identity_does_not_merge_different_subjects_from_one_fact() {
    let original = fact_claim("one", "fact:one", "episode:one");
    let mut other = original.clone();
    other.subject_key = "entity:other".to_string();

    assert_ne!(
        stable_assertion_key(&original).unwrap(),
        stable_assertion_key(&other).unwrap()
    );
}

// Integration: this exercises the actual claim writer and isolated SurrealDB.
// Embedded integration. Project the same budget with a different extractor
// and a different fact id after withdrawal, retaining the original episode.
#[tokio::test]
async fn withdrawn_budget_stays_hidden_across_rebuild_without_erasing_location_or_witness() {
    use crate::memory::api::{RetractOutcome, WithdrawalStore};
    let db = Arc::new(
        crate::storage::SurrealDbClient::connect_in_memory("withdrawal", "org", "error")
            .await
            .expect("open"),
    );
    db.apply_migrations("org").await.expect("migrate");
    let store = SurrealClaimStore::new(db.clone(), "org");
    let episodes = crate::storage::EpisodeStoreClient::new(db, "org");
    store.db.query("CREATE episode:report SET episode_id='episode:report', source_type='document', source_id='report', content='budget and location', t_ingested=time::now(), policy_tags=[]",None).await.expect("episode");
    seed_fact(
        &store,
        &test_fact(
            "fact:report",
            "episode:report",
            "budget and location",
            chrono::DateTime::UNIX_EPOCH,
            &[],
        ),
    )
    .await;
    let budget = fact_claim("budget", "fact:report", "episode:report");
    seed_claims(&store, vec![budget.clone()]).await;
    let ids = store
        .db
        .query("SELECT VALUE public_id FROM agent_assertion_identity", None)
        .await
        .expect("public id");
    let public = ids[0].as_str().expect("public id");
    let mut witness = budget.clone();
    witness.claim_id = crate::models::ClaimId::from_raw("claim:witness".into());
    witness.source_fact_id = FactId::from("fact:witness");
    witness.derivation.source_fact_id = witness.source_fact_id.clone();
    witness.source_episode_id = EpisodeId::from("episode:witness");
    witness.derivation.source_episode_id = witness.source_episode_id.clone();
    seed_claims(
        &store,
        vec![
            fact_claim("location", "fact:report", "episode:report"),
            witness,
        ],
    )
    .await;
    // A worker has already computed both projections from the old input.
    let mut rebuilt = budget.clone();
    rebuilt.claim_id = crate::models::ClaimId::from_raw("claim:rebuilt".into());
    rebuilt.extractor_fingerprint =
        crate::models::claim::ExtractorFingerprint::compute(2, "rebuild");
    rebuilt.derivation.extractor_fingerprint = rebuilt.extractor_fingerprint.clone();
    let mut split = rebuilt.clone();
    split.claim_id = crate::models::ClaimId::from_raw("claim:split".into());
    split.source_fact_id = FactId::from("fact:split");
    split.derivation.source_fact_id = split.source_fact_id.clone();
    assert_eq!(
        episodes
            .withdraw(public, "wrong amount", &[])
            .await
            .expect("withdraw"),
        RetractOutcome::Retracted
    );
    // The extractor changed how it identifies the same subject. A new
    // slot alone cannot authorize an ambiguous rematch after withdrawal.
    let mut renamed = rebuilt.clone();
    renamed.claim_id = crate::models::ClaimId::from_raw("claim:renamed".into());
    renamed.subject_key = "entity:budget-v2".into();
    renamed.subject.subject_key = renamed.subject_key.clone();
    renamed.slot_fingerprint = "test:renamed".into();
    seed_claims(&store, vec![rebuilt, split, renamed]).await;
    let audit = store.db.query(
            "SELECT VALUE claim_id FROM claim WHERE claim_id IN ['claim:budget','claim:rebuilt','claim:renamed','claim:split'] ORDER BY claim_id",
            None,
        ).await.expect("audit");
    assert_eq!(
        audit,
        serde_json::json!([
            "claim:budget",
            "claim:rebuilt",
            "claim:renamed",
            "claim:split"
        ])
    );
    let facts = [
        FactId::from("fact:report"),
        FactId::from("fact:witness"),
        FactId::from("fact:split"),
    ];
    let visible = store
        .select_claims_for_facts(ClaimsForFactsQuery { fact_ids: &facts })
        .await
        .expect("active");
    let mut ids = visible
        .iter()
        .map(|c| c.claim_id.as_ref())
        .collect::<Vec<_>>();
    ids.sort();
    assert_eq!(ids, ["claim:location", "claim:witness"]);
    let past = store
        .claims_by_facts_at(
            &facts,
            "2030-01-01T00:00:00Z",
            Some(crate::knowledge::api::ReadRevision::exact(1)),
            None,
            10,
        )
        .await
        .expect("snapshot");
    assert!(
        past.is_empty(),
        "old snapshot must enforce the current withdrawal"
    );
    assert_eq!(
        episodes
            .withdraw(public, "retry", &[])
            .await
            .expect("replay"),
        RetractOutcome::AlreadyRetracted
    );
}

#[tokio::test]
async fn rebuilt_claims_keep_one_public_identity_and_both_projection_links() {
    let store = embedded_claim_store().await;
    let original = fact_claim("one", "fact:one", "episode:one");
    let mut rebuilt = original.clone();
    rebuilt.claim_id = crate::models::ClaimId::from_raw("claim:rebuilt".to_string());
    rebuilt.extractor_fingerprint =
        crate::models::claim::ExtractorFingerprint::compute(2, "new-extractor");
    rebuilt.derivation.extractor_fingerprint = rebuilt.extractor_fingerprint.clone();
    rebuilt.t_ingested += chrono::Duration::seconds(1);

    seed_claims(&store, vec![original, rebuilt]).await;

    let identities = store
        .db
        .query("SELECT public_id FROM agent_assertion_identity", None)
        .await
        .expect("identities");
    let links = store
        .db
        .query(
            "SELECT claim_id, public_id FROM agent_assertion_projection ORDER BY claim_id",
            None,
        )
        .await
        .expect("projection links");
    let identities = identities.as_array().expect("identity rows");
    let links = links.as_array().expect("projection rows");
    assert_eq!(identities.len(), 1);
    assert_eq!(links.len(), 2);
    let public_id = identities[0]["public_id"].as_str().expect("public id");
    assert!(public_id.starts_with("claim_"));
    assert!(!public_id.contains(':'));
    assert_eq!(links[0]["public_id"], identities[0]["public_id"]);
    assert_eq!(links[1]["public_id"], identities[0]["public_id"]);
    assert_ne!(links[0]["claim_id"], links[1]["claim_id"]);
}

// Integration: the projection and its public identity persist across a SurrealKV reopen.
#[tokio::test]
async fn rebuilt_claim_keeps_public_identity_after_surreal_kv_restart() {
    async fn open(path: &std::path::Path) -> Arc<crate::storage::SurrealDbClient> {
        let raw = surrealdb::Surreal::new::<surrealdb::engine::local::SurrealKv>(
            path.to_string_lossy().to_string(),
        )
        .await
        .expect("open isolated SurrealKV");
        raw.use_ns("org")
            .use_db("memory")
            .await
            .expect("bind database");
        let db = Arc::new(crate::storage::SurrealDbClient::from_prebound(
            raw, "org", "error",
        ));
        db.apply_migrations("org").await.expect("apply migrations");
        db
    }

    let directory = tempfile::tempdir().expect("temporary database");
    let db = open(directory.path()).await;
    let store = SurrealClaimStore::new(db.clone(), "org");
    let original = fact_claim("one", "fact:one", "episode:one");
    seed_claims(&store, vec![original.clone()]).await;
    let identity_before = store
        .db
        .query("SELECT VALUE public_id FROM agent_assertion_identity", None)
        .await
        .expect("read original identity");
    assert_eq!(identity_before.as_array().expect("identity rows").len(), 1);
    drop(store);
    db.shutdown().await.expect("close first database");
    drop(db);

    let db = open(directory.path()).await;
    let store = SurrealClaimStore::new(db.clone(), "org");
    let mut rebuilt = original;
    rebuilt.claim_id = crate::models::ClaimId::from_raw("claim:rebuilt".to_string());
    rebuilt.extractor_fingerprint =
        crate::models::claim::ExtractorFingerprint::compute(2, "new-extractor");
    rebuilt.derivation.extractor_fingerprint = rebuilt.extractor_fingerprint.clone();
    seed_claims(&store, vec![rebuilt]).await;
    let identity_after = store
        .db
        .query("SELECT VALUE public_id FROM agent_assertion_identity", None)
        .await
        .expect("read identity after restart");
    let links = store
        .db
        .query(
            "SELECT public_id FROM agent_assertion_projection ORDER BY claim_id",
            None,
        )
        .await
        .expect("read projection links after restart");
    assert_eq!(identity_after, identity_before);
    let links = links.as_array().expect("projection rows");
    assert_eq!(links.len(), 2);
    assert_eq!(links[0]["public_id"], identity_before[0]);
    assert_eq!(links[1]["public_id"], identity_before[0]);
    drop(store);
    db.shutdown().await.expect("close reopened database");
}

// Integration: independent clients observe absent projections before racing to commit.
#[tokio::test]
async fn concurrent_reprojections_converge_on_one_assertion_identity() {
    use surrealdb::engine::local::Mem;
    let root = surrealdb::Surreal::new::<Mem>(())
        .await
        .expect("shared engine");
    let left = root.clone();
    left.use_ns("org")
        .use_db("memory")
        .await
        .expect("bind left");
    let right = root.clone();
    right
        .use_ns("org")
        .use_db("memory")
        .await
        .expect("bind right");
    let left = Arc::new(crate::storage::SurrealDbClient::from_prebound_mem(
        left, "org", "error",
    ));
    let right = Arc::new(crate::storage::SurrealDbClient::from_prebound_mem(
        right, "org", "error",
    ));
    left.apply_migrations("org").await.expect("migrate");
    let barrier = Arc::new(tokio::sync::Barrier::new(2));
    let wrapped = |inner: Arc<dyn DbClient>| -> Arc<dyn DbClient> {
        Arc::new(QueryCountingDbClient {
            inner,
            query_count: Arc::new(AtomicUsize::new(0)),
            absent_claim_barrier: Some(barrier.clone()),
        })
    };
    let first = SurrealClaimStore::new(wrapped(left), "org");
    let second = SurrealClaimStore::new(wrapped(right), "org");
    let original = fact_claim("one", "fact:one", "episode:one");
    let mut rebuilt = original.clone();
    rebuilt.claim_id = crate::models::ClaimId::from_raw("claim:rebuilt".to_string());
    rebuilt.extractor_fingerprint =
        crate::models::claim::ExtractorFingerprint::compute(2, "new-extractor");
    rebuilt.derivation.extractor_fingerprint = rebuilt.extractor_fingerprint.clone();

    let (first_result, second_result) =
        tokio::time::timeout(std::time::Duration::from_secs(10), async {
            tokio::join!(
                first.persist_projection(PersistProjectionRequest {
                    claims: vec![original],
                    jobs: vec![]
                }),
                second.persist_projection(PersistProjectionRequest {
                    claims: vec![rebuilt],
                    jobs: vec![]
                }),
            )
        })
        .await
        .expect("concurrent writes finish");
    first_result.expect("first projection");
    second_result.expect("second projection");
    let identities = first
        .db
        .query("SELECT public_id FROM agent_assertion_identity", None)
        .await
        .expect("identities");
    let links = first
        .db
        .query("SELECT public_id FROM agent_assertion_projection", None)
        .await
        .expect("links");
    assert_eq!(identities.as_array().expect("identity rows").len(), 1);
    let links = links.as_array().expect("link rows");
    assert_eq!(links.len(), 2);
    assert_eq!(links[0]["public_id"], links[1]["public_id"]);
}

// Integration: equal assertions from independent source facts remain separate evidence.
#[tokio::test]
async fn independent_sources_keep_distinct_assertion_identities() {
    let store = embedded_claim_store().await;
    let original = fact_claim("one", "fact:one", "episode:one");
    let mut independent = original.clone();
    independent.claim_id = crate::models::ClaimId::from_raw("claim:two".to_string());
    independent.source_fact_id = FactId::from("fact:two");
    independent.source_episode_id = EpisodeId::from("episode:two");
    independent.derivation.source_fact_id = independent.source_fact_id.clone();
    independent.derivation.source_episode_id = independent.source_episode_id.clone();

    seed_claims(&store, vec![original, independent]).await;

    let identities = store
        .db
        .query("SELECT public_id FROM agent_assertion_identity", None)
        .await
        .expect("identities");
    assert_eq!(identities.as_array().expect("identity rows").len(), 2);
}

#[tokio::test]
async fn assertion_lineage_refuses_inconsistent_historical_derivation() {
    let store = embedded_claim_store().await;
    let mut claim = fact_claim("old", "fact:one", "episode:one");
    claim.derivation.source_fact_id = FactId::from("fact:other");
    store
        .db
        .create(
            "claim:old",
            SurrealClaimStore::serialize(&claim).unwrap(),
            crate::knowledge::queries::CLAIM_TEMPORAL_FIELDS,
        )
        .await
        .unwrap();
    assert!(
        crate::storage::map_identity_pages(&store.db, false)
            .await
            .is_err()
    );
    assert_eq!(
        store
            .db
            .query("SELECT * FROM agent_assertion_projection", None)
            .await
            .unwrap(),
        serde_json::json!([])
    );
}

#[tokio::test]
async fn assertion_lineage_split_keeps_original_link_and_separates_new_facts() {
    let store = embedded_claim_store().await;
    let original = fact_claim("old", "fact:whole", "episode:one");
    seed_claims(&store, vec![original.clone()]).await;
    let links = || async {
        store
            .db
            .query(
                "SELECT claim_id, public_id FROM agent_assertion_projection ORDER BY claim_id",
                None,
            )
            .await
            .unwrap()
    };
    let before = links().await;
    let split = |suffix: &str| {
        let mut child = original.clone();
        child.claim_id = crate::models::ClaimId::from_raw(format!("claim:part-{suffix}"));
        child.source_fact_id = FactId::from(format!("fact:part-{suffix}").as_str());
        child.derivation.source_fact_id = child.source_fact_id.clone();
        child
    };
    seed_claims(&store, vec![split("a"), split("b")]).await;
    let after = links().await;
    let rows = after.as_array().unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0], before[0]);
    assert_eq!(
        rows.iter()
            .map(|r| r["public_id"].as_str().unwrap())
            .collect::<std::collections::HashSet<_>>()
            .len(),
        3
    );
}

// Integration: a projection ID collision must not transfer an identity.
#[tokio::test]
async fn colliding_claim_id_cannot_be_attached_to_a_different_assertion() {
    let store = embedded_claim_store().await;
    let original = fact_claim("one", "fact:one", "episode:one");
    let mut conflicting = original.clone();
    conflicting.subject_key = "entity:other".to_string();
    seed_claims(&store, vec![original]).await;

    let result = store
        .persist_projection(PersistProjectionRequest {
            claims: vec![conflicting],
            jobs: vec![],
        })
        .await;

    assert!(result.is_err());
    let identities = store
        .db
        .query("SELECT public_id FROM agent_assertion_identity", None)
        .await
        .expect("identities");
    assert_eq!(identities.as_array().expect("identity rows").len(), 1);
}

// Integration: a corrupted claim-id field must not be linked as another record.
#[tokio::test]
async fn mismatched_stored_claim_id_refuses_identity_replay() {
    let store = embedded_claim_store().await;
    let claim = fact_claim("one", "fact:one", "episode:one");
    seed_claims(&store, vec![claim.clone()]).await;
    store
        .db
        .query("UPDATE claim:one SET claim_id = 'claim:other'", None)
        .await
        .expect("corrupt fixture");

    let result = store
        .persist_projection(PersistProjectionRequest {
            claims: vec![claim],
            jobs: vec![],
        })
        .await;

    assert!(result.is_err());
}

// Integration: historical mapping must preserve source bytes, unknown history and old links.
#[tokio::test]
async fn offline_identity_mapping_replays_without_rewriting_history() {
    let store = embedded_claim_store().await;
    store.db.query("CREATE episode:⟨old-one⟩ SET episode_id='episode:old-one', source_type='document', source_id='legacy', content='  café ', t_ingested=time::now(), policy_tags=['private']",None).await.expect("legacy episode");
    let claim = fact_claim("old-one", "fact:one", "episode:old-one");
    store
        .db
        .create(
            "claim:old-one",
            SurrealClaimStore::serialize(&claim).unwrap(),
            crate::knowledge::queries::CLAIM_TEMPORAL_FIELDS,
        )
        .await
        .unwrap();
    let before = store
        .db
        .select_one("episode:old-one")
        .await
        .unwrap()
        .unwrap();
    let snapshot = || async {
        store.db.query("RETURN [(SELECT VALUE public_id FROM agent_source_identity), (SELECT VALUE public_id FROM agent_assertion_projection)]", None).await.unwrap()
    };
    store.db.query("DEFINE TABLE agent_upgrade_journal SCHEMALESS; CREATE agent_upgrade_journal:primary SET phase='schema'",None).await.unwrap();
    crate::storage::map_identity_pages(&store.db, true)
        .await
        .unwrap();
    let ids = snapshot().await;
    assert!(ids[0][0].as_str().unwrap().starts_with("src_v1_"));
    assert!(ids[1][0].as_str().unwrap().starts_with("claim_"));
    crate::storage::map_identity_pages(&store.db, true)
        .await
        .unwrap();
    let progress = store
        .db
        .select_one("agent_upgrade_journal:primary")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(progress["phase"], "claim");
    assert_eq!(progress["last_key"], "old-one");
    assert_eq!(snapshot().await, ids);
    assert_eq!(
        store
            .db
            .select_one("episode:old-one")
            .await
            .unwrap()
            .unwrap(),
        before
    );
    assert_eq!(
        store
            .db
            .query("SELECT * FROM knowledge_revision", None)
            .await
            .unwrap(),
        serde_json::json!([])
    );
}

#[tokio::test]
async fn offline_identity_mapping_resumes_after_second_page_failure() {
    let store = embedded_claim_store().await;
    let ids = (0..129)
        .map(|id| format!("old-{id:03}"))
        .collect::<Vec<_>>();
    store.db.query("FOR $key IN $keys {
            CREATE type::record('episode', $key) SET episode_id='episode:' + $key,
            source_type='document', source_id=$key, content='same', t_ingested=time::now(), policy_tags=[];
        }",Some(serde_json::json!({"keys":ids}))).await.unwrap();
    store.db.query("DEFINE FIELD OVERWRITE episode_id ON agent_source_identity TYPE string ASSERT $value != 'episode:old-128'",None).await.unwrap();
    assert!(
        crate::storage::map_identity_pages(&store.db, false)
            .await
            .is_err()
    );
    let snapshot = || async {
        store
            .db
            .query(
                "SELECT episode_id, public_id FROM agent_source_identity ORDER BY episode_id",
                None,
            )
            .await
            .unwrap()
    };
    let first = snapshot().await;
    assert_eq!(first.as_array().unwrap().len(), 128);
    store
        .db
        .query(
            "DEFINE FIELD OVERWRITE episode_id ON agent_source_identity TYPE string",
            None,
        )
        .await
        .unwrap();
    crate::storage::map_identity_pages(&store.db, false)
        .await
        .unwrap();
    let all = snapshot().await;
    let rows = all.as_array().unwrap();
    assert_eq!(rows.len(), 129);
    assert_eq!(&rows[..128], first.as_array().unwrap());
    assert_eq!(rows[128]["episode_id"], "episode:old-128");
}

#[tokio::test]
async fn offline_identity_mapping_rejects_misdirected_episode() {
    let store = embedded_claim_store().await;
    store.db.query("CREATE episode:one SET episode_id='episode:other', source_type='document', source_id='legacy', content='private', t_ingested=time::now(), policy_tags=[]",None).await.unwrap();
    assert!(
        crate::storage::map_identity_pages(&store.db, false)
            .await
            .is_err()
    );
    assert_eq!(
        store
            .db
            .query("SELECT * FROM agent_source_identity", None)
            .await
            .unwrap(),
        serde_json::json!([])
    );
}

// Integration: a previously persisted projection can acquire its mapping on replay.
#[tokio::test]
async fn legacy_claim_replay_creates_identity_without_another_revision() {
    let store = embedded_claim_store().await;
    let mut claim = fact_claim("legacy", "fact:one", "episode:one");
    claim.value = crate::models::claim::ClaimValue::Text(
        crate::models::claim::NormalizedText::new("attributed source text"),
    );
    crate::knowledge::revisions::create(
        &store.db,
        claim.claim_id.as_ref(),
        SurrealClaimStore::serialize(&claim).expect("serialize claim"),
        crate::knowledge::queries::CLAIM_TEMPORAL_FIELDS,
        crate::knowledge::revisions::KnowledgeRevisionKind::Claim,
    )
    .await
    .expect("persist preexisting projection");

    seed_claims(&store, vec![claim.clone()]).await;
    seed_claims(&store, vec![claim]).await;

    let revisions = store
        .db
        .query("SELECT * FROM knowledge_revision", None)
        .await
        .expect("revisions");
    let identities = store
        .db
        .query("SELECT * FROM agent_assertion_identity", None)
        .await
        .expect("identities");
    let links = store
        .db
        .query("SELECT * FROM agent_assertion_projection", None)
        .await
        .expect("links");
    assert_eq!(revisions.as_array().expect("revision rows").len(), 1);
    assert_eq!(identities.as_array().expect("identity rows").len(), 1);
    assert_eq!(links.as_array().expect("link rows").len(), 1);
}

// Integration: replay cannot revive a previously invalidated projection.
#[tokio::test]
async fn invalidated_claim_replay_keeps_its_invalidation() {
    let store = embedded_claim_store().await;
    let claim = fact_claim("invalidated", "fact:one", "episode:one");
    seed_claims(&store, vec![claim.clone()]).await;
    store
        .db
        .query(
            "UPDATE claim:invalidated SET t_invalid_ingested = d'2026-01-02T00:00:00Z'",
            None,
        )
        .await
        .expect("invalidate projection");

    seed_claims(&store, vec![claim]).await;

    let stored = store
        .db
        .select_one("claim:invalidated")
        .await
        .expect("read projection")
        .expect("projection exists");
    assert!(
        stored
            .get("t_invalid_ingested")
            .is_some_and(|value| !value.is_null())
    );
}

// Integration: identical projections in separate Surreal namespaces never share an identity.
#[tokio::test]
async fn assertion_identity_is_isolated_by_bound_namespace() {
    use surrealdb::engine::local::Mem;
    let root = surrealdb::Surreal::new::<Mem>(())
        .await
        .expect("shared engine");
    let first = root.clone();
    first
        .use_ns("one")
        .use_db("memory")
        .await
        .expect("bind one");
    let second = root.clone();
    second
        .use_ns("two")
        .use_db("memory")
        .await
        .expect("bind two");
    let first = Arc::new(crate::storage::SurrealDbClient::from_prebound_mem(
        first, "one", "error",
    ));
    let second = Arc::new(crate::storage::SurrealDbClient::from_prebound_mem(
        second, "two", "error",
    ));
    first.apply_migrations("one").await.expect("migrate one");
    second.apply_migrations("two").await.expect("migrate two");
    let one = SurrealClaimStore::new(first, "one");
    let two = SurrealClaimStore::new(second, "two");
    let claim = fact_claim("one", "fact:one", "episode:one");
    seed_claims(&one, vec![claim.clone()]).await;
    let before = two
        .db
        .query("SELECT public_id FROM agent_assertion_identity", None)
        .await
        .expect("other namespace");
    assert!(before.as_array().expect("identity rows").is_empty());

    seed_claims(&two, vec![claim]).await;
    let left = one
        .db
        .query("SELECT public_id FROM agent_assertion_identity", None)
        .await
        .expect("first identity");
    let right = two
        .db
        .query("SELECT public_id FROM agent_assertion_identity", None)
        .await
        .expect("second identity");
    assert_ne!(left[0]["public_id"], right[0]["public_id"]);
}

// Integration: a failed identity write cannot publish a claim or revision.
#[tokio::test]
async fn assertion_identity_failure_rolls_back_claim_and_revision() {
    let store = embedded_claim_store().await;
    store.db.query("DEFINE FIELD OVERWRITE assertion_key ON agent_assertion_identity TYPE string ASSERT false", None).await.expect("inject failure");
    let result = store
        .persist_projection(PersistProjectionRequest {
            claims: vec![fact_claim("one", "fact:one", "episode:one")],
            jobs: vec![],
        })
        .await;

    assert!(result.is_err());
    assert!(
        store
            .db
            .select_one("claim:one")
            .await
            .expect("claim lookup")
            .is_none()
    );
    let revisions = store
        .db
        .query("SELECT * FROM knowledge_revision", None)
        .await
        .expect("revisions");
    assert!(revisions.as_array().expect("revision rows").is_empty());
}

// Integration: failure after creating the identity must roll it back as well.
#[tokio::test]
async fn assertion_link_failure_rolls_back_claim_identity_and_revision() {
    let store = embedded_claim_store().await;
    store.db.query("DEFINE FIELD OVERWRITE public_id ON agent_assertion_projection TYPE string ASSERT false", None).await.expect("inject failure");
    let result = store
        .persist_projection(PersistProjectionRequest {
            claims: vec![fact_claim("one", "fact:one", "episode:one")],
            jobs: vec![],
        })
        .await;

    assert!(result.is_err());
    assert!(
        store
            .db
            .select_one("claim:one")
            .await
            .expect("claim lookup")
            .is_none()
    );
    let identities = store
        .db
        .query("SELECT * FROM agent_assertion_identity", None)
        .await
        .expect("identities");
    let revisions = store
        .db
        .query("SELECT * FROM knowledge_revision", None)
        .await
        .expect("revisions");
    assert!(identities.as_array().expect("identity rows").is_empty());
    assert!(revisions.as_array().expect("revision rows").is_empty());
}
