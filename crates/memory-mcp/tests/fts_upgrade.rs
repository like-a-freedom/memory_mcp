//! Exercise the real FTS postings on both sides of a catalog upgrade.
use memory_mcp::storage::{DbClient, SurrealDbClient};
use serde_json::{Value, json};

const NAMESPACE: &str = "tenant";
const LEGACY_ANALYZER: &str = include_str!("../migrations/026_cyrillic_fts_active.surql");

async fn execute(db: &SurrealDbClient, sql: &str) -> Value {
    db.query(sql, None, NAMESPACE)
        .await
        .expect("run fixture SQL")
}

async fn legacy_store() -> SurrealDbClient {
    let db = SurrealDbClient::connect_in_memory("fts_upgrade", NAMESPACE, "warn")
        .await
        .expect("open isolated database");
    seed_legacy(&db).await;
    db
}

async fn seed_legacy(db: &SurrealDbClient) {
    db.apply_migrations(NAMESPACE)
        .await
        .expect("initial schema");
    execute(db, "DELETE script_migration:⟨075_cyrillic_stemming_surql⟩").await;
    execute(db, LEGACY_ANALYZER).await;
    execute(
        db,
        r"
        CREATE episode:log SET episode_id='log', source_type='document', source_id='log',
            content='Проверка датчиков CAFÉ shipments', t_ingested=d'2025-01-01T00:00:00Z', policy_tags=[];
        CREATE fact:note SET fact_id='note', fact_type='observation', content='Калибровка датчиков',
            quote='Калибровка датчиков', source_episode='log', t_valid=d'2025-01-01T00:00:00Z',
            t_ingested=d'2025-01-01T00:00:00Z', confidence=1.0, entity_links=[], policy_tags=[],
            provenance={}, index_keys=['измерения приборов'];
        CREATE community:team SET community_id='team', member_entities=[], summary='Обслуживание датчиков',
            updated_at=d'2025-01-01T00:00:00Z';
        ",
    )
    .await;
}

async fn russian_matches(db: &SurrealDbClient) -> [Value; 4] {
    [
        execute(
            db,
            "SELECT VALUE episode_id FROM episode WHERE content @1@ 'датчик'",
        )
        .await,
        execute(
            db,
            "SELECT VALUE fact_id FROM fact WHERE content @1@ 'датчик'",
        )
        .await,
        execute(
            db,
            "SELECT VALUE fact_id FROM fact WHERE index_keys @1@ 'прибор'",
        )
        .await,
        execute(
            db,
            "SELECT VALUE community_id FROM community WHERE summary @1@ 'датчик'",
        )
        .await,
    ]
}

#[tokio::test]
async fn russian_upgrade_reindexes_old_postings_in_every_shared_index() {
    check_upgrade(legacy_store().await).await;
}

#[tokio::test]
#[ignore = "requires a fresh dedicated loopback SurrealDB server"]
async fn remote_upgrade_reindexes_old_postings_in_every_shared_index() {
    let url = std::env::var("MEMORY_TEST_FRESH_WS").expect("dedicated loopback URL");
    let port = url
        .strip_prefix("ws://127.0.0.1:")
        .expect("loopback only")
        .parse::<u16>()
        .expect("valid port");
    assert_ne!(port, 0);
    let config = memory_mcp::config::SurrealConfigBuilder::new()
        .embedded(false)
        .url(url)
        .credentials("root", "root")
        .db_name(format!("fts_{}", uuid::Uuid::new_v4().simple()))
        .namespace(NAMESPACE)
        .build()
        .expect("isolated test config");
    let db = SurrealDbClient::connect(&config)
        .await
        .expect("test connection");
    seed_legacy(&db).await;
    check_upgrade(db).await;
}

async fn check_upgrade(db: SurrealDbClient) {
    assert_eq!(json!(russian_matches(&db).await), json!([[], [], [], []]));
    db.apply_migrations(NAMESPACE)
        .await
        .expect("upgrade schema");
    assert_eq!(
        json!(russian_matches(&db).await),
        json!([["log"], ["note"], ["note"], ["team"]])
    );
}

async fn facts_for(update: &str, query: &str) -> Value {
    let db = legacy_store().await;
    db.apply_migrations(NAMESPACE)
        .await
        .expect("upgrade schema");
    execute(&db, update).await;
    let (sql, vars) = memory_mcp::knowledge::queries::build_select_facts_filtered_query(
        "2026-01-01T00:00:00Z",
        Some(query),
        10,
        &[],
    );
    db.query(&sql, Some(vars), NAMESPACE)
        .await
        .expect("search facts")
}

#[tokio::test]
async fn russian_oblique_form_finds_a_whole_word_in_fact_keys() {
    let matches = facts_for(
        "UPDATE fact:note SET index_keys = ['Архив', 'Альбом'];",
        "альбоме",
    )
    .await;
    assert_eq!(matches[0]["fact_id"], "note");
}

#[tokio::test]
async fn russian_oblique_form_finds_a_whole_word_in_fact_content() {
    let matches = facts_for(
        "UPDATE fact:note SET content = 'Выставка «Альбом»';",
        "выставка альбоме",
    )
    .await;
    assert_eq!(matches[0]["fact_id"], "note");
}

#[tokio::test]
async fn russian_oblique_form_cannot_use_fact_keys_to_confirm_a_content_match() {
    let matches = facts_for(
        "UPDATE fact:note SET content = 'Выставка Альба', index_keys = ['Альбом'];",
        "выставка альбоме",
    )
    .await;
    assert_eq!(matches, json!([]));
}

