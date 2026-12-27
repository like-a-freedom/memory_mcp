#![cfg(feature = "eval-support")]

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use memory_mcp::config::{EmbeddingConfig, SurrealConfigBuilder, build_embedding_signature};
use memory_mcp::knowledge::queries::FACT_TEMPORAL_FIELDS;
use memory_mcp::storage::{DbClient, SurrealDbClient};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Mutex;
use tokio::task::JoinHandle;
use tokio::time::timeout;

const NAMESPACE: &str = "org";
const DATABASE: &str = "memory";
const FACT_ID: &str = "fact:cli-dimension-transition";
const MODEL: &str = "text-embedding-3-small";
const FIXTURE_DATA_DIR_ENV: &str = "MEMORY_MCP_TEST_REEMBED_DATA_DIR";
const FIXTURE_DIMENSION_ENV: &str = "MEMORY_MCP_TEST_REEMBED_DIMENSION";

static DIMENSION_TRANSITION_GATE: Mutex<()> = Mutex::const_new(());

fn storage_config(data_dir: &Path, dimension: usize) -> memory_mcp::config::SurrealConfig {
    SurrealConfigBuilder::new()
        .db_name(DATABASE)
        .namespace(NAMESPACE)
        .credentials("root", "root")
        .embedded(true)
        .data_dir(data_dir.display().to_string())
        .embedding_config(EmbeddingConfig {
            dimension_override: Some(dimension),
            ..EmbeddingConfig::default()
        })
        .build()
        .expect("build isolated RocksDB fixture config")
}

async fn seed_stale_fact(data_dir: &Path, dimension: usize) {
    let db = SurrealDbClient::connect(&storage_config(data_dir, dimension))
        .await
        .expect("connect isolated RocksDB fixture");
    db.apply_migrations(NAMESPACE)
        .await
        .expect("apply fixture migrations");
    // A real store records its v4 provenance on first start, and startup
    // refuses an existing database that lacks the record. This fixture seeds
    // through the client directly, so record the same durable value here.
    db.query(
        "CREATE ONLY memory_v4_maintenance_provenance:current CONTENT { provenance: 'fresh_v4' };",
        None,
        NAMESPACE,
    )
    .await
    .expect("record v4 provenance for the fixture store");
    let now = chrono::Utc::now();
    let content =
        if std::env::var("MEMORY_MCP_TEST_RECOVERY_CASE").as_deref() == Ok("nvidia_punctuation") {
            "A note about data: an ordinary field"
        } else {
            "CLI reembed transition fixture"
        };
    DbClient::create(
        &db,
        FACT_ID,
        json!({
            "fact_id": FACT_ID,
            "fact_type": "note",
            "content": content,
            "quote": content,
            "source_episode": "episode:cli-reembed-fixture",
            "t_valid": now,
            "t_ingested": now,
            "confidence": 0.9,
            "index_keys": [],
            "access_count": 0,
            "entity_links": [],
            "scope": NAMESPACE,
            "policy_tags": [],
            "provenance": {"source_episode": "episode:cli-reembed-fixture"},
            "embedding": vec![0.125_f64; dimension],
            "embedding_provider": "legacy-provider",
            "embedding_model": "legacy-model",
            "embedding_dimension": dimension,
            "embedding_signature": "embsig:old-cli-fixture",
            "embedding_updated_at": now,
        }),
        NAMESPACE,
        FACT_TEMPORAL_FIELDS,
    )
    .await
    .expect("seed stale fact at its declared source width");
    if let Ok(case) = std::env::var("MEMORY_MCP_TEST_RECOVERY_CASE") {
        let status = if case == "ready" { "ready" } else { "failed" };
        let extra = match case.as_str() {
            "missing_other_index" => "REMOVE INDEX fact_t_valid ON TABLE fact;",
            "missing_migration" => "DELETE script_migration:006_simplified_search_redesign_surql;",
            "locked" => "CREATE ONLY memory_schema_reembed_lock:singleton SET owner = 'prior';",
            _ => "",
        };
        let sql = format!(
            "REMOVE INDEX fact_embedding_hnsw ON TABLE fact; UPSERT embedding_state:fact SET status = '{status}', updated_at = time::now(); {extra}"
        );
        db.query(&sql, None, NAMESPACE)
            .await
            .expect("simulate interrupted reembedding");
    }
    drop(db);
}

