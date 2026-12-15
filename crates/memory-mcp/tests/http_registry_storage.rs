//! Durable production-composition coverage (ADR-0053).
//!
//! Two guarantees:
//! 1. The `test-fixtures` Cargo feature never replaces production
//!    storage: a binary built with the feature still fails startup
//!    when the durable control store is unreachable.
//! 2. `HttpProductionComposition` genuinely persists: a full-binary
//!    writer process commits registry data to an embedded RocksDB
//!    path, and a fresh production composition in another process
//!    reads it back.

#![cfg(all(
    feature = "streamable-http",
    feature = "control-plane",
    feature = "test-fixtures"
))]

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use memory_mcp::http::composition::HttpProductionComposition;
use memory_mcp::http::config::HttpConfig;
use memory_mcp::http::registry::models::{NamespaceBinding, Tenant, TenantStatus};

/// Deterministic bootstrap credential used by the writer process.
/// Its key id is stable, so the reading composition can navigate
/// Account → Tenant without recomputing the bootstrap hash.
const GATE_KEY: &str =
    "mem_sk_ak_cccc0000-0000-4000-8000-000000000000_compositiontest00000000000000000";
const GATE_KEY_ID: &str = "ak_cccc0000-0000-4000-8000-000000000000";

/// Environment identical in shape to the other HTTP suites. The
/// caller supplies the durable control/tenant store URL so the same
/// helper serves the startup-failure gate and the cross-process
/// durability writer.
fn binary_env(store_url: &str) -> Vec<(String, String)> {
    let zeros = "0".repeat(64);
    vec![
        (
            "MEMORY_MCP_HTTP_TEST_BOOTSTRAP".into(),
            format!("composition_gate={GATE_KEY}"),
        ),
        ("MEMORY_MCP_HTTP_BIND".into(), "127.0.0.1:0".into()),
        (
            "MEMORY_MCP_HTTP_PUBLIC_BASE_URL".into(),
            "http://localhost:9".into(),
        ),
        ("ALLOWED_HOSTS".into(), "localhost,127.0.0.1".into()),
        ("ALLOWED_ORIGINS".into(), "http://localhost".into()),
        ("MEMORY_MCP_API_KEY_PEPPER".into(), "x".repeat(40)),
        // This suite starts a real bound server, so it uses the
        // `local` method: `oidc` runs discovery at startup and would
        // try to reach a placeholder issuer. In `local` mode the three
        // OIDC-typed HMAC keys are derived from the session key, so
        // supplying one here would itself be a refusal.
        ("MEMORY_MCP_HTTP_SESSION_KEY".into(), zeros.clone()),
        ("MEMORY_MCP_HTTP_CSRF_KEY".into(), zeros.clone()),
        ("MEMORY_MCP_HTTP_AUTH_METHODS".into(), "local".into()),
        (
            "MEMORY_MCP_HTTP_LOCAL_DEFAULT_PLAN_VERSION".into(),
            "1".into(),
        ),
        (
            "MEMORY_MCP_HTTP_MAX_INGESTED_BYTES".into(),
            "1073741824".into(),
        ),
        ("MEMORY_MCP_HTTP_MAX_EPISODE_COUNT".into(), "100000".into()),
        ("MEMORY_MCP_HTTP_INGEST_PER_MINUTE".into(), "60".into()),
        ("MEMORY_MCP_HTTP_MAX_OPEN_APP_SESSIONS".into(), "32".into()),
        ("MEMORY_MCP_HTTP_MAX_ACTIVE_API_KEYS".into(), "5".into()),
        (
            "MEMORY_MCP_HTTP_PER_TENANT_REQUEST_CONCURRENCY".into(),
            "4".into(),
        ),
        ("MEMORY_MCP_HTTP_EXTRACTION_CONCURRENCY".into(), "2".into()),
        ("SURREALDB_CONTROL_URL".into(), store_url.to_owned()),
        ("SURREALDB_CONTROL_USERNAME".into(), "root".into()),
        ("SURREALDB_CONTROL_PASSWORD".into(), "root".into()),
        ("SURREALDB_CONTROL_DB".into(), "control".into()),
        ("SURREALDB_CONTROL_NAMESPACE".into(), "control".into()),
        ("SURREALDB_TENANT_URL".into(), store_url.to_owned()),
        ("SURREALDB_TENANT_USERNAME".into(), "root".into()),
        ("SURREALDB_TENANT_PASSWORD".into(), "root".into()),
        ("SURREALDB_TENANT_DB".into(), "tenant".into()),
        ("SURREALDB_TENANT_NAMESPACE".into(), "tenant".into()),
    ]
}

#[test]
fn production_binary_does_not_select_fixture_storage() {
    let env = binary_env("rocksdb:///proc/definitely-missing/rocks");
    let child = Command::new(env!("CARGO_BIN_EXE_memory_mcp_http"))
        .envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn memory_mcp_http");

    let output = collect_binary(child);
    assert!(
        !output.status.success(),
        "test-fixtures must not replace production storage"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("op=http.serve_failed") && stderr.contains("error=[redacted]"),
        "startup failure must be structured while keeping the error redacted, got: {stderr}"
    );
}

#[tokio::test]
async fn durable_composition_reads_data_written_by_another_process() {
    let dir = tempfile::tempdir().expect("tempdir");
    let url = format!("rocksdb://{}", dir.path().display());

    // Writer: the full binary composes production adapters against the
    // temp RocksDB path and seeds a Ready tenant through the
    // deterministic bootstrap. Process death releases the engine lock
    // deterministically, so the reader never races a half-closed
    // embedded engine.
    let env = binary_env(&url);
    let mut writer = Command::new(env!("CARGO_BIN_EXE_memory_mcp_http"))
        .envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("spawn writer binary");
    let stdout = writer.stdout.take().expect("writer stdout");
    let mut bound = false;
    for line in std::io::BufRead::lines(std::io::BufReader::new(stdout)) {
        let line = line.expect("read writer stdout");
        if line.starts_with("memory_mcp_http bound=") {
            bound = true;
            break;
        }
    }
    assert!(bound, "writer binary reported no bound address");
    writer.kill().expect("kill writer");
    writer.wait().expect("reap writer");

    // Reader: a fresh production composition sees the committed signup
    // plan and the bootstrap ApiKey → Account → Tenant chain.
    let mut config = HttpConfig::default_for_test();
    config.control_db.url = url.clone();
    config.control_db.namespace = "control".into();
    config.control_db.database = "control".into();
    config.tenant_db.url = url;
    config.tenant_db.namespace = "tenant".into();
    config.tenant_db.database = "tenant".into();

    let composition = HttpProductionComposition::connect(&config)
        .await
        .expect("composition connects to the durable store another process wrote");
    let stores = composition.registry.stores().clone();
    let reloaded_plan = stores
        .usage()
        .load_plan(1)
        .await
        .expect("signup plan is durable");
    assert_eq!(reloaded_plan.version, 1);
    let api_key = stores
        .api_keys()
        .find_api_key(GATE_KEY_ID)
        .await
        .expect("api key lookup")
        .expect("bootstrap api key is durable");
    let account = stores
        .accounts()
        .find_account_by_id(&api_key.account_id)
        .await
        .expect("account lookup")
        .expect("bootstrap account is durable");
    let reloaded_tenant = stores
        .tenants()
        .find_tenant_by_id(&account.tenant_id)
        .await
        .expect("tenant lookup")
        .expect("bootstrap tenant is durable");
    assert_eq!(reloaded_tenant.status, TenantStatus::Ready);
}