#[tokio::test]
async fn russian_oblique_form_cannot_use_fact_content_to_confirm_a_key_match() {
    let matches = facts_for(
        "UPDATE fact:note SET content = 'Альбом', index_keys = ['Выставка Альба'];",
        "выставка альбоме",
    )
    .await;
    assert_eq!(matches, json!([]));
}

#[tokio::test]
async fn russian_oblique_form_finds_the_whole_word_in_a_summary() {
    let db = legacy_store().await;
    db.apply_migrations(NAMESPACE)
        .await
        .expect("upgrade schema");
    execute(&db, "UPDATE community:team SET summary = 'Новый альбом.';").await;
    let store =
        memory_mcp::knowledge::KnowledgeStoreClient::new(std::sync::Arc::new(db), NAMESPACE);
    let matches = store
        .select_communities_matching_summary("альбоме")
        .await
        .expect("search summary");
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0]["community_id"], "team");
}

#[tokio::test]
async fn russian_upgrade_preserves_english_folding_and_original_text_on_restart() {
    let db = legacy_store().await;
    db.apply_migrations(NAMESPACE)
        .await
        .expect("upgrade schema");
    db.apply_migrations(NAMESPACE).await.expect("reopen schema");
    assert_eq!(
        execute(
            &db,
            "SELECT VALUE content FROM episode WHERE content @1@ 'проверки cafe shipment'"
        )
        .await,
        json!(["Проверка датчиков CAFÉ shipments"])
    );
}

#[tokio::test]
async fn incomplete_index_rebuild_can_resume_after_repair() {
    let db = legacy_store().await;
    execute(&db, "REMOVE INDEX fact_index_keys_search ON fact").await;
    db.apply_migrations(NAMESPACE)
        .await
        .expect_err("cannot rebuild absent index");
    let status = "SELECT VALUE status FROM script_migration:⟨075_cyrillic_stemming_surql⟩";
    assert_eq!(execute(&db, status).await, json!(["failed"]));
    execute(&db, "DEFINE INDEX fact_index_keys_search ON TABLE fact FIELDS index_keys FULLTEXT ANALYZER memory_fts").await;

    db.apply_migrations(NAMESPACE)
        .await
        .expect("resume migration");
    assert_eq!(execute(&db, status).await, json!(["applied"]));
    assert_eq!(
        json!(russian_matches(&db).await),
        json!([["log"], ["note"], ["note"], ["team"]])
    );
}

#[tokio::test]
async fn applied_ledger_cannot_mask_analyzer_drift() {
    let db = legacy_store().await;
    db.apply_migrations(NAMESPACE)
        .await
        .expect("upgrade schema");
    execute(&db, LEGACY_ANALYZER).await;

    let err = db
        .apply_migrations(NAMESPACE)
        .await
        .expect_err("reject stale analyzer");
    assert!(err.to_string().contains("memory_fts"), "{err}");
}

#[tokio::test]
async fn applied_ledger_cannot_mask_a_misbound_index() {
    let db = legacy_store().await;
    db.apply_migrations(NAMESPACE)
        .await
        .expect("upgrade schema");
    execute(&db, "DEFINE INDEX OVERWRITE fact_index_keys_search ON TABLE fact FIELDS index_keys FULLTEXT ANALYZER memory_fts_ru").await;

    let err = db
        .apply_migrations(NAMESPACE)
        .await
        .expect_err("reject changed FTS binding");
    assert!(err.to_string().contains("fact_index_keys_search"), "{err}");
}

#[tokio::test]
async fn replay_of_an_earlier_crash_can_reach_the_analyzer_upgrade() {
    let db = legacy_store().await;
    execute(&db, "UPDATE script_migration:⟨055_episode_source_context_surql⟩ SET status='applying', lease_expires_at=d'2020-01-01T00:00:00Z'").await;
    db.apply_migrations(NAMESPACE)
        .await
        .expect("resume earlier DDL and run analyzer upgrade");
    assert_eq!(
        json!(russian_matches(&db).await),
        json!([["log"], ["note"], ["note"], ["team"]])
    );
}

#[tokio::test]
async fn fallback_length_upgrade_leaves_history_untouched_and_tracks_written_content() {
    let db = SurrealDbClient::connect_in_memory("fts_length", NAMESPACE, "warn")
        .await
        .unwrap();
    db.apply_migrations(NAMESPACE).await.unwrap();
    execute(
        &db,
        "REMOVE FIELD IF EXISTS fts_length_v1 ON episode;
         DELETE script_migration:⟨076_episode_fts_length_surql⟩;",
    )
    .await;
    execute(
        &db,
        "CREATE episode:old SET episode_id='old', source_type='document', source_id='old',
        content='Датчики и café 1234!', t_ingested=d'2025-01-01T00:00:00Z', policy_tags=[]",
    )
    .await;
    db.apply_migrations(NAMESPACE).await.unwrap();
    assert_eq!(
        execute(&db, "SELECT VALUE fts_length_v1 IS NONE FROM episode:old").await,
        json!([true])
    );
    execute(&db, "UPDATE episode:old SET status='archived'").await;
    assert_eq!(
        execute(&db, "SELECT VALUE fts_length_v1 FROM episode:old").await,
        json!([5])
    );
    execute(
        &db,
        "UPDATE episode:old SET content='Garden garden.', fts_length_v1=99",
    )
    .await;
    assert_eq!(
        execute(&db, "SELECT VALUE fts_length_v1 FROM episode:old").await,
        json!([3])
    );
}