#[tokio::test]
async fn cli_recovers_nvidia_screening_false_positive_and_rebuilds_search() {
    let _gate = DIMENSION_TRANSITION_GATE.lock().await;
    let temp = tempfile::tempdir().expect("isolated database");
    seed_recovery_case(temp.path(), "nvidia_punctuation").await;
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("listener");
    let endpoint = format!("http://{}/v1", listener.local_addr().expect("address"));
    let observed = Arc::new(Mutex::new(Vec::new()));
    let requests = observed.clone();
    let server = tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let (request, offset) = read_request(&mut stream).await.expect("read");
            let body: Value = serde_json::from_slice(&request[offset..]).expect("JSON");
            let input = body["input"].as_str().expect("input").to_string();
            requests.lock().await.push(input.clone());
            let (status, body) = if input.contains("data: ") {
                (
                    "422 Unprocessable Entity",
                    json!({"error":{"message":"input rejected by content safety screening"}}),
                )
            } else {
                ("200 OK", json!({"data":[{"embedding":vec![1.0; 2048]}]}))
            };
            let body = body.to_string();
            let response = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream
                .write_all(response.as_bytes())
                .await
                .expect("response");
        }
    });
    let path = temp.path().to_path_buf();
    let url = endpoint.clone();
    let model = "nvidia/nemotron-3.5-embed-1b";
    let output =
        tokio::task::spawn_blocking(move || run_reembed_cli_blocking(&path, &url, 2048, model))
            .await
            .expect("CLI worker");
    server.abort();
    assert!(
        output.status.success(),
        "CLI failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let requests = observed.lock().await;
    assert!(
        requests
            .iter()
            .any(|s| s.contains("data: an ordinary field"))
    );
    assert!(
        requests
            .iter()
            .any(|s| s.contains("data : an ordinary field"))
    );
    drop(requests);
    let db = SurrealDbClient::connect(&storage_config(temp.path(), 384))
        .await
        .expect("reopen");
    let fact = db
        .select_one(FACT_ID, NAMESPACE)
        .await
        .expect("read")
        .expect("fact");
    assert_eq!(fact["content"], "A note about data: an ordinary field");
    assert_eq!(
        fact["embedding_signature"],
        build_embedding_signature("openai-compatible", Some(model), Some(&endpoint), 2048)
    );
    assert_eq!(fact["embedding"].as_array().map(Vec::len), Some(2048));
    assert_eq!(declared_index_dimension(&db).await, Some(2048));
    let state = db
        .select_one("embedding_state:fact", NAMESPACE)
        .await
        .expect("state")
        .expect("state row");
    assert_eq!(state["status"], "ready");
    let hits = db
        .query(
            "SELECT fact_id FROM fact WHERE embedding <|1, 16|> $query_vec",
            Some(json!({"query_vec": vec![1.0 / (2048.0_f64).sqrt(); 2048]})),
            NAMESPACE,
        )
        .await
        .expect("search");
    assert!(hits.to_string().contains(FACT_ID));
}

async fn read_request(stream: &mut TcpStream) -> Result<(Vec<u8>, usize), String> {
    let mut request = Vec::new();
    let mut chunk = [0_u8; 4096];
    loop {
        if let Some(header_end) = request
            .array_windows::<4>()
            .position(|window| window == b"\r\n\r\n")
        {
            let headers = String::from_utf8_lossy(&request[..header_end]);
            let content_length = headers
                .lines()
                .find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("content-length")
                        .then(|| value.trim().parse::<usize>().ok())
                        .flatten()
                })
                .ok_or_else(|| "embedding request omitted Content-Length".to_string())?;
            if request.len() >= header_end + 4 + content_length {
                return Ok((request, header_end + 4));
            }
        }

        let read = stream
            .read(&mut chunk)
            .await
            .map_err(|error| format!("read embedding request: {error}"))?;
        if read == 0 {
            return Err("embedding request closed before its body arrived".to_string());
        }
        request.extend_from_slice(&chunk[..read]);
    }
}

async fn spawn_embedding_endpoint(
    dimension: usize,
) -> (String, Arc<Mutex<Vec<Value>>>, JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind test-only embedding endpoint");
    let address = listener.local_addr().expect("read local endpoint address");
    let requests = Arc::new(Mutex::new(Vec::new()));
    let observed_requests = requests.clone();
    let server = tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = timeout(Duration::from_mins(2), listener.accept())
                .await
                .expect("bounded wait for local provider request")
            else {
                break;
            };
            let Ok((request, body_start)) = read_request(&mut stream).await else {
                continue;
            };
            let header_end = request
                .array_windows::<4>()
                .position(|window| window == b"\r\n\r\n")
                .expect("request headers are terminated");
            let headers = String::from_utf8_lossy(&request[..header_end]);
            let content_length = headers
                .lines()
                .find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("content-length")
                        .then(|| value.trim().parse::<usize>().ok())
                        .flatten()
                })
                .expect("request body length was checked by read_request");
            let body =
                serde_json::from_slice::<Value>(&request[body_start..body_start + content_length])
                    .expect("provider sends JSON");
            observed_requests.lock().await.push(body);

            let response_body = json!({
                "object": "list",
                "model": MODEL,
                "data": [{"object": "embedding", "index": 0, "embedding": vec![0.25_f64; dimension]}]
            })
            .to_string();
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                response_body.len(),
                response_body
            );
            if stream.write_all(response.as_bytes()).await.is_err() {
                break;
            }
        }
    });
    (format!("http://{address}/v1"), requests, server)
}