fn reserved_tenant(now: chrono::DateTime<chrono::Utc>) -> Tenant {
    Tenant {
        id: "ten_diag".into(),
        status: TenantStatus::Reserved,
        namespace_binding: NamespaceBinding {
            namespace: "tns_diag".into(),
            database: "memory".into(),
        },
        plan_version: 1,
        schema_version: 1,
        retry_stage: None,
        provisioning_lease: None,
        created_at: now,
        version: 0,
    }
}

#[tokio::test]
async fn tenant_migration_heartbeat_persists_the_extended_lease() {
    use memory_mcp::http::registry::{ProvisioningStore, SurrealRegistryStore, TenantStore};
    let store = SurrealRegistryStore::connect_in_memory("control", "registry")
        .await
        .expect("disposable registry");
    let tenant = reserved_tenant(chrono::Utc::now());
    store.write_tenant(&tenant).await.expect("seed tenant");
    let lease = store
        .claim_provisioning(&tenant.id, "worker", "attempt", 60)
        .await
        .expect("reserve tenant")
        .expect("available tenant");
    let heartbeat = lease.heartbeat_at + chrono::Duration::seconds(20);
    let expiry = heartbeat + chrono::Duration::seconds(60);

    lease
        .heartbeat(&store, &tenant.id, heartbeat, expiry)
        .await
        .expect("renew provisioning while the schema is rebuilding");

    let persisted = store
        .find_tenant_by_id(&tenant.id)
        .await
        .expect("read tenant")
        .and_then(|row| row.provisioning_lease)
        .expect("durable reservation");
    assert_eq!(persisted.heartbeat_at, heartbeat);
    assert_eq!(persisted.expires_at, expiry);
    assert_eq!(persisted.fencing_generation, lease.fencing_generation);
}

#[tokio::test]
async fn real_registry_store_admits_ingest_on_mem_engine() {
    use memory_mcp::http::registry::models::{Account, AccountStatus, Plan};
    let mut config = HttpConfig::default_for_test();
    config.control_db.url = "mem://".into();
    config.tenant_db.url = "mem://".into();
    let comp = HttpProductionComposition::connect(&config)
        .await
        .expect("mem production connect");
    let plan = Plan {
        id: "free".into(),
        version: 1,
        limits: Default::default(),
    };
    comp.registry.ensure_plan(&plan).await.expect("ensure plan");
    let now = chrono::Utc::now();
    let tenant = reserved_tenant(now);
    let account = Account {
        id: "acct_diag".into(),
        status: AccountStatus::Active,
        tenant_id: tenant.id.clone(),
        created_at: now,
        display_name: None,
    };
    let bundle_tx =
        memory_mcp::http::registry::control_impl::account_bundle_tx(comp.registry.stores());
    bundle_tx
        .create_account_bundle(&account, &tenant, None)
        .await
        .expect("create bundle");
    let registry_plan = comp
        .registry
        .usage()
        .load_plan(1)
        .await
        .expect("load_plan must succeed");
    assert_eq!(registry_plan.version, 1);
    let plan_contract = memory_mcp::operations::quota::QuotaPlan::from(&registry_plan);
    let decision = comp
        .registry
        .usage()
        .reserve_ingest_usage("ten_diag", 1024, 1, &plan_contract, now)
        .await
        .expect("reserve_ingest_usage must succeed");
    std::assert_matches!(
        decision,
        memory_mcp::operations::quota::QuotaDecision::Allow,
        "fresh usage row must admit ingest within quota, got {decision:?}"
    );
}

#[tokio::test]
async fn stale_reconciliation_cannot_erase_a_new_reservation() {
    let mut config = HttpConfig::default_for_test();
    config.control_db.url = "mem://".into();
    config.tenant_db.url = "mem://".into();
    let comp = HttpProductionComposition::connect(&config)
        .await
        .expect("connect");
    let usage = comp.registry.usage();
    let snapshot = usage.load_usage("ten_diag").await.expect("load");
    usage
        .reserve_ingest_usage("ten_diag", 1024, 1, &Default::default(), chrono::Utc::now())
        .await
        .expect("reserve");
    usage
        .reconcile_usage("ten_diag", snapshot)
        .await
        .expect("reconcile");
    assert_eq!(
        usage
            .load_usage("ten_diag")
            .await
            .expect("reload")
            .ingested_bytes,
        1024
    );
}

/// The durable quota predicate and the context policy cannot drift.
///
/// ADR-0066 requires this test, and it exists because the two genuinely
/// differ in language. The admission gate is a SQL `WHERE` — it has to be,
/// because the counter increment is conditional on it and a check-then-write
/// would let two racing requests both through. The Rust function exists only
/// to name the refusal, because SQL cannot produce a typed reason carrying a
/// `retry_after_secs`.
///
/// A first version of this test compared the two by *calling* them, and it
/// passed against a deliberately corrupted reason string — because the
/// durable path names its refusal by calling the same function, so the two
/// sides agreed on a corrupted string. That is a tautology: it asserted that
/// a function equals itself. This version reads the SQL predicate's text out
/// of the store's source and requires every reason the policy can produce to
/// have a predicate in it, and every predicate in it to have a reason in the
/// policy. The two can now only agree by actually agreeing.
#[test]
fn the_sql_predicate_covers_every_reason_the_policy_can_produce() {
    use memory_mcp::operations::quota::{QuotaDecision, QuotaPlan, enforce_ingest};

    let store_source = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src/http/registry/surreal_store/usage.rs"),
    )
    .expect("the durable store source is readable");

    // The admission statement, isolated from the UPSERT that initialises the
    // row and from the loop around it.
    let predicate = store_source
        .split("UPDATE type::record($table, $tenant_id) SET ingest_window_start")
        .nth(1)
        .expect("the conditional UPDATE is still in the durable store")
        .split("RETURN AFTER")
        .next()
        .expect("the UPDATE ends with RETURN AFTER");

    // Every reason the policy can produce, discovered by driving it rather
    // than by reading its source: a reason the policy stops being able to
    // produce does not need a predicate, and this way the test cannot go
    // stale when the policy changes.
    let mut expected: Vec<String> = Vec::new();
    for (limits, counter, bytes) in reasons_to_try() {
        let quota = QuotaPlan {
            ingest_per_minute: limits.0,
            max_ingested_bytes: limits.1,
            max_episode_count: limits.2,
            ..QuotaPlan::default()
        };
        let now = chrono::Utc::now();
        let mut probe = counter;
        if let QuotaDecision::Deny { reason, .. } =
            enforce_ingest(&quota, &mut probe, bytes, 1, now)
        {
            expected.push(reason);
        }
    }
    expected.sort();
    expected.dedup();
    assert!(
        expected.len() >= 4,
        "expected the policy to produce at least its four ceilings, got {expected:?}"
    );

    // Only the `WHERE` clause is the predicate. The `SET` half of the same
    // statement mentions the columns too — it increments them — and a search
    // over the whole statement would find every reason's column there and pass
    // against a `WHERE` that checks nothing. That is not a hypothetical: the
    // first version of this test searched the whole statement and passed with
    // `episode_count + $episodes <= $max_episodes` renamed in the `WHERE` clause only.
    let predicate = predicate
        .split_once(" WHERE ")
        .map(|(_, tail)| tail)
        .expect("the conditional UPDATE has a WHERE clause — it is the admission gate");

    for reason in &expected {
        let needle = match reason.as_str() {
            "ingest_disabled" => "$per_minute > 0",
            "ingested_bytes_exceeded" => "ingested_bytes + $bytes <= $max_bytes",
            "episode_count_exceeded" => "episode_count + $episodes <= $max_episodes",
            "ingest_rate_exceeded" => "ingest_window_start <= type::datetime($cutoff)",
            other => panic!(
                "the policy produced `{other}`, which this test does not know how \
                 to look for in the SQL. Add it to the mapping — a reason the test \
                 cannot pin is a reason the two expressions can drift on silently."
            ),
        };
        assert!(
            predicate.contains(needle),
            "the policy can refuse with `{reason}` but the durable predicate has \
             no `{needle}`. The SQL is the admission gate, so a reason the SQL \
             cannot produce is one a tenant receives as a refusal for some other \
             reason entirely. Predicate was:\n{predicate}"
        );
    }

    // And the rate limit has two clauses in the SQL — the count within the
    // window, or a window that has expired. Both must be present, because a
    // SQL with only one of them refuses after a window rolls and admits a
    // burst at the boundary.
    assert!(
        predicate.contains(
            "ingest_current_minute < $per_minute OR ingest_window_start <= type::datetime($cutoff)"
        ),
        "the SQL must admit either an under-limit minute or an expired window. \
         With only the first clause a tenant is refused forever after a window \
         rolls; with only the second a burst inside one window is admitted \
         without limit. Predicate was:\n{predicate}"
    );
}

