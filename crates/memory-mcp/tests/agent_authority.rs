#![cfg(all(feature = "streamable-http", feature = "test-fixtures"))]

#[path = "common/issuance.rs"]
mod issuance;
use memory_mcp::http::registry::{
    SurrealRegistryStore,
    models::{ApiKey, ApiKeyStatus, KeyedVerifier, MEMORY_RETRACT_SCOPE},
    storage::ApiKeyStore,
};
use std::sync::Arc;
use surrealdb::{Surreal, engine::local::Db, engine::local::Mem};

async fn registry() -> (Arc<Surreal<Db>>, SurrealRegistryStore) {
    let db = Arc::new(Surreal::new::<Mem>(()).await.expect("embedded database"));
    let store = SurrealRegistryStore::from_local_db(db.clone(), "control", "registry")
        .await
        .expect("bind");
    store.apply_migrations().await.expect("migrate");
    issuance::seed(&db).await;
    (db, store)
}

fn withdrawal_key() -> ApiKey {
    ApiKey {
        id: "withdrawal".into(),
        account_id: "account".into(),
        name: "withdrawal".into(),
        verifier: KeyedVerifier([9; 32]),
        status: ApiKeyStatus::Active,
        created_at: chrono::Utc::now(),
        expires_at: None,
        last_used_at: None,
        version: 0,
        grants: vec![MEMORY_RETRACT_SCOPE.into()],
    }
}

#[tokio::test]
async fn missing_account_policy_refuses_withdrawal_without_persisting_a_key() {
    let (_, store) = registry().await;
    let key = withdrawal_key();
    let result = store.create_api_key_if_below_limit(&key, 1).await;
    assert!(
        matches!(result, Err(memory_mcp::MemoryError::Auth(_))),
        "{result:?}"
    );
    assert!(
        store
            .find_api_key(&key.id)
            .await
            .expect("inspect")
            .is_none()
    );
}

#[tokio::test]
async fn explicit_account_policy_allows_only_the_selected_account_to_issue_withdrawal() {
    let (db, store) = registry().await;
    db.query("CREATE api_key_authority:account SET revision=1, allow_retract=true;")
        .await
        .expect("seed")
        .check()
        .expect("policy");
    let key = withdrawal_key();
    store
        .create_api_key_if_below_limit(&key, 1)
        .await
        .expect("allowed");
    assert_eq!(
        store
            .find_api_key(&key.id)
            .await
            .expect("read")
            .expect("issued")
            .grants,
        key.grants
    );
    let mut other = key;
    other.account_id = "other".into();
    other.id = "other".into();
    assert!(matches!(
        store.create_api_key_if_below_limit(&other, 1).await,
        Err(memory_mcp::MemoryError::Auth(_))
    ));
}

#[tokio::test]
async fn account_policy_downgrade_blocks_later_issuance() {
    let (db, store) = registry().await;
    db.query("CREATE api_key_authority:account SET revision=1, allow_retract=true; UPDATE api_key_authority:account SET revision+=1, allow_retract=false;").await.expect("change").check().expect("policy");
    assert!(matches!(
        store
            .create_api_key_if_below_limit(&withdrawal_key(), 1)
            .await,
        Err(memory_mcp::MemoryError::Auth(_))
    ));
}

#[tokio::test]
async fn account_policy_removal_revokes_only_withdrawal_keys() {
    let (db, store) = registry().await;
    db.query("CREATE api_key_authority:account SET revision=1, allow_retract=true;")
        .await
        .expect("seed")
        .check()
        .expect("policy");
    let key = withdrawal_key();
    let mut ordinary = key.clone();
    ordinary.id = "ordinary".into();
    ordinary.grants = vec!["memory:write".into()];
    store
        .create_api_key_if_below_limit(&key, 2)
        .await
        .expect("withdrawal");
    store
        .create_api_key_if_below_limit(&ordinary, 2)
        .await
        .expect("ordinary");
    db.query("UPDATE api_key_authority:account SET allow_retract=NONE;")
        .await
        .expect("change")
        .check()
        .expect("remove policy");
    let revoked = store
        .find_api_key(&key.id)
        .await
        .expect("read")
        .expect("audit");
    assert_eq!(revoked.status, ApiKeyStatus::Revoked);
    assert_eq!(revoked.version, 1);
    assert_eq!(
        store
            .find_api_key(&ordinary.id)
            .await
            .expect("read")
            .expect("kept")
            .status,
        ApiKeyStatus::Active
    );
}