fn run_bounded_child(mut command: Command) -> Output {
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn bounded test child process");
    let mut stdout = child.stdout.take().expect("capture child stdout");
    let mut stderr = child.stderr.take().expect("capture child stderr");
    let stdout_reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut stdout, &mut bytes).expect("read child stdout");
        bytes
    });
    let stderr_reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut stderr, &mut bytes).expect("read child stderr");
        bytes
    });

    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < Duration::from_mins(2) => {
                std::thread::park_timeout(Duration::from_millis(25));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                panic!("reembed CLI subprocess exceeded its 120-second deadline");
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                panic!("poll reembed CLI subprocess: {error}");
            }
        }
    };
    Output {
        status,
        stdout: stdout_reader.join().expect("stdout reader completed"),
        stderr: stderr_reader.join().expect("stderr reader completed"),
    }
}

fn seed_stale_fact_in_child_blocking(data_dir: &Path, dimension: usize) -> Output {
    let mut command =
        Command::new(std::env::current_exe().expect("locate integration test binary"));
    command
        .env_clear()
        .env(FIXTURE_DATA_DIR_ENV, data_dir)
        .env(FIXTURE_DIMENSION_ENV, dimension.to_string())
        .arg("--exact")
        .arg("seed_stale_fact_in_isolated_process")
        .arg("--ignored")
        .arg("--no-capture");
    run_bounded_child(command)
}

async fn seed_recovery_case(path: &Path, case: &str) {
    let path = path.to_path_buf();
    let case = case.to_string();
    let seed = tokio::task::spawn_blocking(move || {
        let mut command = Command::new(std::env::current_exe().expect("test binary"));
        command
            .env_clear()
            .env(FIXTURE_DATA_DIR_ENV, path)
            .env(FIXTURE_DIMENSION_ENV, "384")
            .env("MEMORY_MCP_TEST_RECOVERY_CASE", case)
            .args([
                "--exact",
                "seed_stale_fact_in_isolated_process",
                "--ignored",
                "--no-capture",
            ]);
        run_bounded_child(command)
    })
    .await
    .expect("seed worker");
    assert!(
        seed.status.success(),
        "{}",
        String::from_utf8_lossy(&seed.stderr)
    );
}

#[tokio::test]
async fn cli_recovers_failed_reembedding_with_missing_index() {
    let _gate = DIMENSION_TRANSITION_GATE.lock().await;
    let temp = tempfile::tempdir().expect("isolated database");
    seed_recovery_case(temp.path(), "failed").await;
    let (endpoint, _, server) = spawn_embedding_endpoint(2048).await;
    let output = run_reembed_cli(temp.path(), &endpoint, 2048).await;
    server.abort();
    assert!(
        output.status.success(),
        "CLI failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let db = SurrealDbClient::connect(&storage_config(temp.path(), 384))
        .await
        .expect("reopen");
    let fact = db
        .select_one(FACT_ID, NAMESPACE)
        .await
        .expect("read")
        .expect("fact");
    assert_eq!(
        fact["embedding_signature"],
        build_embedding_signature("openai-compatible", Some(MODEL), Some(&endpoint), 2048)
    );
    assert_eq!(fact["embedding"].as_array().map(Vec::len), Some(2048));
    assert_eq!(declared_index_dimension(&db).await, Some(2048));
    let state = db
        .select_one("embedding_state:fact", NAMESPACE)
        .await
        .expect("read state")
        .expect("state");
    assert_eq!(state["status"], "ready");
    let hits = db
        .query(
            "SELECT fact_id FROM fact WHERE embedding <|1, 16|> $query_vec",
            Some(json!({"query_vec": vec![1.0 / (2048.0_f64).sqrt(); 2048]})),
            NAMESPACE,
        )
        .await
        .expect("query rebuilt HNSW index");
    assert!(
        hits.to_string().contains(FACT_ID),
        "rebuilt index must return the fact: {hits}"
    );
}

#[tokio::test]
async fn cli_retries_a_real_provider_failure_and_restores_search() {
    let _gate = DIMENSION_TRANSITION_GATE.lock().await;
    let temp = tempfile::tempdir().expect("isolated database");
    seed_stale_fact_from_child(temp.path(), 384).await;
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("failure endpoint");
    let address = listener.local_addr().expect("address");
    let failing_server = tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let _ = read_request(&mut stream).await;
            let body = r#"{"error":{"message":"fixture failure"}}"#;
            let response = format!(
                "HTTP/1.1 400 Bad Request\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = stream.write_all(response.as_bytes()).await;
        }
    });
    let failed = run_reembed_cli(temp.path(), &format!("http://{address}/v1"), 2048).await;
    failing_server.abort();
    assert!(
        !failed.status.success(),
        "provider failure must fail the CLI"
    );
    let (endpoint, _, server) = spawn_embedding_endpoint(2048).await;
    let recovered = run_reembed_cli(temp.path(), &endpoint, 2048).await;
    server.abort();
    assert!(
        recovered.status.success(),
        "recovery failed: {}{}",
        String::from_utf8_lossy(&recovered.stdout),
        String::from_utf8_lossy(&recovered.stderr)
    );
    let db = SurrealDbClient::connect(&storage_config(temp.path(), 384))
        .await
        .expect("reopen");
    let fact = db
        .select_one(FACT_ID, NAMESPACE)
        .await
        .expect("read fact")
        .expect("fact");
    assert_eq!(
        fact["embedding_signature"],
        build_embedding_signature("openai-compatible", Some(MODEL), Some(&endpoint), 2048)
    );
    assert_eq!(declared_index_dimension(&db).await, Some(2048));
    let state = db
        .select_one("embedding_state:fact", NAMESPACE)
        .await
        .expect("read state")
        .expect("state");
    assert_eq!(state["status"], "ready");
    let hits = db
        .query(
            "SELECT fact_id FROM fact WHERE embedding <|1, 16|> $query_vec",
            Some(json!({"query_vec": vec![1.0 / (2048.0_f64).sqrt(); 2048]})),
            NAMESPACE,
        )
        .await
        .expect("ANN search");
    assert!(hits.to_string().contains(FACT_ID));
}