/// The states that make each ceiling fire: (per_minute, max_bytes, max_episodes),
/// counter, bytes to reserve.
#[allow(clippy::type_complexity)]
fn reasons_to_try() -> Vec<(
    (u32, u64, u64),
    memory_mcp::operations::quota::UsageCounter,
    u64,
)> {
    use memory_mcp::operations::quota::UsageCounter;
    let now = chrono::Utc::now();
    let fresh = || UsageCounter {
        ingest_current_minute: 0,
        window_start: now,
        ingested_bytes: 0,
        episode_count: 0,
    };
    vec![
        // ingest disabled
        ((0, 1000, 1000), fresh(), 1),
        // byte ceiling
        ((10, 0, 1000), fresh(), 1),
        // episode ceiling
        ((10, 1000, 0), fresh(), 1),
        // rate ceiling: a minute already at its limit
        (
            (1, 1000, 1000),
            UsageCounter {
                ingest_current_minute: 1,
                window_start: now,
                ingested_bytes: 0,
                episode_count: 0,
            },
            1,
        ),
    ]
}

async fn offline_http_fixture(root: &tempfile::TempDir, extra: bool) -> HttpConfig {
    offline_http_target(
        format!("surrealkv://{}", root.path().join("store").display()),
        extra,
    )
    .await
}

async fn offline_http_target(url: String, extra: bool) -> HttpConfig {
    offline_http_tenant(url, extra, TenantStatus::Suspended).await
}

async fn offline_http_tenant(url: String, extra: bool, status: TenantStatus) -> HttpConfig {
    use memory_mcp::http::registry::models::{NamespaceBinding, Tenant};
    let mut config = HttpConfig::default_for_test();
    config.control_db.url = url;
    for target in [&mut config.control_db, &mut config.tenant_db] {
        target.username = "root".into();
        target.password = "root".into();
    }
    config.tenant_db.url = config.control_db.url.clone();
    config.control_db.namespace = "control".into();
    config.control_db.database = "control".into();
    config.tenant_db.namespace = "tenant".into();
    config.tenant_db.database = "tenant".into();
    config.allow_remote_v4_index_rebuild = true;
    let composition = HttpProductionComposition::connect(&config).await.unwrap();
    let store = composition.registry.tenants();
    let tenant = Tenant {
        id: "ten_private".into(),
        status,
        namespace_binding: NamespaceBinding {
            namespace: "tns_private".into(),
            database: "memory".into(),
        },
        plan_version: 1,
        schema_version: memory_mcp::http::leases::migration::CURRENT_SCHEMA_VERSION,
        retry_stage: None,
        provisioning_lease: None,
        created_at: chrono::Utc::now(),
        version: 1,
    };
    store.write_tenant(&tenant).await.unwrap();
    let engine = composition.registry.tenant_engine().unwrap();
    let db = engine.bind(&tenant).await.unwrap();
    composition
        .tenant_migrations
        .apply_migrations("tns_private", "memory")
        .await
        .unwrap();
    if extra {
        let other = engine
            .bind_namespace("tns_private", "unregistered")
            .await
            .unwrap();
        use memory_mcp::storage::DbClient;
        other
            .query("DEFINE TABLE unexpected SCHEMALESS", None, "tns_private")
            .await
            .unwrap();
    }
    db.shutdown().await.unwrap();
    config
}

const LEGACY_GRANT_FIXTURE: &str = "REMOVE FIELD grants ON api_key; REMOVE TABLE api_key_grant_upgrade;
        REMOVE TABLE oidc_auth_time_upgrade;
        REMOVE TABLE api_key_authority;
        DELETE migration_ledger WHERE file_name IN ['060_api_key_grants.surql','061_oidc_auth_time_upgrade.surql','062_api_key_authority.surql','063_api_key_withdrawal_policy.surql'];
        CREATE control_plane_session:old SET id='old', cookie_hash='private-marker',account_id='account', browser_policy_epoch=1,auth_time=time::now(),idle_expiry=time::now()+30m, absolute_expiry=time::now()+1d;
        CREATE api_key:legacy SET id='legacy',account_id='account',name='private-marker',verifier='abcd',status='active',created_at=time::now(),version=7;
        CREATE api_key:expired SET id='expired',account_id='account',name='expired',verifier='abcd',status='active',created_at=d'2020-01-01T00:00:00Z',expires_at=d'2021-01-01T00:00:00Z',version=3;";