#[tokio::test]
async fn competing_account_keys_cannot_both_take_the_final_slot() {
    let (_, store) = registry().await;
    let mut first = withdrawal_key();
    first.grants = vec!["memory:read".into()];
    let mut other = first.clone();
    other.id = "other".into();
    let (a, b) = tokio::join!(
        store.create_api_key_if_below_limit(&first, 1),
        store.create_api_key_if_below_limit(&other, 1)
    );
    assert_ne!(a.is_ok(), b.is_ok());
    assert_eq!(
        store.list_api_keys("account").await.expect("inspect").len(),
        1
    );
}

#[tokio::test]
async fn registry_rejects_missing_withdrawal_revocation_event_on_restart() {
    let (db, store) = registry().await;
    db.query("REMOVE EVENT revoke_withdrawal_keys ON TABLE api_key_authority;")
        .await
        .expect("remove")
        .check()
        .expect("drift");
    let result = store.apply_migrations().await;
    assert!(
        matches!(&result,Err(memory_mcp::MemoryError::Unavailable(message)) if message.contains("revoke_withdrawal_keys")),
        "{result:?}"
    );
}

#[tokio::test]
async fn stale_preflight_limit_cannot_exceed_current_plan() {
    let (db, store) = registry().await;
    let mut first = withdrawal_key();
    first.grants = vec!["memory:read".into()];
    store
        .create_api_key_if_below_limit(&first, 2)
        .await
        .expect("first");
    db.query("CREATE plan:lower SET version=2, limits=$limits; UPDATE tenant:tenant1 SET plan_version=2;").bind(("limits",serde_json::json!(memory_mcp::http::registry::models::PlanLimits{max_active_api_keys:1,..Default::default()}))).await.expect("change").check().expect("plan");
    first.id = "second".into();
    let result = store.create_api_key_if_below_limit(&first, 2).await;
    assert!(
        matches!(result, Err(memory_mcp::MemoryError::Conflict(_))),
        "{result:?}"
    );
}

#[path = "common/agent_http.rs"]
mod agent_http;
use agent_http::request as task_request;

#[tokio::test]
async fn http_task_second_key_on_same_account_cannot_read_or_cancel() {
    use memory_mcp::http::router::build_router;
    use serde_json::json;
    let (state, peer, bearer) = agent_http::key_pair(&["memory:write"], None).await;
    let second = state
        .registry
        .api_keys()
        .find_api_key(agent_http::SCOPED_ID)
        .await
        .unwrap()
        .unwrap();
    let account = state
        .registry
        .accounts()
        .find_account_by_id(&second.account_id)
        .await
        .unwrap()
        .unwrap();
    let tenant = state
        .registry
        .tenants()
        .find_tenant_by_id(&account.tenant_id)
        .await
        .unwrap()
        .unwrap();
    let db = state
        .registry
        .tenant_engine()
        .unwrap()
        .bind(&tenant)
        .await
        .unwrap();
    let namespace = tenant.namespace_binding.namespace;
    let bound = Arc::new(memory_mcp::storage::BoundDbClient::new(
        db.clone(),
        namespace.clone(),
    ));
    let store = memory_mcp::http::tasks::worker::DurableTaskStore::new(bound, tenant.id);
    let router = build_router(state, None).expect("router");
    let created = task_request(
        &router,
        &bearer,
        "tools/call",
        "extract",
        json!({"name":"extract","arguments":{"content":"sample"}}),
    )
    .await;
    let task = created["result"]["taskId"]
        .as_str()
        .unwrap_or_else(|| panic!("{created}"));
    let params = json!({"taskId":task});
    let foreign = task_request(&router, &peer, "tasks/get", task, params.clone()).await;
    assert_eq!(foreign["error"]["code"], -32602, "{foreign}");
    let cancel = task_request(&router, &peer, "tasks/cancel", task, params.clone()).await;
    assert_eq!(cancel["error"]["code"], -32602, "{cancel}");
    memory_mcp::http::tasks::scheduler::execute_one_task_for_test(
        &store,
        db,
        &namespace,
        Arc::new(memory_mcp::platform::fault_injection::NoFaults),
        Arc::new(|args| {
            Box::pin(async move {
                assert_eq!(args.content.as_deref(), Some("sample"));
                Ok(json!({"result":{
                    "episode_id":"episode:stub","facts":[],"entities":[],"links":[],"warnings":[]
                }}))
            })
        }),
    )
    .await
    .expect("execute");
    let hidden = task_request(&router, &peer, "tasks/get", task, params.clone()).await;
    assert_eq!(hidden["error"]["code"], -32602, "{hidden}");
    let owned = task_request(&router, &bearer, "tasks/get", task, params).await;
    assert_eq!(owned["result"]["status"], "completed", "{owned}");
    assert_eq!(
        owned["result"]["result"]["structuredContent"]["result"]["episode_id"],
        "episode:stub"
    );
}