async fn assert_recovery_refused(case: &str, expected: &str) {
    let _gate = DIMENSION_TRANSITION_GATE.lock().await;
    let temp = tempfile::tempdir().expect("isolated database");
    seed_recovery_case(temp.path(), case).await;
    let (endpoint, requests, server) = spawn_embedding_endpoint(2048).await;
    let output = run_reembed_cli(temp.path(), &endpoint, 2048).await;
    server.abort();
    let combined = format!(
        "{} {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!output.status.success(), "unexpected success: {combined}");
    assert!(
        combined.contains(expected),
        "missing {expected:?}: {combined}"
    );
    assert!(
        requests.lock().await.is_empty(),
        "provider must not be called"
    );
}

#[tokio::test]
async fn cli_recovery_rejects_other_missing_index() {
    assert_recovery_refused("missing_other_index", "fact_t_valid").await;
}

#[tokio::test]
async fn cli_recovery_rejects_missing_migration() {
    assert_recovery_refused("missing_migration", "006_simplified_search_redesign").await;
}

#[tokio::test]
async fn cli_recovery_does_not_steal_catalog_lock() {
    assert_recovery_refused("locked", "database lock").await;
}

#[tokio::test]
async fn cli_recovery_rejects_ready_state_with_missing_index() {
    assert_recovery_refused("ready", "fact_embedding_hnsw").await;
}

#[tokio::test]
#[ignore = "requires isolated loopback SurrealDB 4"]
async fn remote_v4_cli_recovers_after_explicit_lock_recovery() {
    let url = std::env::var("SURREALDB_URL").expect("loopback database URL");
    assert!(url.starts_with("ws://127.0.0.1:"));
    let namespace = format!(
        "cli_recovery_{}",
        chrono::Utc::now().timestamp_nanos_opt().expect("timestamp")
    );
    let mut config = memory_mcp::config::SurrealConfig::from_env().expect("remote config");
    config.namespace = memory_mcp::config::ActiveNamespace::new(&namespace).expect("namespace");
    config.db_name = namespace.clone();
    let db = SurrealDbClient::connect(&config)
        .await
        .expect("remote database");
    db.query("DEFINE TABLE upgrade_fixture SCHEMALESS", None, &namespace)
        .await
        .expect("existing database");
    let run_maintenance = |recover: bool| {
        let namespace = namespace.clone();
        let url = url.clone();
        tokio::task::spawn_blocking(move || {
            let mut cmd = Command::new(env!("CARGO_BIN_EXE_memory_mcp"));
            cmd.env_clear()
                .env("SURREALDB_URL", url)
                .env("SURREALDB_EMBEDDED", "false")
                .env("SURREALDB_NAMESPACE", &namespace)
                .env("SURREALDB_DB_NAME", &namespace)
                .env("SURREALDB_USERNAME", "codex_test")
                .env("SURREALDB_PASSWORD", "codex_local_only")
                .env("SURREALDB_ALLOW_REMOTE_V4_INDEX_REBUILD", "true")
                .args(["surrealdb-v4-maintenance", "--role", "primary"]);
            if recover {
                cmd.args([
                    "--recover-ambiguous",
                    "--confirm-no-prior-submitter-can-resume",
                ]);
            }
            run_bounded_child(cmd)
        })
    };
    let initial = run_maintenance(false).await.expect("maintenance worker");
    assert!(
        initial.status.success(),
        "{}{}",
        String::from_utf8_lossy(&initial.stdout),
        String::from_utf8_lossy(&initial.stderr)
    );
    let now = chrono::Utc::now();
    DbClient::create(&db, FACT_ID, json!({"fact_id": FACT_ID, "fact_type": "note", "content": "CLI recovery fixture", "quote": "CLI recovery fixture", "source_episode": "episode:fixture", "t_valid": now, "t_ingested": now, "confidence": 0.9, "index_keys": [], "access_count": 0, "entity_links": [], "scope": namespace, "policy_tags": [], "provenance": {"source_episode": "episode:fixture"}, "embedding": vec![0.125_f64; 1536], "embedding_provider": "old", "embedding_model": "old", "embedding_dimension": 1536, "embedding_signature": "old", "embedding_updated_at": now}), &namespace, FACT_TEMPORAL_FIELDS).await.expect("seed stale fact");
    db.query("REMOVE INDEX fact_embedding_hnsw ON TABLE fact; UPSERT embedding_state:fact SET status = 'rebuilding', updated_at = time::now(); CREATE ONLY memory_schema_reembed_lock:singleton SET owner = 'stopped';", None, &namespace).await.expect("simulate interruption");
    let recovered = run_maintenance(true).await.expect("recovery worker");
    assert!(!recovered.status.success(), "catalog reports missing index");
    assert!(
        db.select_one("memory_schema_reembed_lock:singleton", &namespace)
            .await
            .expect("read lock")
            .is_none()
    );
    let (endpoint, _, server) = spawn_embedding_endpoint(2048).await;
    let target_url = url.clone();
    let target_namespace = namespace.clone();
    let target_endpoint = endpoint.clone();
    let output = tokio::task::spawn_blocking(move || {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_memory_mcp"));
        cmd.env_clear()
            .env("SURREALDB_URL", target_url)
            .env("SURREALDB_EMBEDDED", "false")
            .env("SURREALDB_NAMESPACE", &target_namespace)
            .env("SURREALDB_DB_NAME", &target_namespace)
            .env("SURREALDB_USERNAME", "codex_test")
            .env("SURREALDB_PASSWORD", "codex_local_only")
            .env("SURREALDB_ALLOW_REMOTE_V4_INDEX_REBUILD", "true")
            .env("SURREALDB_EMBEDDING_DIMENSION", "2048")
            .env("EMBEDDINGS_ENABLED", "true")
            .env("EMBEDDINGS_PROVIDER", "openai-compatible")
            .env("EMBEDDINGS_MODEL", MODEL)
            .env("EMBEDDINGS_BASE_URL", target_endpoint)
            .env("EMBEDDINGS_API_KEY", "test-only")
            .env("NER_EXTRACTOR", "anno")
            .args(["reembed", "--max-failures", "0"]);
        run_bounded_child(cmd)
    })
    .await
    .expect("CLI worker");
    server.abort();
    assert!(
        output.status.success(),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let fact = db
        .select_one(FACT_ID, &namespace)
        .await
        .expect("read fact")
        .expect("fact");
    assert_eq!(
        fact["embedding_signature"],
        build_embedding_signature("openai-compatible", Some(MODEL), Some(&endpoint), 2048)
    );
    assert_eq!(fact["embedding"].as_array().map(Vec::len), Some(2048));
    let state = db
        .select_one("embedding_state:fact", &namespace)
        .await
        .expect("state")
        .expect("state exists");
    assert_eq!(state["status"], "ready");
    let info = db
        .query("INFO FOR TABLE fact", None, &namespace)
        .await
        .expect("index info");
    assert!(info.to_string().contains("DIMENSION 2048"));
    let hits = db
        .query(
            "SELECT fact_id FROM fact WHERE embedding <|1, 16|> $query_vec",
            Some(json!({"query_vec": vec![1.0 / (2048.0_f64).sqrt(); 2048]})),
            &namespace,
        )
        .await
        .expect("ANN search");
    assert!(hits.to_string().contains(FACT_ID));
}

async fn seed_stale_fact_from_child(data_dir: &Path, dimension: usize) {
    let data_dir = data_dir.to_path_buf();
    let output = tokio::task::spawn_blocking(move || {
        seed_stale_fact_in_child_blocking(&data_dir, dimension)
    })
    .await
    .expect("bounded fixture process worker completes");
    assert!(
        output.status.success(),
        "fixture seeding process failed; stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn run_reembed_cli_blocking(
    data_dir: &Path,
    endpoint: &str,
    target_dimension: usize,
    model: &str,
) -> Output {
    let home = data_dir.join("home");
    std::fs::create_dir_all(&home).expect("create isolated child home");
    let mut command = Command::new(env!("CARGO_BIN_EXE_memory_mcp"));
    command
        .env_clear()
        .env("HOME", home)
        .env("RUST_LOG", "warn")
        .env("SURREALDB_EMBEDDED", "true")
        .env("SURREALDB_DATA_DIR", data_dir)
        .env("SURREALDB_DB_NAME", DATABASE)
        .env("SURREALDB_NAMESPACE", NAMESPACE)
        .env("SURREALDB_USERNAME", "root")
        .env("SURREALDB_PASSWORD", "root")
        .env(
            "SURREALDB_EMBEDDING_DIMENSION",
            target_dimension.to_string(),
        )
        .env("EMBEDDINGS_ENABLED", "true")
        .env("EMBEDDINGS_PROVIDER", "openai-compatible")
        .env("EMBEDDINGS_MODEL", model)
        .env("EMBEDDINGS_BASE_URL", endpoint)
        .env("EMBEDDINGS_API_KEY", "test-only")
        .env("EMBEDDINGS_AUTO_RECOVERY", "false")
        .env("EMBEDDINGS_TIMEOUT_SECS", "5")
        .env("NER_EXTRACTOR", "anno")
        .arg("reembed")
        .arg("--max-failures")
        .arg("0");
    run_bounded_child(command)
}

async fn run_reembed_cli(data_dir: &Path, endpoint: &str, target_dimension: usize) -> Output {
    let data_dir = data_dir.to_path_buf();
    let endpoint = endpoint.to_string();
    tokio::task::spawn_blocking(move || {
        run_reembed_cli_blocking(&data_dir, &endpoint, target_dimension, MODEL)
    })
    .await
    .expect("bounded CLI process worker completes")
}

#[tokio::test]
async fn cli_reembed_uses_passage_for_nvidia_model() {
    let _gate = DIMENSION_TRANSITION_GATE.lock().await;
    let temp_dir = tempfile::tempdir().expect("isolated CLI RocksDB root");
    seed_stale_fact_from_child(temp_dir.path(), 384).await;
    let (endpoint, requests, server) = spawn_embedding_endpoint(384).await;
    let path = temp_dir.path().to_path_buf();
    let url = endpoint.clone();
    let model = "nvidia/nemotron-3.5-embed-1b";
    let output =
        tokio::task::spawn_blocking(move || run_reembed_cli_blocking(&path, &url, 384, model))
            .await
            .expect("CLI worker");
    server.abort();
    assert!(
        output.status.success(),
        "CLI reembed failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let captured = requests.lock().await;
    assert_eq!(captured.len(), 1);
    assert_eq!(captured[0]["input_type"], "passage");
    drop(captured);
    let db = SurrealDbClient::connect(&storage_config(temp_dir.path(), 384))
        .await
        .expect("reopen database");
    let fact = db
        .select_one(FACT_ID, NAMESPACE)
        .await
        .expect("read fact")
        .expect("fact exists");
    assert_eq!(
        fact["embedding_signature"],
        build_embedding_signature("openai-compatible", Some(model), Some(&endpoint), 384)
    );
}

async fn declared_index_dimension(db: &SurrealDbClient) -> Option<usize> {
    let raw = db
        .query("INFO FOR TABLE fact", None, NAMESPACE)
        .await
        .expect("read persisted fact-index definition");
    let record = raw.as_array()?.first()?;
    let define = record
        .get("indexes")?
        .get("fact_embedding_hnsw")?
        .as_str()?;
    let after = &define[define.find("DIMENSION ")? + "DIMENSION ".len()..];
    let width: String = after.chars().take_while(char::is_ascii_digit).collect();
    width.parse().ok()
}

async fn assert_cli_dimension_transition(from: usize, to: usize) {
    let _gate = DIMENSION_TRANSITION_GATE.lock().await;
    let temp_dir = tempfile::tempdir().expect("isolated CLI RocksDB root");
    seed_stale_fact_from_child(temp_dir.path(), from).await;
    let (endpoint, requests, server) = spawn_embedding_endpoint(to).await;

    let output = run_reembed_cli(temp_dir.path(), &endpoint, to).await;
    server.abort();
    let _ = server.await;
    assert!(
        output.status.success(),
        "CLI reembed from {from} to {to} failed; stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let observed_requests = requests.lock().await.clone();
    assert_eq!(
        observed_requests.len(),
        1,
        "the explicit dimension override avoids a startup probe; only reembed calls the provider"
    );
    assert_eq!(observed_requests[0]["model"], MODEL);
    assert_eq!(
        observed_requests[0]["input"],
        "note\nCLI reembed transition fixture\nCLI reembed transition fixture"
    );

    let db = SurrealDbClient::connect(&storage_config(temp_dir.path(), from))
        .await
        .expect("reopen persisted RocksDB after the child process exits");
    let fact = db
        .select_one(FACT_ID, NAMESPACE)
        .await
        .expect("read persisted fact")
        .expect("fact remains durable");
    assert_eq!(fact["embedding"].as_array().map(Vec::len), Some(to));
    let first_value = fact["embedding"]
        .as_array()
        .and_then(|vector| vector[0].as_f64());
    let expected_normalized_value = 1.0 / (to as f64).sqrt();
    assert!(first_value.is_some_and(|value| (value - expected_normalized_value).abs() < 1e-12));
    assert_eq!(fact["embedding_dimension"], to);
    assert_eq!(
        fact["embedding_signature"],
        build_embedding_signature("openai-compatible", Some(MODEL), Some(&endpoint), to)
    );
    assert_eq!(fact["embedding_provider"], "openai-compatible");
    assert_eq!(fact["embedding_model"], MODEL);
    assert_eq!(declared_index_dimension(&db).await, Some(to));

    let job = db
        .select_one("embedding_job:fact_reembed", NAMESPACE)
        .await
        .expect("read durable CLI reembed job")
        .expect("CLI reembed job is persisted");
    assert_eq!(job["status"], "completed");
    assert_eq!(
        job["namespace_progress"][NAMESPACE]["last_completed_fact_id"],
        FACT_ID
    );
}

#[tokio::test]
#[ignore = "fixture seeding runs separately so the CLI can acquire the RocksDB lock"]
async fn seed_stale_fact_in_isolated_process() {
    let data_dir = PathBuf::from(
        std::env::var_os(FIXTURE_DATA_DIR_ENV).expect("fixture process data directory"),
    );
    let dimension = std::env::var(FIXTURE_DIMENSION_ENV)
        .expect("fixture process embedding dimension")
        .parse::<usize>()
        .expect("fixture dimension is an integer");
    seed_stale_fact(&data_dir, dimension).await;
}

#[tokio::test]
async fn cli_reembed_384_to_2048_rewrites_vector_and_index() {
    assert_cli_dimension_transition(384, 2048).await;
}

#[tokio::test]
async fn cli_reembed_2048_to_384_rewrites_vector_and_index() {
    assert_cli_dimension_transition(2048, 384).await;
}

#[tokio::test]
async fn cli_reembed_1536_to_3072_rewrites_vector_and_index() {
    assert_cli_dimension_transition(1536, 3072).await;
}

#[tokio::test]
async fn cli_reembed_changes_signature_at_768() {
    assert_cli_dimension_transition(768, 768).await;
}

#[tokio::test]
async fn nvidia_remote_provider_sends_passage_and_query_roles() {
    use memory_mcp::config::EmbeddingProviderKind;
    let (endpoint, requests, server) = spawn_embedding_endpoint(3).await;
    let config = EmbeddingConfig {
        provider: EmbeddingProviderKind::OpenAiCompatible,
        base_url: Some(endpoint),
        model: Some("nvidia/nemotron-3.5-embed-1b".into()),
        dimension_override: Some(3),
        ..Default::default()
    };
    let provider =
        memory_mcp::eval_support::retrieval::create_eval_embedding_provider(&config, "/tmp")
            .await
            .expect("resolve provider")
            .provider;
    provider.embed("stored passage").await.expect("passage");
    provider
        .embed_query("search question")
        .await
        .expect("query");
    let captured = requests.lock().await;
    assert_eq!(captured.len(), 2);
    assert_eq!(captured[0]["input_type"], "passage");
    assert_eq!(captured[1]["input_type"], "query");
    server.abort();
}

#[tokio::test]
async fn ordinary_remote_provider_omits_input_type() {
    use memory_mcp::config::EmbeddingProviderKind;
    let (endpoint, requests, server) = spawn_embedding_endpoint(3).await;
    let config = EmbeddingConfig {
        provider: EmbeddingProviderKind::OpenAiCompatible,
        base_url: Some(endpoint),
        model: Some("text-embedding-3-small".into()),
        dimension_override: Some(3),
        ..Default::default()
    };
    let provider =
        memory_mcp::eval_support::retrieval::create_eval_embedding_provider(&config, "/tmp")
            .await
            .expect("resolve provider")
            .provider;
    provider
        .embed_query("search question")
        .await
        .expect("query");
    assert!(requests.lock().await[0].get("input_type").is_none());
    server.abort();
}

#[tokio::test]
async fn nvidia_preflight_sends_passage() {
    use memory_mcp::config::EmbeddingProviderKind;
    let (endpoint, requests, server) = spawn_embedding_endpoint(3).await;
    let config = EmbeddingConfig {
        provider: EmbeddingProviderKind::OpenAiCompatible,
        base_url: Some(endpoint),
        model: Some("nvidia/nemotron-3.5-embed-1b".into()),
        ..Default::default()
    };
    memory_mcp::eval_support::retrieval::create_eval_embedding_provider(&config, "/tmp")
        .await
        .expect("resolve provider");
    assert_eq!(requests.lock().await[0]["input_type"], "passage");
    server.abort();
}

#[tokio::test]
async fn unknown_model_requiring_input_type_is_detected_automatically() {
    use memory_mcp::config::EmbeddingProviderKind;
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("listener");
    let address = listener.local_addr().expect("address");
    let requests = Arc::new(Mutex::new(Vec::new()));
    let observed = requests.clone();
    let server = tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let Ok((request, body_start)) = read_request(&mut stream).await else {
                continue;
            };
            let body: Value = serde_json::from_slice(&request[body_start..]).expect("request JSON");
            let missing = body.get("input_type").is_none();
            observed.lock().await.push(body);
            let (status, response) = if missing {
                (
                    "422 Unprocessable Entity",
                    json!({"detail":[{"loc":["body","input_type"],"type":"missing"}]}),
                )
            } else {
                ("200 OK", json!({"data":[{"embedding":[0.1,0.2,0.3]}]}))
            };
            let response = response.to_string();
            let wire = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}",
                response.len()
            );
            stream
                .write_all(wire.as_bytes())
                .await
                .expect("send response");
        }
    });
    let config = EmbeddingConfig {
        provider: EmbeddingProviderKind::OpenAiCompatible,
        base_url: Some(format!("http://{address}/v1")),
        model: Some("unknown-model".into()),
        dimension_override: Some(3),
        ..Default::default()
    };
    let resolved =
        memory_mcp::eval_support::retrieval::create_eval_embedding_provider(&config, "/tmp")
            .await
            .expect("detect required input_type");
    resolved.provider.embed("document").await.expect("document");
    resolved
        .provider
        .embed_query("question")
        .await
        .expect("query");
    let captured = requests.lock().await;
    assert!(captured[0].get("input_type").is_none());
    assert_eq!(captured[1]["input_type"], "passage");
    assert_eq!(captured[2]["input_type"], "query");
    assert_eq!(captured[3]["input_type"], "passage");
    assert_eq!(captured[4]["input_type"], "query");
    assert_ne!(
        resolved.signature,
        build_embedding_signature(
            "openai-compatible",
            Some("unknown-model"),
            config.base_url.as_deref(),
            3
        )
    );
    server.abort();
}