#[tokio::test]
async fn offline_registry_upgrade_preserves_tenant_and_original() {
    use memory_mcp::{http::registry::SurrealRegistryStore, storage::DbClient};
    let dir = tempfile::tempdir().unwrap();
    let config = offline_http_fixture(&dir, false).await;
    let engine = SurrealRegistryStore::connect_engine(&config.control_db)
        .await
        .unwrap();
    let db = engine.bind_namespace("control", "control").await.unwrap();
    db.query(LEGACY_GRANT_FIXTURE, None, "control")
        .await
        .unwrap();
    db.shutdown().await.unwrap();
    drop(db);
    drop(engine);
    let source = &config.control_db.url;
    let manifest = dir.path().join("before.json");
    let dest = dir.path().join("prepared");
    let run = |url: &str, action: &str| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_memory_mcp_http"));
        cmd.env_clear()
            .envs(binary_env(url))
            .args(["agent-upgrade", action]);
        if action != "inspect" {
            cmd.arg("--manifest").arg(&manifest);
        }
        if action == "upgrade-grants" {
            cmd.arg("--destination").arg(&dest);
        }
        collect_binary(
            cmd.stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap(),
        )
    };
    let before = run(source, "inspect");
    assert!(before.status.success());
    std::fs::write(&manifest, &before.stdout).unwrap();
    let result = run(source, "upgrade-grants");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let after: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(after["grant_upgrade"]["current_catalog"], true);
    assert_eq!(after["grant_upgrade"]["legacy"], false);
    assert!(!after.to_string().contains("private-marker"));
    assert!(run(source, "verify").status.success());
    assert!(
        run(&format!("surrealkv://{}", dest.display()), "verify-grants")
            .status
            .success()
    );
}

#[tokio::test]
async fn offline_http_inventory_includes_suspended_tenant_without_disclosing_keys() {
    let dir = tempfile::tempdir().unwrap();
    let config = offline_http_fixture(&dir, false).await;
    let child = Command::new(env!("CARGO_BIN_EXE_memory_mcp_http"))
        .env_clear()
        .envs(binary_env(&config.control_db.url))
        .args(["agent-upgrade", "inspect"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let output = collect_binary(child);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["tenants"][0]["status"], "suspended");
    assert_eq!(
        report["tenants"][0]["inventory_sha256"]
            .as_str()
            .unwrap()
            .len(),
        64
    );
    assert!(!report.to_string().contains("private"));
}

#[tokio::test]
async fn offline_http_inventory_rejects_an_extra_database_in_a_known_namespace() {
    let dir = tempfile::tempdir().unwrap();
    let config = offline_http_fixture(&dir, true).await;
    let error = HttpProductionComposition::inspect_agent_storage(&config)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("database mismatch"), "{error}");
}

fn collect_binary(mut child: std::process::Child) -> std::process::Output {
    let deadline = Instant::now() + Duration::from_secs(20);
    while child.try_wait().unwrap().is_none() {
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("HTTP binary exceeded deadline");
        }
        std::thread::park_timeout(Duration::from_millis(20));
    }
    child.wait_with_output().unwrap()
}

#[tokio::test]
#[ignore = "requires a fresh dedicated loopback SurrealDB server"]
async fn dedicated_remote_inventory_preserves_cold_binding() {
    let (url, engine) = fresh_remote_target().await;
    let mut target = HttpConfig::default_for_test().control_db;
    target.url = url.clone();
    target.username = "root".into();
    target.password = "root".into();
    target.namespace = "main".into();
    target.database = "main".into();
    let mut missing = HttpConfig::default_for_test();
    missing.control_db = target.clone();
    missing.control_db.namespace = "missing".into();
    missing.tenant_db = target;
    assert!(
        HttpProductionComposition::inspect_agent_storage(&missing)
            .await
            .is_err()
    );
    assert_eq!(engine.list_namespaces().await.unwrap(), ["main"]);
    let config = offline_http_target(url, false).await;
    let report = HttpProductionComposition::inspect_agent_storage(&config)
        .await
        .unwrap();
    assert_eq!(report["tenants"][0]["status"], "suspended");
    let again = HttpProductionComposition::inspect_agent_storage(&config)
        .await
        .unwrap();
    assert_eq!(report, again);
}