async fn check_key(grants: &[&str], expected: &[&str]) {
    use serde_json::json;
    assert_eq!(option_env!("MEMORY_MCP_AGENT_CATALOG"), Some("candidate"));
    let (router, key) = agent_http::candidate_key(grants).await;
    let init = agent_http::legacy(&router, &key, "initialize", json!({
        "protocolVersion":"2025-11-25", "capabilities":{}, "clientInfo":{"name":"authority","version":"1"}
    })).await;
    assert_eq!(init["result"]["protocolVersion"], "2025-11-25", "{init}");
    let discovery = agent_http::request(&router, &key, "server/discover", "", json!({})).await;
    assert_eq!(discovery["result"]["resultType"], "complete", "{discovery}");
    let list = agent_http::request(&router, &key, "tools/list", "", json!({})).await;
    let names = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(names, expected);
    let status = async |name: &str, args: serde_json::Value| {
        let (status, body) = agent_http::response(
            &router,
            &key,
            "tools/call",
            name,
            json!({"name":name,"arguments":args}),
        )
        .await;
        assert_eq!(
            status.as_u16(),
            if expected.contains(&name) { 200 } else { 403 },
            "{name}"
        );
        assert_eq!(
            body["result"]["structuredContent"].is_object(),
            expected.contains(&name),
            "{name}"
        );
        assert_ne!(body["result"]["isError"], true, "{name}");
    };
    status("recall", json!({"query":"Atlas"})).await;
    status("remember", json!({"items":[{"content":"Atlas"}]})).await;
    status("retract", json!({"ids":["src_absent"],"reason":"retired"})).await;
}

macro_rules! key_case {
    ($name:ident,$grants:expr,$expected:expr) => {
        #[tokio::test]
        #[ignore = "candidate build"]
        async fn $name() {
            check_key($grants, $expected).await;
        }
    };
}
#[path = "common/grant_cases.rs"]
mod grant_cases;
grant_cases::grant_cases!(key_case);

#[tokio::test]
#[ignore = "candidate build"]
async fn candidate_task_owner_after_revocation() {
    use memory_mcp::http::{router::build_router, tasks::scheduler::scheduler_job_with_options};
    use serde_json::json;
    let (state, peer, writer) = agent_http::key_pair(&["memory:write"], Some(30)).await;
    let registry = state.registry.clone();
    let router = build_router(state, None).unwrap();
    let args = json!({"name":"remember","arguments":{"items":[{"content":"Atlas"}],"idempotency_key":"probe"}});
    let started = task_request(&router, &writer, "tools/call", "remember", args.clone()).await;
    let id = started["result"]["taskId"].as_str().expect("task");
    let params = json!({"taskId":id});
    let foreign = task_request(&router, &peer, "tasks/cancel", id, params.clone()).await;
    assert_eq!(foreign["error"]["code"], -32602);
    scheduler_job_with_options(Default::default())
        .invoke(registry.clone(), Default::default())
        .await
        .unwrap();
    let hidden = task_request(&router, &peer, "tasks/get", id, params.clone()).await;
    assert_eq!(hidden["error"]["code"], -32602);
    let owned = task_request(&router, &writer, "tasks/get", id, params.clone()).await;
    assert_eq!(
        owned["result"]["result"]["structuredContent"]["results"][0]["status"], "stored",
        "{owned}"
    );
    let keys = registry.api_keys();
    let key = keys
        .find_api_key(agent_http::SCOPED_ID)
        .await
        .unwrap()
        .unwrap();
    keys.revoke_api_key(&key.account_id, &key.id).await.unwrap();
    assert_eq!(
        agent_http::response(&router, &writer, "tasks/get", id, params)
            .await
            .0,
        401
    );
    assert_eq!(
        agent_http::response(&router, &writer, "tools/call", "remember", args)
            .await
            .0,
        401
    );
}