async fn assert_probe_does_not_retry(status: &str, response: Value) {
    use memory_mcp::config::EmbeddingProviderKind;
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("listener");
    let address = listener.local_addr().expect("address");
    let status = status.to_owned();
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.expect("probe");
        let (_, _) = read_request(&mut stream).await.expect("request");
        let body = response.to_string();
        let wire = format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(wire.as_bytes()).await.expect("response");
        timeout(Duration::from_millis(250), listener.accept())
            .await
            .is_err()
    });
    let config = EmbeddingConfig {
        provider: EmbeddingProviderKind::OpenAiCompatible,
        base_url: Some(format!("http://{address}/v1")),
        model: Some("unknown-model".into()),
        dimension_override: Some(3),
        ..Default::default()
    };
    assert!(
        memory_mcp::eval_support::retrieval::create_eval_embedding_provider(&config, "/tmp")
            .await
            .is_err()
    );
    assert!(
        server.await.expect("server completed"),
        "unexpected contract retry"
    );
}

#[tokio::test]
async fn authentication_failure_does_not_trigger_contract_retry() {
    assert_probe_does_not_retry(
        "401 Unauthorized",
        json!({"error":{"param":"input_type","code":"missing"}}),
    )
    .await;
}

#[tokio::test]
async fn unrelated_validation_failure_does_not_trigger_contract_retry() {
    assert_probe_does_not_retry(
        "422 Unprocessable Entity",
        json!({"detail":[{"loc":["body","model"],"type":"missing","msg":"input_type"}]}),
    )
    .await;
}