#[tokio::test]
#[ignore = "requires a fresh dedicated loopback SurrealDB server"]
async fn dedicated_remote_inventory_checks_legacy_grants_and_refuses_extra_withdrawal() {
    use memory_mcp::storage::DbClient;
    let (url, engine) = fresh_remote_target().await;
    let config = offline_http_target(url, false).await;
    let control = engine.bind_namespace("control", "control").await.unwrap();
    control
        .query(LEGACY_GRANT_FIXTURE, None, "control")
        .await
        .unwrap();
    let before = HttpProductionComposition::inspect_agent_storage(&config)
        .await
        .unwrap();
    assert_eq!(
        before["grant_upgrade"]["withdrawal_reissue"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert!(!before.to_string().contains("private-marker"));
    let home = tempfile::tempdir().unwrap();
    let file = home.path().join("manifest.json");
    std::fs::write(&file, before.to_string()).unwrap();
    let verify = |verb: &str| {
        let child = Command::new(env!("CARGO_BIN_EXE_memory_mcp_http"))
            .env_clear()
            .envs(binary_env(&config.control_db.url))
            .args(["agent-upgrade", verb, "--manifest"])
            .arg(&file)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        collect_binary(child).status.success()
    };
    assert!(verify("verify"));
    let _composition = HttpProductionComposition::connect(&config).await.unwrap();
    assert!(!verify("verify"));
    assert!(verify("verify-grants"));
    control
        .query(
            "UPDATE control_plane_session:old SET auth_time=time::now()",
            None,
            "control",
        )
        .await
        .unwrap();
    assert!(
        !verify("verify-grants"),
        "legacy session regained recent authentication"
    );
    control
        .query(
            "UPDATE control_plane_session:old SET auth_time=d'1970-01-01T00:00:00Z'",
            None,
            "control",
        )
        .await
        .unwrap();
    assert!(verify("verify-grants"));
    control
        .query(
            "CREATE api_key_authority:account SET revision=1, allow_retract=true",
            None,
            "control",
        )
        .await
        .unwrap();
    assert!(!verify("verify-grants"), "unapproved account policy change");
    control
        .query("DELETE api_key_authority:account", None, "control")
        .await
        .unwrap();
    assert!(verify("verify-grants"));
    control
        .query(
            "UPDATE api_key:legacy SET grants=['memory:read','memory:write','memory:retract']",
            None,
            "control",
        )
        .await
        .unwrap();
    assert!(!verify("verify-grants"));
    control
        .query(
            "UPDATE api_key:legacy SET grants=['memory:read','memory:write'];
        DELETE migration_ledger WHERE file_name='063_api_key_withdrawal_policy.surql'",
            None,
            "control",
        )
        .await
        .unwrap();
    assert!(!verify("verify-grants"), "missing policy migration");
}

#[path = "common/fresh_registry.rs"]
mod fresh_registry;
use fresh_registry::fresh_remote_target;

async fn seed_legacy_episode(db: &memory_mcp::storage::SurrealDbClient, ns: &str, name: &str) {
    use memory_mcp::storage::DbClient;
    db.query("CREATE episode:same SET episode_id='episode:same', source_type='document', source_id='old', content=$name, t_ingested=time::now(), scope=$ns,visibility_scope='private',policy_tags=[];
          UPDATE tenant_change_sequence:default SET value=1341;
          REMOVE TABLE agent_source_identity;
          DELETE script_migration WHERE script_name IN ['058_agent_source_identity.surql','071_source_withdrawal.surql'];",
          Some(serde_json::json!({"name":name,"ns":ns})),ns).await.unwrap();
}

#[tokio::test]
async fn http_rehearsal_maps_identical_episode_ids_in_ready_and_suspended_namespaces() {
    use memory_mcp::http::leases::migration::CURRENT_SCHEMA_VERSION;
    use memory_mcp::http::registry::{
        SurrealRegistryStore,
        models::{NamespaceBinding, Tenant},
    };
    use memory_mcp::storage::DbClient;
    let dir = tempfile::tempdir().unwrap();
    let source = format!("surrealkv://{}", dir.path().join("source").display());
    let mut cfg = HttpConfig::default_for_test();
    for (db, ns) in [
        (&mut cfg.control_db, "control"),
        (&mut cfg.tenant_db, "tenant"),
    ] {
        db.url = source.clone();
        db.username = "root".into();
        db.password = "root".into();
        db.namespace = ns.into();
        db.database = ns.into();
    }
    let comp = HttpProductionComposition::connect(&cfg).await.unwrap();
    let engine = comp.registry.tenant_engine().unwrap();
    for (name, status) in [("a", TenantStatus::Ready), ("b", TenantStatus::Suspended)] {
        let ns = format!("tns_{name}");
        let tenant = Tenant {
            id: format!("ten_{name}"),
            status,
            namespace_binding: NamespaceBinding {
                namespace: ns.clone(),
                database: "memory".into(),
            },
            schema_version: CURRENT_SCHEMA_VERSION,
            plan_version: 1,
            retry_stage: None,
            provisioning_lease: None,
            created_at: chrono::Utc::now(),
            version: 1,
        };
        comp.registry.tenants().write_tenant(&tenant).await.unwrap();
        comp.tenant_migrations
            .ensure_namespace(&ns, "memory")
            .await
            .unwrap();
        comp.tenant_migrations
            .apply_migrations(&ns, "memory")
            .await
            .unwrap();
        let db = engine.bind(&tenant).await.unwrap();
        seed_legacy_episode(db.as_ref(), &ns, name).await;
    }
    let pending = engine.bind_namespace("tns_b", "memory").await.unwrap();
    pending.query("CREATE tenant_task:queued SET tenant_id='ten_b', fingerprint='legacy', state='queued', version=1, cancellation_intent=false, params={episode_id:'episode:same'}, created_at=time::now(), updated_at=time::now(), retention_expiry=time::now()+1h;
        CREATE event_projection_job:pending SET job_id='pending', event_id='pending', episode_id='episode:same', status='pending', attempts=0, max_attempts=5, origin_kind='lifecycle_adapter', created_at='2026-01-01T00:00:00Z';",None,"tns_b").await.unwrap();
    drop(pending);
    engine
        .bind_namespace("control", "control")
        .await
        .unwrap()
        .shutdown()
        .await
        .unwrap();
    drop(comp);
    drop(engine);
    let inspect = || {
        collect_binary(
            Command::new(env!("CARGO_BIN_EXE_memory_mcp_http"))
                .env_clear()
                .envs(binary_env(&source))
                .args(["agent-upgrade", "inspect"])
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap(),
        )
    };
    let before = inspect();
    assert!(before.status.success());
    let manifest = dir.path().join("manifest.json");
    std::fs::write(&manifest, &before.stdout).unwrap();
    let dest = dir.path().join("copy");
    let output = collect_binary(
        Command::new(env!("CARGO_BIN_EXE_memory_mcp_http"))
            .env_clear()
            .envs(binary_env(&source))
            .args(["agent-upgrade", "rehearse", "--manifest"])
            .arg(&manifest)
            .arg("--destination")
            .arg(&dest)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["tenants"][1]["status"], "suspended");
    assert_eq!(inspect().stdout, before.stdout);
    cfg.control_db.url = format!("surrealkv://{}", dest.display());
    let engine = SurrealRegistryStore::connect_engine(&cfg.control_db)
        .await
        .unwrap();
    let a = engine.bind_namespace("tns_a", "memory").await.unwrap();
    let b = engine.bind_namespace("tns_b", "memory").await.unwrap();
    let sql = "SELECT VALUE public_id FROM agent_source_identity WHERE episode_id='episode:same'";
    let first = a.query(sql, None, "tns_a").await.unwrap();
    let second = b.query(sql, None, "tns_b").await.unwrap();
    assert!(first[0].is_string() && second[0].is_string());
    assert_ne!(first, second);
    assert_eq!(
        b.query(
            "SELECT VALUE value FROM tenant_change_sequence:default",
            None,
            "tns_b"
        )
        .await
        .unwrap(),
        serde_json::json!([1341])
    );
    assert_eq!(
        b.query("SELECT VALUE state FROM tenant_task:queued", None, "tns_b")
            .await
            .unwrap(),
        serde_json::json!(["queued"])
    );
    assert_eq!(
        b.query(
            "SELECT VALUE status FROM event_projection_job:pending",
            None,
            "tns_b"
        )
        .await
        .unwrap(),
        serde_json::json!(["pending"])
    );

    // Exchange equal-key payloads while retaining both counts and bindings.
    a.query("UPDATE episode:same SET content='b'", None, "tns_a")
        .await
        .unwrap();
    b.query("UPDATE episode:same SET content='a'", None, "tns_b")
        .await
        .unwrap();
    b.shutdown().await.unwrap();
    drop((a, b, engine));
    cfg.tenant_db.url.clone_from(&cfg.control_db.url);
    std::fs::write(&manifest, output.stdout).unwrap();
    let err = HttpProductionComposition::verify_agent_storage(&cfg, &manifest, false)
        .await
        .unwrap_err();
    assert!(
        err.to_string().contains("HTTP restore inventory mismatch"),
        "{err}"
    );
}

#[tokio::test]
#[ignore = "requires a fresh dedicated loopback SurrealDB server"]
async fn dedicated_remote_conversion_fences_all_http_writers() {
    use memory_mcp::storage::DbClient;
    let (url, engine) = fresh_remote_target().await;
    let config = offline_http_target(url, false).await;
    let control = engine.bind_namespace("control", "control").await.unwrap();
    control
        .query(
            "DEFINE TABLE agent_upgrade_journal SCHEMALESS",
            None,
            "control",
        )
        .await
        .unwrap();
    let result = HttpProductionComposition::connect(&config).await;
    let Err(error) = result else {
        panic!("HTTP runtime accepted an interrupted conversion")
    };
    assert!(error.to_string().contains("offline conversion"), "{error}");
}

#[tokio::test]
async fn http_conversion_resumes_after_failed_tenant_mapping() {
    use memory_mcp::{http::registry::SurrealRegistryStore, storage::DbClient};
    let dir = tempfile::tempdir().unwrap();
    let mut cfg = offline_http_fixture(&dir, false).await;
    let original = cfg.control_db.url.clone();
    let engine = SurrealRegistryStore::connect_engine(&cfg.control_db)
        .await
        .unwrap();
    let db = engine
        .bind_namespace("tns_private", "memory")
        .await
        .unwrap();
    db.query("CREATE episode:same SET episode_id='episode:same',source_type='document',source_id='old',content='private-marker', t_ingested=time::now(), scope='tns_private',visibility_scope='private',policy_tags=[];
        DEFINE EVENT interrupt ON agent_source_identity WHEN true THEN { THROW 'interrupted'; };",None,"tns_private").await.unwrap();
    db.shutdown().await.unwrap();
    drop(db);
    drop(engine);
    let path = dir.path().join("manifest.json");
    let dest = dir.path().join("converted");
    let run = |verb: &str| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_memory_mcp_http"));
        cmd.env_clear()
            .envs(binary_env(&original))
            .args(["agent-upgrade", verb]);
        if verb != "inspect" {
            cmd.arg("--manifest")
                .arg(&path)
                .arg("--destination")
                .arg(&dest);
        }
        collect_binary(
            cmd.stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap(),
        )
    };
    let before = run("inspect");
    assert!(before.status.success());
    std::fs::write(&path, &before.stdout).unwrap();
    let failed = run("convert");
    assert!(!failed.status.success());
    let log = String::from_utf8(failed.stderr).unwrap();
    assert!(
        log.contains("RESUMABLE") && log.contains("mapping_transaction_failed"),
        "{log}"
    );
    assert!(!log.contains("private-marker"));
    assert!(dest.is_dir());
    cfg.control_db.url = format!("surrealkv://{}", dest.display());
    let engine = SurrealRegistryStore::connect_engine(&cfg.control_db)
        .await
        .unwrap();
    let db = engine
        .bind_namespace("tns_private", "memory")
        .await
        .unwrap();
    let control = engine.bind_namespace("control", "control").await.unwrap();
    assert!(
        control
            .select_one("agent_upgrade_journal:http", "control")
            .await
            .unwrap()
            .is_some()
    );
    db.query(
        "REMOVE EVENT interrupt ON agent_source_identity",
        None,
        "tns_private",
    )
    .await
    .unwrap();
    db.shutdown().await.unwrap();
    drop(db);
    drop(control);
    drop(engine);
    let result = run("resume");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(!run("resume").status.success());
    let engine = SurrealRegistryStore::connect_engine(&cfg.control_db)
        .await
        .unwrap();
    let db = engine
        .bind_namespace("tns_private", "memory")
        .await
        .unwrap();
    assert_eq!(
        db.query(
            "SELECT VALUE public_id FROM agent_source_identity",
            None,
            "tns_private"
        )
        .await
        .unwrap()
        .as_array()
        .unwrap()
        .len(),
        1
    );
    db.shutdown().await.unwrap();
}

fn split_config(dir: &tempfile::TempDir) -> HttpConfig {
    let mut cfg = HttpConfig::default_for_test();
    for (db, ns) in [
        (&mut cfg.control_db, "control"),
        (&mut cfg.tenant_db, "tenant"),
    ] {
        db.url = format!("surrealkv://{}", dir.path().join(ns).display());
        db.username = "root".into();
        db.password = "root".into();
        db.namespace = ns.into();
        db.database = ns.into();
    }
    cfg
}

#[tokio::test]
async fn split_http_conversion_reopens_the_matched_registry_and_tenant_pair() {
    use memory_mcp::http::leases::migration::{
        ApplyMigrations, CURRENT_SCHEMA_VERSION, SurrealTenantMigrations,
    };
    use memory_mcp::http::registry::{
        SurrealRegistryStore, TenantStore,
        models::{NamespaceBinding, Tenant},
    };
    use memory_mcp::storage::DbClient;
    let dir = tempfile::tempdir().unwrap();
    let path = |name: &str| dir.path().join(name);
    let url = |name: &str| format!("surrealkv://{}", path(name).display());
    let mut cfg = split_config(&dir);
    let store = SurrealRegistryStore::connect(&cfg.control_db)
        .await
        .unwrap();
    let tenant = Tenant {
        id: "ten_split".into(),
        status: TenantStatus::Ready,
        namespace_binding: NamespaceBinding {
            namespace: "tns_split".into(),
            database: "memory".into(),
        },
        schema_version: CURRENT_SCHEMA_VERSION,
        plan_version: 1,
        retry_stage: None,
        provisioning_lease: None,
        created_at: chrono::Utc::now(),
        version: 1,
    };
    store.write_tenant(&tenant).await.unwrap();
    store
        .privileged_engine()
        .bind_namespace("control", "control")
        .await
        .unwrap()
        .shutdown()
        .await
        .unwrap();
    drop(store);
    let engine = SurrealRegistryStore::connect_engine(&cfg.tenant_db)
        .await
        .unwrap();
    let migrations = SurrealTenantMigrations::new(engine.clone());
    migrations
        .ensure_namespace("tns_split", "memory")
        .await
        .unwrap();
    migrations
        .apply_migrations("tns_split", "memory")
        .await
        .unwrap();
    let client = engine.bind(&tenant).await.unwrap();
    client.query("CREATE episode:same SET episode_id='episode:same',source_type='document',source_id='old',content='private-marker', t_ingested=time::now(),scope='tns_split',visibility_scope='private',policy_tags=[];",None,"tns_split").await.unwrap();
    client.shutdown().await.unwrap();
    drop(client);
    drop(engine);
    drop(migrations);
    let run = |cfg: &HttpConfig, verb: &str, target: &str| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_memory_mcp_http"));
        cmd.env_clear()
            .envs(binary_env(&cfg.control_db.url))
            .env("SURREALDB_TENANT_URL", &cfg.tenant_db.url)
            .args(["agent-upgrade", verb]);
        if verb != "inspect" {
            cmd.arg("--manifest")
                .arg(path("report.json"))
                .arg("--destination")
                .arg(path(target));
        }
        collect_binary(
            cmd.stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap(),
        )
    };
    let before = run(&cfg, "inspect", "");
    assert!(before.status.success());
    std::fs::write(path("report.json"), &before.stdout).unwrap();
    assert!(!run(&cfg, "convert", "tenant/nested").status.success());
    assert!(!path("tenant/nested").exists());
    let converted = run(&cfg, "convert", "copy");
    assert!(
        converted.status.success(),
        "{}",
        String::from_utf8_lossy(&converted.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&converted.stdout).unwrap();
    assert_eq!(before.stdout, run(&cfg, "inspect", "").stdout);
    cfg.control_db.url = url("copy/control");
    cfg.tenant_db.url = url("copy/tenants");
    std::fs::write(path("report.json"), &converted.stdout).unwrap();
    let repeated = run(&cfg, "convert", "again");
    assert!(
        repeated.status.success(),
        "{}",
        String::from_utf8_lossy(&repeated.stderr)
    );
    assert_eq!(
        report,
        serde_json::from_slice::<serde_json::Value>(&repeated.stdout).unwrap()
    );
    assert_eq!(
        report,
        HttpProductionComposition::inspect_agent_storage(&cfg)
            .await
            .unwrap()
    );
}

#[tokio::test]
#[ignore = "requires a fresh dedicated loopback SurrealDB server"]
async fn dedicated_remote_inventory_blocks_future_tenant_schema() {
    use memory_mcp::storage::DbClient;
    let (url, engine) = fresh_remote_target().await;
    let config = offline_http_target(url, false).await;
    let control = engine.bind_namespace("control", "control").await.unwrap();
    control
        .query(
            "UPDATE ONLY tenant:ten_private SET schema_version=999;",
            None,
            "control",
        )
        .await
        .unwrap();
    let error = HttpProductionComposition::inspect_agent_storage(&config)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("unsupported tenant schema"));
}

#[cfg(unix)]
mod remote_drill {
    use super::*;
    fn docker(args: &[&str]) -> String {
        let out = collect_binary(
            Command::new("docker")
                .args(args)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap(),
        );
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    }
    struct Server(String);
    impl Drop for Server {
        fn drop(&mut self) {
            docker(&["stop", "--time", "10", &self.0]);
        }
    }
    fn serve(dir: &tempfile::TempDir, name: &str) -> (Server, String) {
        let uid = collect_binary(
            Command::new("id")
                .arg("-u")
                .stdout(Stdio::piped())
                .spawn()
                .unwrap(),
        );
        assert!(uid.status.success());
        let uid = String::from_utf8(uid.stdout).unwrap();

        let server = Server(docker(&[
            "run",
            "--rm",
            "--pull=never",
            "--detach",
            "--user",
            uid.trim(),
            "--publish",
            "127.0.0.1::8000",
            "--volume",
            &format!("{}:/data", dir.path().display()),
            "surrealdb/surrealdb:v4.1.0",
            "start",
            "--log",
            "warn",
            "--user",
            "root",
            "--pass",
            "root",
            "--bind",
            "0.0.0.0:8000",
            &format!("surrealkv:///data/{name}"),
        ]));
        let addr = docker(&["port", &server.0, "8000/tcp"]);
        let ready = collect_binary(
            Command::new("curl")
                .args([
                    "--fail",
                    "--silent",
                    "--retry",
                    "6",
                    "--retry-all-errors",
                    "--retry-delay",
                    "1",
                    "--noproxy",
                    "*",
                    &format!("http://{addr}/health"),
                ])
                .spawn()
                .unwrap(),
        );
        assert!(ready.status.success());
        (server, format!("ws://{addr}"))
    }
    fn run(dir: &tempfile::TempDir, url: &str, verb: &str, manifest: &str, dest: &str) -> Vec<u8> {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_memory_mcp_http"));
        cmd.env_clear()
            .envs(binary_env(url))
            .args(["agent-upgrade", verb]);
        if verb != "inspect" {
            cmd.arg("--manifest").arg(dir.path().join(manifest));
        }
        if verb == "convert" {
            cmd.arg("--destination").arg(dir.path().join(dest));
        }
        let out = collect_binary(
            cmd.stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap(),
        );
        assert!(
            out.status.success(),
            "{verb} {}",
            String::from_utf8_lossy(&out.stderr)
        );
        out.stdout
    }
    #[tokio::test]
    #[ignore = "requires local Docker with surrealdb/surrealdb:v4.1.0"]
    async fn remote_surrealkv_restore_reopens_converted_and_original_stores() {
        let dir = tempfile::tempdir().unwrap();
        let (source, url) = serve(&dir, "original");
        let config = offline_http_target(url.clone(), false).await;
        {
            let engine =
                memory_mcp::http::registry::SurrealRegistryStore::connect_engine(&config.tenant_db)
                    .await
                    .unwrap();
            let db = engine
                .bind_namespace("tns_private", "memory")
                .await
                .unwrap();
            seed_legacy_episode(&db, "tns_private", "private-marker").await;
        }
        std::fs::write(
            dir.path().join("before"),
            run(&dir, &url, "inspect", "", ""),
        )
        .unwrap();
        drop(source);
        let stopped = format!("surrealkv://{}", dir.path().join("original").display());
        std::fs::write(
            dir.path().join("after"),
            run(&dir, &stopped, "convert", "before", "converted"),
        )
        .unwrap();
        let (converted, url) = serve(&dir, "converted");
        run(&dir, &url, "verify", "after", "");
        drop(converted);
        let (_rollback, url) = serve(&dir, "original");
        run(&dir, &url, "verify", "before", "");
    }

    struct Writer;
    #[async_trait::async_trait]
    impl memory_mcp::memory::api::RememberAuthority for Writer {
        fn owner(&self) -> &str {
            "tenant-writer"
        }
        async fn authorize(&self) -> Result<(), memory_mcp::MemoryError> {
            Ok(())
        }
    }

    async fn write(url: &str, cfg: &HttpConfig, text: &str) -> String {
        use memory_mcp::http::registry::SurrealRegistryStore;
        use memory_mcp::memory::{
            api::{RememberBatch, remember_batch},
            episode_store::AgentItemOutcome,
        };
        let mut target = cfg.tenant_db.clone();
        target.url = url.to_owned();
        let engine = SurrealRegistryStore::connect_engine(&target).await.unwrap();
        let db = engine
            .bind_namespace("tns_private", "memory")
            .await
            .unwrap();
        let service = memory_mcp::service::MemoryService::new(
            db,
            "tns_private".into(),
            "warn".into(),
            50,
            100,
        )
        .unwrap();
        let batch = RememberBatch {
            items: vec![text.into()],
            idempotency_key: Some(text.into()),
        };
        let result = remember_batch(&service, &Writer, &batch).await.unwrap();
        let [AgentItemOutcome::Stored(id)] = result.as_slice() else {
            panic!("missing durable receipt")
        };
        id.clone()
    }

    #[tokio::test]
    #[ignore = "requires local Docker with surrealdb/surrealdb:v4.1.0"]
    async fn remote_forward_recovery_keeps_both_keyed_receipts() {
        let dir = tempfile::tempdir().unwrap();
        let (source, url) = serve(&dir, "original");
        let cfg = offline_http_tenant(url.clone(), false, TenantStatus::Ready).await;
        let before = write(&url, &cfg, "before").await;
        let recover = |url: &str, server: Server, from: &str, to: &str| {
            std::fs::write(
                dir.path().join("baseline"),
                run(&dir, url, "inspect", "", ""),
            )
            .unwrap();
            drop(server);
            let stopped = format!("surrealkv://{}", dir.path().join(from).display());
            std::fs::write(
                dir.path().join("report"),
                run(&dir, &stopped, "convert", "baseline", to),
            )
            .unwrap();
            let (server, next) = serve(&dir, to);
            run(&dir, &next, "verify", "report", "");
            (server, next)
        };
        let (converted, url) = recover(&url, source, "original", "converted");
        assert_eq!(before, write(&url, &cfg, "before").await);
        let after = write(&url, &cfg, "after").await;
        assert_ne!(before, after);
        let (_recovered, url) = recover(&url, converted, "converted", "recovered");
        assert_eq!(before, write(&url, &cfg, "before").await);
        assert_eq!(after, write(&url, &cfg, "after").await);
        use memory_mcp::storage::DbClient;
        let mut target = cfg.tenant_db;
        target.url = url;
        let db = memory_mcp::http::registry::SurrealRegistryStore::connect_engine(&target)
            .await
            .unwrap()
            .bind_namespace("tns_private", "memory")
            .await
            .unwrap();
        assert_eq!(
            db.query(
                "SELECT VALUE content FROM episode ORDER BY content",
                None,
                "tns_private"
            )
            .await
            .unwrap(),
            serde_json::json!(["after", "before"])
        );
    }
}

#[tokio::test]
async fn split_inventory_rejects_stray_tenant_on_control_engine() {
    use memory_mcp::http::registry::SurrealRegistryStore;
    use memory_mcp::storage::DbClient;
    let dir = tempfile::tempdir().unwrap();
    let cfg = split_config(&dir);
    let store = SurrealRegistryStore::connect(&cfg.control_db)
        .await
        .unwrap();
    let stray = store
        .privileged_engine()
        .bind_namespace("tns_missing", "memory")
        .await
        .unwrap();
    stray
        .query("DEFINE TABLE episode SCHEMALESS", None, "tns_missing")
        .await
        .unwrap();
    stray.shutdown().await.unwrap();
    drop(stray);
    drop(store);
    let engine = SurrealRegistryStore::connect_engine(&cfg.tenant_db)
        .await
        .unwrap();
    engine
        .bind_namespace("tenant", "tenant")
        .await
        .unwrap()
        .shutdown()
        .await
        .unwrap();
    drop(engine);
    let error = HttpProductionComposition::inspect_agent_storage(&cfg)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("unregistered"), "{error}");
}

fn offline_action(
    url: &str,
    action: &str,
    option: &str,
    file: &std::path::Path,
) -> std::process::Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_memory_mcp_http"));
    cmd.env_clear()
        .envs(binary_env(url))
        .env("MEMORY_LOG_FORMAT", "json")
        .args(["agent-upgrade", action, option])
        .arg(file);
    collect_binary(
        cmd.stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
    )
}