const ALPHA: &str =
    "mem_sk_ak_01234567-89ab-4cde-8f01-23456789abcd_conformancesuite0123456789abcdef";
const BETA: &str =
    "mem_sk_ak_31234567-89ab-4cde-8f01-23456789abcd_conformancesuite0123456789abcdef";

async fn tenants() -> (Arc<memory_mcp::http::HttpState>, axum::Router) {
    use memory_mcp::http::{
        router::build_router, test_bootstrap::apply_bootstrap_entries,
        test_state::HttpStateTestBuilder,
    };
    let mut config = memory_mcp::http::config::HttpConfig::default_for_test();
    config.runtime_idle_ttl = std::time::Duration::ZERO;
    let state = HttpStateTestBuilder::new()
        .await
        .with_config(config)
        .build()
        .await
        .unwrap();
    apply_bootstrap_entries(&state, &format!("alpha={ALPHA},beta={BETA}"))
        .await
        .unwrap();
    let router = build_router(state.clone(), None).unwrap();
    (state, router)
}

async fn invoke(
    router: &axum::Router,
    key: &str,
    name: &str,
    args: serde_json::Value,
) -> serde_json::Value {
    let reply = task_request(
        router,
        key,
        "tools/call",
        name,
        serde_json::json!({"name":name,"arguments":args}),
    )
    .await;
    assert!(reply["result"]["structuredContent"].is_object(), "{reply}");
    reply["result"]["structuredContent"].clone()
}

async fn seed_collision(
    state: &memory_mcp::http::HttpState,
    token: &str,
    content: &str,
) -> memory_mcp::http::registry::models::Tenant {
    use memory_mcp::memory::request_store::RequestStoreClient;
    use memory_mcp::storage::EpisodeStoreClient;
    use serde_json::json;
    let key = memory_mcp::http::principal::api_keys::ApiKeyCredential::parse(token).unwrap();
    let account = state
        .registry
        .api_keys()
        .find_api_key(key.key_id())
        .await
        .unwrap()
        .unwrap()
        .account_id;
    let (db, tenant) = agent_http::task_tenant(&state.registry, &account).await;
    let ns = tenant.namespace_binding.namespace.clone();
    let request = RequestStoreClient::new(db.clone(), &ns)
        .reserve_remember("same", "key", &json!({"items":[{"content":content}]}))
        .await
        .unwrap();
    let episode = json!({
        "episode_id":"episode:collision", "source_type":"observation",
        "source_id":"collision", "content":content,
        "t_ingested":"2026-01-01T00:00:00Z", "policy_tags":[]
    });
    EpisodeStoreClient::new(db, &ns)
        .create_agent_observation_with_receipt(
            &request,
            0,
            "episode:collision",
            "src_same",
            episode,
        )
        .await
        .unwrap();
    tenant
}