#[tokio::test]
async fn incompatible_passage_and_query_dimensions_reject_the_model() {
    use memory_mcp::config::EmbeddingProviderKind;
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("listener");
    let address = listener.local_addr().expect("address");
    let server = tokio::spawn(async move {
        for index in 0..3 {
            let (mut stream, _) = listener.accept().await.expect("probe");
            let (_, _) = read_request(&mut stream).await.expect("request");
            let (status, body) = match index {
                0 => (
                    "400 Bad Request",
                    json!({"error":{"param":"input_type","code":"missing_required_parameter"}}),
                ),
                1 => ("200 OK", json!({"data":[{"embedding":[0.1,0.2,0.3]}]})),
                _ => ("200 OK", json!({"data":[{"embedding":[0.1,0.2]}]})),
            };
            let body = body.to_string();
            let wire = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(wire.as_bytes()).await.expect("response");
        }
    });
    let config = EmbeddingConfig {
        provider: EmbeddingProviderKind::OpenAiCompatible,
        base_url: Some(format!("http://{address}/v1")),
        model: Some("unknown-model".into()),
        dimension_override: Some(3),
        ..Default::default()
    };
    let result =
        memory_mcp::eval_support::retrieval::create_eval_embedding_provider(&config, "/tmp").await;
    assert!(
        result.is_err(),
        "different passage and query widths must be rejected"
    );
    server.await.expect("server completed");
}