#[test]
fn upgrade_diagnostics_classify_missing_manifest_without_leaking_arguments() {
    let dir = tempfile::tempdir().unwrap();
    let result = offline_action(
        "surrealkv://unused",
        "verify",
        "--manifest",
        &dir.path().join("private-marker"),
    );
    assert!(!result.status.success());
    assert!(result.stdout.is_empty());
    let log = String::from_utf8(result.stderr).unwrap();
    assert!(!log.contains("private-marker"));
    let event: serde_json::Value = serde_json::from_str(log.lines().last().unwrap()).unwrap();
    assert_eq!(event["action"], "verify");
    assert_eq!(event["phase"], "manifest");
    assert_eq!(event["reason"], "manifest_missing");
    assert_eq!(event["status"], "BLOCKED");
    assert!(event["run_id"].is_string());
    assert!(event["duration_ms"].is_number());
}

#[tokio::test]
async fn upgrade_prepare_verifies_legacy_grants_and_readability_in_one_run() {
    use memory_mcp::{http::registry::SurrealRegistryStore, storage::DbClient};
    let dir = tempfile::tempdir().unwrap();
    let cfg = offline_http_fixture(&dir, false).await;
    let engine = SurrealRegistryStore::connect_engine(&cfg.control_db)
        .await
        .unwrap();
    let db = engine.bind_namespace("control", "control").await.unwrap();
    db.query(LEGACY_GRANT_FIXTURE, None, "control")
        .await
        .unwrap();
    let tenant = engine
        .bind_namespace("tns_private", "memory")
        .await
        .unwrap();
    tenant
        .query(
            "DELETE script_migration WHERE script_name='074_recall_handles.surql'",
            None,
            "tns_private",
        )
        .await
        .unwrap();
    tenant.query("CREATE episode:same SET episode_id='episode:same',source_type='document',source_id='old',content='private-marker', t_ingested=time::now(), scope='tns_private',visibility_scope='private',policy_tags=[]",None,"tns_private").await.unwrap();
    db.shutdown().await.unwrap();
    drop((db, tenant, engine));
    let root = dir.path().join("run");
    let result = offline_action(&cfg.control_db.url, "prepare", "--destination", &root);
    let log = String::from_utf8(result.stderr).unwrap();
    assert!(result.status.success(), "{log}");
    let out: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(out["status"], "READY");
    assert!(out["recall_checked"].as_u64().unwrap() >= 1);
    assert!(!format!("{log}{out}").contains("private-marker"));
    assert!(!log.contains("tns_private"));
    let events: Vec<serde_json::Value> = log
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let done = events.last().unwrap();
    assert_eq!(done["status"], "READY");
    assert_eq!(done["run_id"], out["run_id"]);
    assert_eq!(out["withdrawal_reissue_count"], 1);
    assert!(
        events
            .iter()
            .any(|e| e["phase"] == "060_api_key_grants.surql")
    );
    assert!(
        events
            .iter()
            .any(|e| e["phase"] == "074_recall_handles.surql")
    );
    assert!(events.iter().any(|e| e["phase"] == "map_sources"
        && e["status"] == "COMMITTED"
        && e["mapped_rows"] == 1));
    assert!(
        events
            .iter()
            .any(|e| e["previous_phase"] == "schema" && e["previous_phase_ms"].is_number())
    );
    assert!(root.join("backup/LOCK").exists());
    let manifest = root.join("converted.json");
    let url = format!("surrealkv://{}", root.join("converted").display());
    assert!(
        offline_action(&url, "verify", "--manifest", &manifest)
            .status
            .success()
    );
    assert!(
        !offline_action(&cfg.control_db.url, "prepare", "--destination", &root)
            .status
            .success()
    );
}