#[tokio::test]
#[ignore = "candidate build"]
async fn candidate_namespace_collision_survives_eviction() {
    use serde_json::json;
    let (state, router) = tenants().await;
    let alpha = seed_collision(&state, ALPHA, "alpha only").await;
    let beta = seed_collision(&state, BETA, "beta only").await;
    assert_ne!(
        alpha.namespace_binding.namespace,
        beta.namespace_binding.namespace
    );
    let read = async |key: &str| {
        invoke(&router, key, "recall", json!({"ids":["src_same"]})).await["items"][0]["content"]
            .clone()
    };
    assert_eq!(read(ALPHA).await, "alpha only");
    assert_eq!(read(BETA).await, "beta only");
    assert_eq!(state.pool.evict_idle().await, 2);
    assert_eq!(read(BETA).await, "beta only");
    assert_eq!(read(ALPHA).await, "alpha only");
}

#[tokio::test]
#[ignore = "candidate build"]
async fn candidate_namespace_foreign_alias_cannot_supply_a_basis() {
    use serde_json::json;
    let (_state, router) = tenants().await;
    let saved=invoke(&router,ALPHA,"remember",json!({"items":[{"content":"Private observation","identity":{"name":"Mara Hale","aliases":["Observer 47"]}}]})).await;
    let id = saved["results"][0]["id"].as_str().expect("alias stored");
    let query = json!({"query":"Observer 47"});
    let local = invoke(&router, ALPHA, "recall", query.clone()).await;
    assert!(local.to_string().contains(id), "{local}");
    let foreign = invoke(&router, BETA, "recall", query).await;
    assert_eq!(foreign["items"], json!([]), "{foreign}");
    let result=invoke(&router,BETA,"remember",json!({"items":[
 {"content":"injected","based_on":[id],"identity":{"name":"Rival","aliases":["Observer 47"]}},
 {"content":"absent","based_on":["src_absent"]}
 ]})).await;
    let items = &result["results"];
    assert_eq!(
        items[0]["error"]["code"], "reference_unavailable",
        "{result}"
    );
    assert_eq!(items[0]["error"], items[1]["error"]);
    let after = invoke(&router, BETA, "recall", json!({"query":"Observer 47"})).await;
    assert_eq!(after["items"], json!([]), "{after}");
}

#[tokio::test]
#[ignore = "candidate build"]
async fn candidate_namespace_projection_only_advances_its_own_job() {
    use serde_json::json;
    let (state, router) = tenants().await;
    let alpha = seed_collision(&state, ALPHA, "Mara Hale lives in Paris.").await;
    seed_collision(&state, BETA, "Other text").await;
    let guard = state.pool.acquire_or_wait(&alpha).await.unwrap();
    let service = guard.runtime().mcp_service.service();
    assert_eq!(
        memory_mcp::service::agent_memory::run_projection_pass(service.as_ref())
            .await
            .unwrap(),
        1
    );
    drop(guard);
    let processing = async |key: &str| {
        let reply = invoke(&router, key, "recall", json!({"ids":["src_same"]})).await;
        reply["items"][0]["processing"].clone()
    };
    assert_eq!(processing(BETA).await, "pending");
    let done = processing(ALPHA).await;
    assert!(done["complete"]["mentions"].is_array(), "{done}");
}

#[tokio::test]
#[ignore = "candidate build"]
async fn candidate_task_downgrade_hides_prior_reference_receipt() {
    use memory_mcp::http::{
        registry::RegistryHandle, test_bootstrap::apply_bootstrap_entries,
        test_state::HttpStateTestBuilder,
    };
    use memory_mcp::http::{router::build_router, tasks::scheduler::scheduler_job_with_options};
    use serde_json::json;
    let (db, store) = registry().await;
    let engine = store.privileged_engine();
    let registry = RegistryHandle::from_durable(Arc::new(store), None, engine, false);
    let mut config = memory_mcp::http::config::HttpConfig::default_for_test();
    config.task_sync_max_bytes = 64;
    let state = HttpStateTestBuilder::new()
        .await
        .with_registry(registry.clone())
        .with_config(config)
        .build()
        .await
        .unwrap();
    let key = ALPHA;
    apply_bootstrap_entries(&state, &format!("alpha={key}"))
        .await
        .unwrap();
    let router = build_router(state, None).unwrap();
    let source = invoke(
        &router,
        key,
        "remember",
        json!({"items":[{"content":"Atlas"}]}),
    )
    .await;
    let id = source["results"][0]["id"].as_str().expect("public source");
    let args = json!({
        "name":"remember","arguments":{
            "idempotency_key":"reference",
            "items":[{"content":"derived observation","based_on":[id]}]
        }
    });
    let started = task_request(&router, key, "tools/call", "remember", args.clone()).await;
    let task = started["result"]["taskId"].as_str().expect("queued");
    scheduler_job_with_options(Default::default())
        .invoke(registry.clone(), Default::default())
        .await
        .unwrap();
    let get = async || task_request(&router, key, "tasks/get", task, json!({"taskId":task})).await;
    let before = get().await;
    assert_eq!(
        before["result"]["result"]["structuredContent"]["results"][0]["status"], "stored",
        "{before}"
    );
    let credential = memory_mcp::http::principal::api_keys::ApiKeyCredential::parse(key).unwrap();
    db.query("UPDATE type::record('api_key', $key) SET grants=['memory:write'], version += 1")
        .bind(("key", credential.key_id().to_owned()))
        .await
        .unwrap()
        .check()
        .unwrap();
    let after = get().await;
    assert_eq!(after["error"]["code"], -32602, "{after}");

    let retry = task_request(&router, key, "tools/call", "remember", args).await;
    let new_task = retry["result"]["taskId"]
        .as_str()
        .expect("reauthorized submission");
    assert_ne!(new_task, task);
    scheduler_job_with_options(Default::default())
        .invoke(registry, Default::default())
        .await
        .unwrap();
    let result = task_request(
        &router,
        key,
        "tasks/get",
        new_task,
        json!({"taskId":new_task}),
    )
    .await;
    assert_eq!(
        result["result"]["result"]["structuredContent"]["results"][0]["error"]["code"],
        "reference_unavailable",
        "{result}"
    );
}

#[tokio::test]
#[ignore = "candidate build"]
async fn candidate_writer_denied_indirect_withdrawal() {
    use serde_json::json;
    let (router, key) = agent_http::candidate_key(&["memory:write"]).await;
    let action = async |name: &str| {
        agent_http::response(
            &router,
            &key,
            "tools/call",
            "app_command",
            json!({
                "name":"app_command","arguments":{"action":name}
            }),
        )
        .await
        .0
    };
    assert_eq!(action("archive_candidates").await, 403);
    assert_eq!(action("recompute_decay").await, 403);
    let attempt = invoke(
        &router,
        &key,
        "remember",
        json!({
           "items":[{"content":"New statement","corrects":"claim:budget"}]
        }),
    )
    .await;
    assert_eq!(
        attempt["results"][0]["error"]["code"], "correction_unavailable",
        "{attempt}"
    );
}

#[cfg(feature = "mcp-apps")]
#[tokio::test]
#[ignore = "candidate build"]
async fn operator_catalog_requires_explicit_key_for_manual_resolution() {
    use serde_json::json;
    let mut config = memory_mcp::http::config::HttpConfig::default_for_test();
    config.operator_key_ids = Some(vec![agent_http::SCOPED_ID.into()]);
    let (state, ordinary, operator) =
        agent_http::configured_keys(&["memory:read", "memory:write"], config).await;
    let router = memory_mcp::http::router::build_router(state, None).unwrap();
    let args = json!({"name":"resolve","arguments":{"canonical_name":"Atlas","entity_type":"project","aliases":["Atlas DB"]}});
    let (status, _) =
        agent_http::response(&router, &ordinary, "tools/call", "resolve", args.clone()).await;
    assert_eq!(status.as_u16(), 403);
    let list = agent_http::request(&router, &operator, "tools/list", "", json!({})).await;
    let names = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(names, ["app_command", "open_app", "resolve"]);
    let result = agent_http::request(&router, &operator, "tools/call", "resolve", args).await;
    assert!(
        result["result"]["structuredContent"]["result"]
            .as_str()
            .is_some_and(|s| s.starts_with("entity:")),
        "{result}"
    );
    let entity = &result["result"]["structuredContent"]["result"];
    let opened = invoke(
        &router,
        &operator,
        "open_app",
        json!({"app":"inspector","target_type":"entity","target_id":entity}),
    )
    .await;
    let uri = opened["result"]["resource_uri"]
        .as_str()
        .expect("inspector resource");
    let view = agent_http::request(
        &router,
        &operator,
        "resources/read",
        uri,
        json!({"uri":uri}),
    )
    .await;
    assert!(
        view["result"]["contents"].to_string().contains("Atlas"),
        "{view}"
    );
}