#[tokio::test]
async fn upgrade_prepare_refuses_orphan_before_reporting_readiness() {
    use memory_mcp::{http::registry::SurrealRegistryStore, storage::DbClient};
    let dir = tempfile::tempdir().unwrap();
    let cfg = offline_http_fixture(&dir, false).await;
    let engine = SurrealRegistryStore::connect_engine(&cfg.control_db)
        .await
        .unwrap();
    let tenant = engine
        .bind_namespace("tns_private", "memory")
        .await
        .unwrap();
    tenant.query("CREATE agent_assertion_projection SET claim_id='claim:private-marker', public_id='claim_orphan'",None,"tns_private").await.unwrap();
    tenant.shutdown().await.unwrap();
    drop((tenant, engine));
    let root = dir.path().join("run");
    let result = offline_action(&cfg.control_db.url, "prepare", "--destination", &root);
    assert!(!result.status.success());
    let log = String::from_utf8(result.stderr).unwrap();
    assert!(!log.contains("private-marker"));
    let event: serde_json::Value = serde_json::from_str(log.lines().last().unwrap()).unwrap();
    assert_eq!(event["status"], "BLOCKED");
    assert_eq!(event["step"], "rehearse");
    assert_eq!(event["reason"], "orphaned_identity");
    assert_eq!(event["tenant_index"], 1);
    assert!(!root.join("ready.json").exists());
    assert!(!root.join("converted").exists());
    assert!(root.join("backup/LOCK").is_file());
}