#[cfg(feature = "mcp-apps")]
#[tokio::test]
#[ignore = "candidate build"]
async fn operator_session_is_private_to_its_opening_key() {
    use serde_json::json;
    let mut config = memory_mcp::http::config::HttpConfig::default_for_test();
    config.operator_key_ids = Some(vec![
        agent_http::SCOPED_ID.into(),
        "ak_01234567-89ab-4cde-8f01-23456789abcd".into(),
    ]);
    let (state, peer, operator) =
        agent_http::configured_keys(&["memory:read", "memory:write"], config).await;
    let router = memory_mcp::http::router::build_router(state, None).unwrap();
    let opened = invoke(
        &router,
        &operator,
        "open_app",
        json!({"app":"ingestion_review","source_text":"Atlas session draft."}),
    )
    .await;
    let id = opened["result"]["session_id"].as_str().expect("session");
    let uri = opened["result"]["resource_uri"].as_str().expect("resource");
    let close =
        json!({"name":"app_command","arguments":{"session_id":id,"action":"close_session"}});
    let foreign =
        agent_http::request(&router, &peer, "tools/call", "app_command", close.clone()).await;
    assert!(
        foreign["result"]["isError"] == true || foreign["error"].is_object(),
        "{foreign}"
    );
    let hidden =
        agent_http::request(&router, &peer, "resources/read", uri, json!({"uri":uri})).await;
    assert!(hidden["error"].is_object(), "{hidden}");
    assert!(!hidden.to_string().contains("Atlas"));
    let own = agent_http::request(
        &router,
        &operator,
        "resources/read",
        uri,
        json!({"uri":uri}),
    )
    .await;
    assert!(own["result"]["contents"].is_array(), "{own}");
    let closed = agent_http::request(&router, &operator, "tools/call", "app_command", close).await;
    assert!(
        closed["result"]["structuredContent"].is_object(),
        "{closed}"
    );
    let expired = agent_http::request(
        &router,
        &operator,
        "resources/read",
        uri,
        json!({"uri":uri}),
    )
    .await;
    assert!(expired["error"].is_object(), "{expired}");
}

#[tokio::test]
#[ignore = "candidate build"]
async fn candidate_write_only_discovery_omits_read_capabilities() {
    let (router, key) = agent_http::candidate_key(&["memory:write"]).await;
    let discovery =
        agent_http::request(&router, &key, "server/discover", "", serde_json::json!({})).await;
    let caps = &discovery["result"]["capabilities"];
    assert!(caps["tools"].is_object(), "{discovery}");
    assert!(
        caps["extensions"]
            .get("io.modelcontextprotocol/skills")
            .is_none()
            && caps.get("resources").is_none(),
        "{caps}"
    );
}

#[tokio::test]
#[ignore = "candidate build"]
async fn candidate_http_remember_reaches_tenant_enrichment_without_manual_leasing() {
    use memory_mcp::http::tasks::scheduler::scheduler_job_with_options;
    use serde_json::json;
    let (state, router) = tenants().await;
    let receipt = invoke(
        &router,
        ALPHA,
        "remember",
        json!({"items":[{"content":"Mara Hale lives in Paris."}]}),
    )
    .await;
    let id = receipt["results"][0]["id"].as_str().expect("stored");
    scheduler_job_with_options(Default::default())
        .invoke(state.registry.clone(), Default::default())
        .await
        .expect("maintenance");
    let page = invoke(&router, ALPHA, "recall", json!({"ids":[id]})).await;
    let processing = &page["items"][0]["processing"];
    assert!(
        processing["complete"]["mentions"].is_array(),
        "{processing}"
    );
    let other = invoke(&router, BETA, "recall", json!({"ids":[id]})).await;
    assert_eq!(other["items"], json!([{"status":"unavailable"}]));
}
