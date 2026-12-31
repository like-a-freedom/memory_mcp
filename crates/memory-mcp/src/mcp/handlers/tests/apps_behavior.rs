use super::*;

#[cfg(feature = "mcp-apps")]
mod app_contract {
    use super::*;

    async fn connected_entities(db: Arc<SurrealDbClient>) -> (MemoryMcp, String, String) {
        let service =
            MemoryService::new(db, "org".into(), "warn".into(), 50, 100).expect("service");
        let mcp = MemoryMcp::new(service).with_operator_catalog();
        let from = create_test_entity(&mcp, "Cedar").await;
        let to = create_test_entity(&mcp, "Juniper").await;
        mcp.service
            .relate(
                &from,
                "knows",
                &to,
                crate::models::EdgeAttributes::inferred(),
            )
            .await
            .expect("record a current edge");
        (mcp, from, to)
    }

    async fn graph_pair() -> (MemoryMcp, Value, String) {
        let (mcp, from, to) = connected_entities(test_db_client().await).await;
        let mut args = json!({"app":"graph","from_entity_id":from,"to_entity_id":to});
        let now = mcp
            .open_app(Parameters(
                serde_json::from_value(args.clone()).expect("graph"),
            ))
            .await
            .expect("open current graph")
            .0
            .result;
        let edge = now.fallback["graph"]["edges"][0]["edge_id"]
            .as_str()
            .expect("edge on the current path")
            .to_owned();
        args["as_of"] = json!("2000-02-01T00:00:00Z");
        let past = mcp
            .open_app(Parameters(
                serde_json::from_value(args).expect("past graph"),
            ))
            .await
            .expect("open historical graph")
            .0
            .result;
        assert_eq!(past.fallback["graph"]["path_found"], false);
        (
            mcp,
            json!({"session_id":past.session_id,"target_id":from}),
            edge,
        )
    }

    #[tokio::test]
    async fn current_graph_keeps_visible_edge_details_and_path_context() {
        let (mcp, from, to) = connected_entities(test_db_client().await).await;
        let params =
            serde_json::from_value(json!({"app":"graph","from_entity_id":from,"to_entity_id":to}))
                .expect("graph");
        let opened = mcp
            .open_app(Parameters(params))
            .await
            .expect("open")
            .0
            .result;
        let edge = &opened.fallback["graph"]["edges"][0]["edge_id"];
        let select =
            json!({"session_id":opened.session_id,"action":"open_edge_details","target_id":edge});
        mcp.app_command(Parameters(serde_json::from_value(select).expect("select")))
            .await
            .expect("visible edge");
        let context = json!({"session_id":opened.session_id,"action":"use_path_as_context"});
        mcp.app_command(Parameters(
            serde_json::from_value(context).expect("context"),
        ))
        .await
        .expect("visible path");
        let payload = mcp
            .read_app_resource_payload("graph", &opened.session_id)
            .await
            .expect("session");
        assert_eq!(payload["session_id"], opened.session_id);
        assert_eq!(payload["meta"], opened.fallback["meta"]);
        assert_eq!(payload["selected_edge"]["edge_id"], *edge);
        assert_eq!(
            payload["context_preview"]["node_names"],
            json!(["Cedar", "Juniper"])
        );
    }

    #[tokio::test]
    async fn historical_details_hide_a_retroactive_invalidation_recorded_later() {
        let db = test_db_client().await;
        let (mcp, from, to) = connected_entities(db.clone()).await;
        db.query(
            "UPDATE edge SET t_valid=d'2019-01-01T00:00:00Z', t_ingested=d'2019-02-01T00:00:00Z',
                  t_invalid=d'2020-01-01T00:00:00Z', t_invalid_ingested=d'2022-01-01T00:00:00Z', closed_revision=2",
            None,
            "org",
        )
        .await
        .expect("backdated change");
        let params = serde_json::from_value(json!({"app":"graph","from_entity_id":from,"to_entity_id":to,"as_of":"2021-01-01T00:00:00Z"})).expect("graph");
        let opened = mcp
            .open_app(Parameters(params))
            .await
            .expect("historical graph")
            .0
            .result;
        let edge = opened.fallback["graph"]["edges"][0]["edge_id"]
            .as_str()
            .expect("edge known at cutoff");
        let select =
            json!({"session_id":opened.session_id,"action":"open_edge_details","target_id":edge});
        let reply = mcp
            .app_command(Parameters(serde_json::from_value(select).expect("select")))
            .await
            .expect("visible edge")
            .0
            .result;
        let command = reply.details.expect("command result");
        let details = &command["details"];
        assert_eq!(details["edge_id"], edge);
        assert!(details["t_invalid"].is_null(), "{details}");
        assert!(details["t_invalid_ingested"].is_null(), "{details}");
        assert!(details["closed_revision"].is_null(), "{details}");
        let session = mcp
            .read_app_resource_payload("graph", &opened.session_id)
            .await
            .expect("visible graph");
        assert_eq!(&session["selected_edge"], details);
    }

    #[tokio::test]
    async fn expansion_keeps_the_graph_cutoff() {
        let (mcp, mut args, _) = graph_pair().await;
        args["action"] = json!("expand_neighbors");
        args["direction"] = json!("both");
        mcp.app_command(Parameters(
            serde_json::from_value(args.clone()).expect("expand"),
        ))
        .await
        .expect("expand the historical graph");
        let graph = mcp
            .read_app_resource_payload("graph", args["session_id"].as_str().expect("session"))
            .await
            .expect("read expanded graph");
        assert_eq!(graph["expansions"][0]["edges"], json!([]));
        assert_eq!(
            parse_datetime(graph["target"]["as_of"].as_str().expect("cutoff")),
            parse_datetime("2000-02-01T00:00:00Z")
        );
    }

    #[tokio::test]
    async fn edge_details_respect_the_graph_cutoff() {
        let (mcp, mut args, edge) = graph_pair().await;
        args["action"] = json!("open_edge_details");
        args["target_id"] = json!(edge);
        let Err(ToolFailure::Execution(hidden)) = mcp
            .app_command(Parameters(
                serde_json::from_value(args.clone()).expect("edge"),
            ))
            .await
        else {
            panic!("expected a hidden edge")
        };
        args["target_id"] = json!("edge:missing");
        let Err(ToolFailure::Execution(missing)) = mcp
            .app_command(Parameters(
                serde_json::from_value(args).expect("missing edge"),
            ))
            .await
        else {
            panic!("expected a missing edge")
        };
        assert_eq!(hidden.message, missing.message);
        assert_eq!(hidden.data, missing.data);
        let data = hidden.data.expect("actionable error");
        assert!(
            !data["guidance"]
                .as_str()
                .expect("guidance")
                .contains("assemble_context")
        );
    }

    #[tokio::test]
    async fn disconnected_endpoints_do_not_produce_a_path_summary() {
        let (mcp, graph, _) = graph_pair().await;
        let args = json!({"session_id":graph["session_id"],"action":"use_path_as_context"});
        let reply = mcp
            .app_command(Parameters(serde_json::from_value(args).expect("path")))
            .await;
        assert!(matches!(reply, Err(ToolFailure::Execution(_))));
    }

    async fn expect_refusal(mcp: &MemoryMcp, args: Value, field: &str) {
        let reply = mcp
            .open_app(Parameters(serde_json::from_value(args).expect("arguments")))
            .await;
        let Err(ToolFailure::Execution(err)) = reply else {
            panic!("expected a tool error for {field}")
        };
        assert!(err.message.contains(field), "{err:?}");
    }

    #[tokio::test]
    async fn missing_vertex_cannot_supply_a_zero_length_path() {
        let mcp = create_test_mcp().await.with_operator_catalog();
        let args = json!({"app":"graph","from_entity_id":"entity:missing","to_entity_id":"entity:missing"});
        let opened = mcp
            .open_app(Parameters(serde_json::from_value(args).expect("graph")))
            .await
            .expect("graph")
            .0
            .result;
        assert_eq!(opened.fallback["graph"]["path_found"], false);
        assert_eq!(opened.fallback["graph"]["nodes"], json!([]));
    }

    #[tokio::test]
    async fn unknown_diff_target_cannot_look_like_an_empty_comparison() {
        let mcp = create_test_mcp().await.with_operator_catalog();
        expect_refusal(
            &mcp,
            json!({"app":"diff","target_type":"enttiy",
           "as_of_left":"2020-01-01T00:00:00Z","as_of_right":"2021-01-01T00:00:00Z"}),
            "target_type",
        )
        .await;
    }

    #[tokio::test]
    async fn scoped_diff_requires_a_target_id() {
        let mcp = create_test_mcp().await.with_operator_catalog();
        expect_refusal(
            &mcp,
            json!({"app":"diff","target_type":"fact",
           "as_of_left":"2020-01-01T00:00:00Z","as_of_right":"2021-01-01T00:00:00Z"}),
            "target_id",
        )
        .await;
    }

    #[tokio::test]
    async fn malformed_graph_date_cannot_select_the_present() {
        let mcp = create_test_mcp().await.with_operator_catalog();
        expect_refusal(
            &mcp,
            json!({"app":"graph","from_entity_id":"entity:a",
            "to_entity_id":"entity:b","as_of":"bad-date"}),
            "as_of",
        )
        .await;
    }

    #[tokio::test]
    async fn inspector_does_not_label_live_records_as_historical() {
        let mcp = create_test_mcp().await.with_operator_catalog();
        let target = create_test_entity(&mcp, "Elm").await;
        expect_refusal(
            &mcp,
            json!({"app":"inspector","target_type":"entity",
            "target_id":target,"as_of":"2000-02-01T00:00:00Z"}),
            "as_of",
        )
        .await;
    }

    #[tokio::test]
    async fn diff_cannot_fall_back_to_valid_time_on_an_unknown_axis() {
        let mcp = create_test_mcp().await.with_operator_catalog();
        expect_refusal(
            &mcp,
            json!({"app":"diff","as_of_left":"2020-01-01T00:00:00Z",
            "as_of_right":"2021-01-01T00:00:00Z","time_axis":"other"}),
            "time_axis",
        )
        .await;
    }

    #[tokio::test]
    async fn unrepresentable_lifetime_is_rejected_before_review_ingestion() {
        let db = crate::service::mock_db::MockDbClient::new().expect_no_query();
        let service = MemoryService::new(Arc::new(db), "org".into(), "warn".into(), 50, 100)
            .expect("service");
        let mcp = MemoryMcp::new(service).with_operator_catalog();
        expect_refusal(
            &mcp,
            json!({"app":"ingestion_review","source_text":"Orchid update.",
            "ttl_seconds":i64::MAX}),
            "ttl_seconds",
        )
        .await;
    }
}

#[cfg(feature = "mcp-apps")]
async fn create_test_entity(mcp: &MemoryMcp, canonical_name: &str) -> String {
    crate::service::memory_container_shims::memory_capabilities_resolve::ResolveCapability::resolve_from_service(
            mcp.service().as_ref(),
            EntityCandidate {
                entity_type: "person".to_string(),
                canonical_name: canonical_name.to_string(),
                aliases: Vec::new(),
            },
            None,
        )
        .await
        .expect("create test entity")
}

#[test]
fn operator_router_registers_only_live_tools() {
    let names = MemoryMcp::tool_router()
        .list_all()
        .into_iter()
        .map(|tool| tool.name.into_owned())
        .collect::<Vec<_>>();
    assert_eq!(names, ["app_command", "open_app", "resolve"]);
}

#[cfg(feature = "mcp-apps")]
#[tokio::test]
async fn public_tools_expose_open_app_and_app_command() {
    let mcp = create_test_mcp().await.with_operator_catalog();

    assert!(mcp.get_tool("open_app").is_some());
    assert!(mcp.get_tool("app_command").is_some());
}

#[cfg(feature = "mcp-apps")]
#[test]
fn list_resource_templates_exposes_public_app_session_templates() {
    let result = MemoryMcp::list_resource_templates_result();
    let uri_templates: Vec<_> = result
        .resource_templates
        .iter()
        .map(|template| template.uri_template.as_str())
        .collect();

    assert!(uri_templates.contains(&"ui://memory/app/inspector/{session_id}"));
    assert!(uri_templates.contains(&"ui://memory/app/diff/{session_id}"));
    assert!(uri_templates.contains(&"ui://memory/app/ingestion_review/{session_id}"));
    assert!(uri_templates.contains(&"ui://memory/app/lifecycle/{session_id}"));
    assert!(uri_templates.contains(&"ui://memory/app/graph/{session_id}"));
}

#[cfg(feature = "mcp-apps")]
#[tokio::test]
async fn app_command_preserves_internal_session_errors() {
    use rmcp::ServiceExt;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let mcp = create_test_mcp().await.with_operator_catalog();
    mcp.session_manager
        .insert(
            "ses:broken".to_string(),
            crate::service::apps::session::AppSessionState {
                app: "graph".to_string(),
                expires_at: None,
                payload: json!({}),
            },
        )
        .await;
    let (server_io, client_io) = tokio::io::duplex(8192);
    let task = tokio::spawn(async move { mcp.serve(server_io).await });
    let (reader, mut writer) = tokio::io::split(client_io);
    let mut reader = BufReader::new(reader);
    let request = json!({"jsonrpc":"2.0", "id":1, "method":"tools/call", "params":{
        "name":"app_command", "arguments":{
            "session_id":"ses:broken", "action":"expand_neighbors", "target_id":"entity:one", "direction":"outgoing"
        }, "_meta":{
            "io.modelcontextprotocol/protocolVersion":"2026-07-28",
            "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"},
            "io.modelcontextprotocol/clientCapabilities":{}
        }
    }});
    writer
        .write_all(format!("{request}\n").as_bytes())
        .await
        .unwrap();
    let mut line = String::new();
    tokio::time::timeout(
        std::time::Duration::from_secs(5),
        reader.read_line(&mut line),
    )
    .await
    .unwrap()
    .unwrap();
    let response: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(response["error"]["code"], -32603, "{response}");
    drop(writer);
    task.abort();
}

#[cfg(feature = "mcp-apps")]
#[tokio::test]
async fn tool_calls_resume_after_rate_limit_window_expires() {
    use rmcp::ServiceExt;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    let mcp = create_test_mcp().await.with_operator_catalog();
    {
        let mut window = mcp.tool_call_window.lock().unwrap();
        window.calls = TOOL_CALLS_PER_MINUTE;
        window.started = std::time::Instant::now() - std::time::Duration::from_mins(1);
    }
    let (server_io, client_io) = tokio::io::duplex(8192);
    let task = tokio::spawn(async move { mcp.serve(server_io).await });
    let (reader, mut writer) = tokio::io::split(client_io);
    let mut reader = BufReader::new(reader);
    let request = json!({"jsonrpc":"2.0", "id":1, "method":"tools/call", "params":{
        "name":"open_app", "arguments":{"app":"not_an_app"},
        "_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28", "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"}, "io.modelcontextprotocol/clientCapabilities":{}}
    }});
    writer
        .write_all(format!("{request}\n").as_bytes())
        .await
        .unwrap();
    let mut line = String::new();
    tokio::time::timeout(
        std::time::Duration::from_secs(5),
        reader.read_line(&mut line),
    )
    .await
    .unwrap()
    .unwrap();
    let response: Value = serde_json::from_str(&line).unwrap();
    assert!(
        response["result"]["content"]
            .to_string()
            .contains("Unknown app"),
        "{response}"
    );
    drop(writer);
    task.abort();
}

#[cfg(feature = "mcp-apps")]
#[tokio::test]
async fn tool_call_limit_is_shared_across_server_clones() {
    use rmcp::ServiceExt;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    let mcp = create_test_mcp().await.with_operator_catalog();
    let next_mcp = mcp.clone();
    let (server_io, client_io) = tokio::io::duplex(8192);
    let task = tokio::spawn(async move { mcp.serve(server_io).await });
    let (reader, mut writer) = tokio::io::split(client_io);
    let mut reader = BufReader::new(reader);
    let request = json!({"jsonrpc":"2.0", "id":1, "method":"tools/call", "params":{
        "name":"open_app", "arguments":{"app":"not_an_app"},
        "_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28", "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"}, "io.modelcontextprotocol/clientCapabilities":{}}
    }});
    let request = format!("{request}\n");
    let mut line = String::new();
    for _ in 0..1000 {
        writer.write_all(request.as_bytes()).await.unwrap();
        line.clear();
        tokio::time::timeout(
            std::time::Duration::from_secs(5),
            reader.read_line(&mut line),
        )
        .await
        .unwrap()
        .unwrap();
    }
    let last_allowed: Value = serde_json::from_str(&line).unwrap();
    assert!(
        last_allowed["result"]["content"]
            .to_string()
            .contains("Unknown app"),
        "{last_allowed}"
    );
    drop(writer);
    task.abort();
    let (server_io, client_io) = tokio::io::duplex(8192);
    let task = tokio::spawn(async move { next_mcp.serve(server_io).await });
    let (reader, mut writer) = tokio::io::split(client_io);
    let mut reader = BufReader::new(reader);
    writer.write_all(request.as_bytes()).await.unwrap();
    line.clear();
    tokio::time::timeout(
        std::time::Duration::from_secs(5),
        reader.read_line(&mut line),
    )
    .await
    .unwrap()
    .unwrap();
    let response: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(response["result"]["isError"], true, "{response}");
    assert!(
        response["result"]["content"]
            .to_string()
            .contains("rate limit"),
        "{response}"
    );
    let unknown = request.replace("open_app", "unknown_tool");
    writer.write_all(unknown.as_bytes()).await.unwrap();
    line.clear();
    tokio::time::timeout(
        std::time::Duration::from_secs(5),
        reader.read_line(&mut line),
    )
    .await
    .unwrap()
    .unwrap();
    let response: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(response["error"]["code"], -32602, "{response}");
    drop(writer);
    task.abort();
}

#[cfg(feature = "mcp-apps")]
#[tokio::test]
async fn app_command_reports_transient_graph_failure_as_tool_error() {
    use rmcp::ServiceExt;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    let db = crate::service::mock_db::MockDbClient::new().expect_select_one_with(|_| {
        Err(crate::error::MemoryError::Transient(
            "graph temporarily unavailable".into(),
        ))
    });
    let service = MemoryService::new(Arc::new(db), "org".into(), "warn".into(), 50, 100).unwrap();
    let mcp = MemoryMcp::new(service).with_operator_catalog();
    mcp.session_manager
        .insert(
            "ses:graph".into(),
            crate::service::apps::session::AppSessionState {
                app: "graph".into(),
                expires_at: None,
                payload: json!({
                    "target":{"from_entity_id":"entity:a","to_entity_id":"entity:b",
                        "max_depth":1,"as_of":"2026-01-01T00:00:00Z"},
                    "graph":{"path_found":false,"nodes":[],"edges":[],"hop_count":0},
                    "neighbors":{"from":{},"to":{}},
                    "selected_edge":null,"context_preview":null,"expansions":[]
                }),
            },
        )
        .await;
    let (server_io, client_io) = tokio::io::duplex(8192);
    let task = tokio::spawn(async move { mcp.serve(server_io).await });
    let (reader, mut writer) = tokio::io::split(client_io);
    let mut reader = BufReader::new(reader);
    let request = json!({"jsonrpc":"2.0", "id":1, "method":"tools/call", "params":{
        "name":"app_command", "arguments":{"session_id":"ses:graph", "action":"open_edge_details", "target_id":"edge:one"},
        "_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28", "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"}, "io.modelcontextprotocol/clientCapabilities":{}}
    }});
    writer
        .write_all(format!("{request}\n").as_bytes())
        .await
        .unwrap();
    let mut line = String::new();
    tokio::time::timeout(
        std::time::Duration::from_secs(5),
        reader.read_line(&mut line),
    )
    .await
    .unwrap()
    .unwrap();
    let response: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(response["result"]["isError"], true, "{response}");
    assert!(
        response["result"]["content"]
            .to_string()
            .contains("graph temporarily unavailable"),
        "{response}"
    );
    drop(writer);
    task.abort();
}

#[cfg(feature = "mcp-apps")]
#[tokio::test]
async fn open_inspector_reports_transient_failure_as_tool_error() {
    use rmcp::ServiceExt;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    let db = crate::service::mock_db::MockDbClient::new().expect_select_one_with(|_| {
        Err(crate::error::MemoryError::Transient(
            "graph temporarily unavailable".into(),
        ))
    });
    let service = MemoryService::new(Arc::new(db), "org".into(), "warn".into(), 50, 100).unwrap();
    let mcp = MemoryMcp::new(service).with_operator_catalog();
    let (server_io, client_io) = tokio::io::duplex(8192);
    let task = tokio::spawn(async move { mcp.serve(server_io).await });
    let (reader, mut writer) = tokio::io::split(client_io);
    let mut reader = BufReader::new(reader);
    let request = json!({"jsonrpc":"2.0", "id":1, "method":"tools/call", "params":{
        "name":"open_app", "arguments":{"app":"inspector", "target_type":"entity", "target_id":"entity:one"},
        "_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28", "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"}, "io.modelcontextprotocol/clientCapabilities":{}}
    }});
    writer
        .write_all(format!("{request}\n").as_bytes())
        .await
        .unwrap();
    let mut line = String::new();
    tokio::time::timeout(
        std::time::Duration::from_secs(5),
        reader.read_line(&mut line),
    )
    .await
    .unwrap()
    .unwrap();
    let response: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(response["result"]["isError"], true, "{response}");
    assert!(
        response["result"]["content"]
            .to_string()
            .contains("graph temporarily unavailable"),
        "{response}"
    );
    drop(writer);
    task.abort();
}

#[cfg(feature = "mcp-apps")]
async fn reviewable_report() -> (MemoryMcp, crate::storage::EpisodeStoreClient) {
    let db = test_db_client().await;
    db.query("CREATE episode:report SET episode_id='episode:report', source_type='document', source_id='report', content='confidential report', t_ref=d'2025-01-10T09:00:00Z', t_ingested=time::now(), policy_tags=[];
            CREATE agent_source_identity SET public_id='src_report',episode_id='episode:report'", None,"org").await.expect("seed");
    let service =
        MemoryService::new(db.clone(), "org".into(), "warn".into(), 50, 100).expect("service");
    service
        .add_fact(
            "note",
            "confidential report",
            "confidential report",
            "episode:report",
            "2026-03-01T00:00:00Z".parse().expect("valid"),
            0.9,
            vec![],
            vec![],
            crate::models::Provenance::agent_observation("episode:report"),
        )
        .await
        .expect("fact");
    (
        MemoryMcp::new(service).with_operator_catalog(),
        crate::storage::EpisodeStoreClient::new(db, "org"),
    )
}

#[cfg(feature = "mcp-apps")]
#[tokio::test]
async fn withdrawal_refreshes_lifecycle_counts_and_candidate_ids() {
    use crate::memory::api::{RetractOutcome, WithdrawalStore};
    let (mcp, store) = reviewable_report().await;
    let params = serde_json::from_value(serde_json::json!({"app":"lifecycle"})).expect("params");
    let opened = mcp.open_lifecycle_app(&params).await.expect("open");
    let read = || mcp.read_app_resource_payload("lifecycle", &opened.session_id);
    let before = read().await.expect("before");
    assert_eq!(before["dashboard"]["active_facts"], 1);
    assert_eq!(
        before["dashboard"]["archival_candidate_ids"],
        serde_json::json!(["episode:report"])
    );
    assert_eq!(
        store
            .withdraw("src_report", "retired", &[])
            .await
            .expect("withdraw"),
        RetractOutcome::Retracted
    );
    let after = read().await.expect("after");
    assert_eq!(after["dashboard"]["active_facts"], 0);
    assert_eq!(
        after["dashboard"]["archival_candidate_ids"],
        serde_json::json!([])
    );
    assert_eq!(after["dashboard"]["archival_candidates"], 0);
    assert_eq!(after["session_id"], opened.session_id);
}

#[cfg(feature = "mcp-apps")]
#[tokio::test]
async fn withdrawal_removes_diff_text_and_counts_from_live_and_reopened_sessions() {
    use crate::memory::api::{RetractOutcome, WithdrawalStore};
    let (mcp, store) = reviewable_report().await;
    let params: OpenAppParams = serde_json::from_value(serde_json::json!({"app":"diff","as_of_left":"2026-02-01T00:00:00Z","as_of_right":"2027-01-01T00:00:00Z"})).expect("params");
    let opened = mcp.open_diff_app(&params).await.expect("open");
    assert_eq!(
        opened.fallback["changes"][0]["content"],
        "confidential report"
    );
    assert_eq!(
        store
            .withdraw("src_report", "retired", &[])
            .await
            .expect("withdraw"),
        RetractOutcome::Retracted
    );
    let refreshed = mcp
        .read_app_resource_payload("diff", &opened.session_id)
        .await
        .expect("read");
    assert_eq!(refreshed["summary"]["right_count"], 0);
    assert_eq!(refreshed["changes"], serde_json::json!([]));
    assert_eq!(refreshed["session_id"], opened.session_id);
    assert_eq!(opened.fallback["meta"], refreshed["meta"]);
    let reopened = mcp.open_diff_app(&params).await.expect("reopen");
    assert_eq!(reopened.fallback["summary"], refreshed["summary"]);
    assert_eq!(reopened.fallback["changes"], refreshed["changes"]);
}

#[cfg(feature = "mcp-apps")]
async fn withdrawn_graph() -> (MemoryMcp, OpenAppParams, String, String) {
    use crate::memory::api::{RetractOutcome, WithdrawalStore};
    let db = test_db_client().await;
    db.query("CREATE episode:report SET episode_id='episode:report', source_type='document', source_id='report', content='report', t_ingested=time::now(), policy_tags=[];
            CREATE agent_source_identity SET public_id='src_report',episode_id='episode:report'", None,"org").await.expect("seed");
    let service =
        MemoryService::new(db.clone(), "org".into(), "warn".into(), 50, 100).expect("service");
    let mcp = MemoryMcp::new(service).with_operator_catalog();
    let from = create_test_entity(&mcp, "Graph Source").await;
    let to = create_test_entity(&mcp, "Graph Target").await;
    let mut attributes = crate::models::EdgeAttributes::inferred();
    attributes.provenance = crate::models::Provenance::agent_observation("episode:report");
    mcp.service
        .relate(&from, "knows", &to, attributes)
        .await
        .expect("relate");
    let params = serde_json::from_value(
        serde_json::json!({"app":"graph","from_entity_id":from,"to_entity_id":to}),
    )
    .expect("params");
    let opened = mcp.open_graph_app(&params).await.expect("open");
    let payload = mcp
        .read_app_resource_payload("graph", &opened.session_id)
        .await
        .expect("visible");
    let edge = payload["graph"]["edges"][0]["edge_id"]
        .as_str()
        .expect("edge")
        .to_owned();
    let store = crate::storage::EpisodeStoreClient::new(db, "org");
    assert_eq!(
        store
            .withdraw("src_report", "retired", &[])
            .await
            .expect("withdraw"),
        RetractOutcome::Retracted
    );
    (mcp, params, opened.session_id, edge)
}

#[cfg(feature = "mcp-apps")]
#[tokio::test]
async fn withdrawn_graph_hides_session() {
    let (mcp, _, session, _) = withdrawn_graph().await;
    assert!(
        mcp.read_app_resource_payload("graph", &session)
            .await
            .is_err()
    );
}

#[cfg(feature = "mcp-apps")]
#[tokio::test]
async fn withdrawn_graph_filters_new_path() {
    let (mcp, params, _, _) = withdrawn_graph().await;
    let opened = mcp.open_graph_app(&params).await.expect("open");
    let payload = mcp
        .read_app_resource_payload("graph", &opened.session_id)
        .await
        .expect("visible");
    assert_eq!(payload["graph"]["path_found"], false);
    assert_eq!(payload["neighbors"]["from"]["edges"], serde_json::json!([]));
}

#[cfg(feature = "mcp-apps")]
#[tokio::test]
async fn withdrawn_graph_blocks_details() {
    let (mcp, _, session, edge) = withdrawn_graph().await;
    let params = serde_json::from_value(
        serde_json::json!({"session_id":session,"action":"open_edge_details","target_id":edge}),
    )
    .expect("params");
    assert!(mcp.app_command(Parameters(params)).await.is_err());
}

#[cfg(feature = "mcp-apps")]
#[tokio::test]
async fn withdrawn_graph_blocks_expansion_of_a_cached_path() {
    let (mcp, graph, session, _) = withdrawn_graph().await;
    let params = serde_json::from_value(
        json!({"session_id":session,"action":"expand_neighbors","target_id":graph.from_entity_id,"direction":"both"}),
    ).expect("expand");
    assert!(matches!(
        mcp.app_command(Parameters(params)).await,
        Err(ToolFailure::Execution(_))
    ));
}

#[cfg(feature = "mcp-apps")]
#[tokio::test]
async fn withdrawn_graph_blocks_context() {
    let (mcp, _, session, _) = withdrawn_graph().await;
    let params = serde_json::from_value(
        serde_json::json!({"session_id":session,"action":"use_path_as_context"}),
    )
    .expect("params");
    assert!(mcp.app_command(Parameters(params)).await.is_err());
}

#[cfg(feature = "mcp-apps")]
#[tokio::test]
async fn inspector_rejects_episode_as_entity_after_withdrawal() {
    let (mcp, _, _, _) = withdrawn_graph().await;
    let params = serde_json::from_value(
        serde_json::json!({"app":"inspector","target_type":"entity","target_id":"episode:report"}),
    )
    .expect("params");
    assert!(mcp.open_inspector_app(&params).await.is_err());
}

#[cfg(feature = "mcp-apps")]
#[tokio::test]
async fn withdrawal_blocks_inspector_open_and_previously_issued_resource() {
    use crate::memory::api::{RetractOutcome, WithdrawalStore};
    let db = test_db_client().await;
    db.query("CREATE episode:report SET episode_id='episode:report', source_type='document', source_id='report', content='confidential report', t_ingested=time::now(), policy_tags=[];
            CREATE agent_source_identity SET public_id='src_report',episode_id='episode:report'", None,"org").await.expect("seed");
    let service =
        MemoryService::new(db.clone(), "org".into(), "warn".into(), 50, 100).expect("service");
    let mcp = MemoryMcp::new(service).with_operator_catalog();
    let params: OpenAppParams = serde_json::from_value(
        serde_json::json!({"app":"inspector","target_type":"episode","target_id":"episode:report"}),
    )
    .expect("params");
    let opened = mcp.open_inspector_app(&params).await.expect("open");
    let read = || mcp.read_app_resource_payload("inspector", &opened.session_id);
    assert_eq!(
        read().await.expect("before")["record"]["content"],
        "confidential report"
    );
    let store = crate::storage::EpisodeStoreClient::new(db, "org");
    assert_eq!(
        store
            .withdraw("src_report", "retired", &[])
            .await
            .expect("withdraw"),
        RetractOutcome::Retracted
    );
    assert!(read().await.is_err(), "cached payload leaked");
    assert!(
        mcp.open_inspector_app(&params).await.is_err(),
        "new inspector leaked"
    );
}

#[cfg(feature = "mcp-apps")]
#[tokio::test]
async fn open_app_inspector_returns_session_backed_envelope() {
    let mcp = create_test_mcp().await.with_operator_catalog();
    let entity_id = create_test_entity(&mcp, "Inspector Alice").await;

    let response = mcp
        .open_app(Parameters(OpenAppParams {
            app: "inspector".to_string(),
            target_type: Some("entity".to_string()),
            target_id: Some(entity_id.clone()),
            from_entity_id: None,
            to_entity_id: None,
            source_text: None,
            draft_episode_id: None,
            as_of: None,
            as_of_left: None,
            as_of_right: None,
            time_axis: None,
            view: None,
            cursor: None,
            page_size: None,
            max_depth: None,
            ttl_seconds: None,
        }))
        .await
        .expect("open inspector app")
        .0;

    assert_eq!(response.status, "success");
    assert_eq!(response.result.app, "inspector");
    assert!(response.result.session_id.starts_with("ses:"));
    assert_eq!(
        response.result.resource_uri,
        format!("ui://memory/app/inspector/{}", response.result.session_id)
    );
    assert_eq!(
        response.result.fallback["target"]["target_id"],
        entity_id.as_str()
    );
    assert_eq!(
        response.result.fallback["record"]["entity_id"],
        entity_id.as_str()
    );
}

#[cfg(feature = "mcp-apps")]
#[tokio::test]
async fn read_resource_returns_public_ingestion_review_session_html_document() {
    let mcp = create_test_mcp().await.with_operator_catalog();

    let open_result = mcp
        .open_app(Parameters(OpenAppParams {
            app: "ingestion_review".to_string(),
            target_type: None,
            target_id: None,
            from_entity_id: None,
            to_entity_id: None,
            source_text: Some(
                "Review this ingestion draft </script><script>alert(1)</script>".to_string(),
            ),
            draft_episode_id: None,
            as_of: None,
            as_of_left: None,
            as_of_right: None,
            time_axis: None,
            view: None,
            cursor: None,
            page_size: None,
            max_depth: None,
            ttl_seconds: Some(600),
        }))
        .await
        .expect("open ingestion review app")
        .0
        .result;

    let result = mcp
        .read_resource_result(ReadResourceRequestParams::new(
            open_result.resource_uri.clone(),
        ))
        .await
        .expect("read ingestion review resource");

    assert_eq!(result.contents.len(), 1);
    match &result.contents[0] {
        ResourceContents::TextResourceContents {
            mime_type, text, ..
        } => {
            assert_eq!(mime_type.as_deref(), Some("text/html"));
            assert!(text.contains("<script type=\"application/json\" id=\"app-data\">"));
            assert!(text.contains("Review this ingestion draft"));
            assert!(!text.contains("</script><script>alert(1)</script>"));
            assert!(text.contains("\\u003c/script>\\u003cscript>alert(1)"));
        }
        other => panic!("expected text resource, got {other:?}"),
    }
}

#[cfg(feature = "mcp-apps")]
#[tokio::test]
async fn app_command_mutates_ingestion_review_items_and_closes_session() {
    let mcp = create_test_mcp().await.with_operator_catalog();

    let open_result = mcp
        .open_app(Parameters(OpenAppParams {
            app: "ingestion_review".to_string(),
            target_type: None,
            target_id: None,
            from_entity_id: None,
            to_entity_id: None,
            source_text: Some("Approve this review item".to_string()),
            draft_episode_id: None,
            as_of: None,
            as_of_left: None,
            as_of_right: None,
            time_axis: None,
            view: None,
            cursor: None,
            page_size: None,
            max_depth: None,
            ttl_seconds: None,
        }))
        .await
        .expect("open ingestion review app")
        .0
        .result;

    let initial_payload = mcp
        .read_app_resource_payload("ingestion_review", &open_result.session_id)
        .await
        .expect("read initial ingestion review payload");
    let item_id = initial_payload["items"][0]["item_id"]
        .as_str()
        .expect("draft item id")
        .to_string();

    let approve = mcp
        .app_command(Parameters(AppCommandParams {
            session_id: open_result.session_id.clone(),
            action: "approve_items".to_string(),
            item_ids: vec![item_id.clone()],
            target_ids: Vec::new(),
            target_id: None,
            item_id: None,
            patch_json: None,
            reason: None,
            dry_run: None,
            confirmed: None,
            format: None,
            direction: None,
            depth: None,
        }))
        .await
        .expect("approve ingestion review item")
        .0;

    assert_eq!(approve.status, "success");
    assert!(approve.result.refresh_required);
    assert_eq!(
        approve.result.resource_uri.as_deref(),
        Some(open_result.resource_uri.as_str())
    );

    let approved_payload = mcp
        .read_app_resource_payload("ingestion_review", &open_result.session_id)
        .await
        .expect("read approved ingestion review payload");
    assert_eq!(approved_payload["items"][0]["status"], "approved");

    let close = mcp
        .app_command(Parameters(AppCommandParams {
            session_id: open_result.session_id.clone(),
            action: "close_session".to_string(),
            item_ids: Vec::new(),
            target_ids: Vec::new(),
            target_id: None,
            item_id: None,
            patch_json: None,
            reason: None,
            dry_run: None,
            confirmed: None,
            format: None,
            direction: None,
            depth: None,
        }))
        .await
        .expect("close ingestion review session")
        .0;

    assert_eq!(close.status, "success");
    assert_eq!(close.guidance.as_deref(), Some("This session is closed."));
    assert_eq!(close.result.action, "close_session");
    assert!(!close.result.refresh_required);
    assert_eq!(close.result.resource_uri, None);
    assert!(
        mcp.read_app_resource_payload("ingestion_review", &open_result.session_id)
            .await
            .is_err(),
        "closed sessions should no longer resolve as readable resources"
    );
}

/// Builds a durable (HTTP SaaS) `MemoryMcp` with an `ingestion_review`
/// session whose single draft item is approved and ready for a closing
/// command. Returns the mcp and the session id.
#[cfg(all(feature = "mcp-apps", feature = "streamable-http"))]
async fn durable_ingestion_review_ready_to_close(
    plan: crate::operations::quota::QuotaPlan,
) -> (MemoryMcp, String) {
    use crate::http::app_sessions::store::AppSessionStore;
    use crate::storage::client::BoundDbClient;

    let db_client = test_db_client().await;
    // The `app_session` table ships in the SaaS lease migration set, which
    // the embedded test DB does not apply; define it here.
    db_client
            .query(
                "DEFINE TABLE IF NOT EXISTS app_session SCHEMAFULL; \
                 DEFINE FIELD IF NOT EXISTS handle ON app_session TYPE string; \
                 DEFINE FIELD IF NOT EXISTS tenant_id ON app_session TYPE string; \
                 DEFINE FIELD IF NOT EXISTS app ON app_session TYPE string; \
                 DEFINE FIELD IF NOT EXISTS version ON app_session TYPE int; \
                 DEFINE FIELD IF NOT EXISTS payload ON app_session TYPE object FLEXIBLE; \
                 DEFINE FIELD IF NOT EXISTS idle_expiry ON app_session TYPE datetime; \
                 DEFINE FIELD IF NOT EXISTS absolute_expiry ON app_session TYPE datetime; \
                 DEFINE INDEX IF NOT EXISTS idx_app_session_handle ON app_session FIELDS handle UNIQUE;",
                None,
                "org",
            )
            .await
            .expect("define app_session schema");

    let service = MemoryService::new(
        db_client.clone(),
        "org".to_string(),
        "warn".to_string(),
        50,
        100,
    )
    .expect("create test service");
    let bound = Arc::new(BoundDbClient::new(db_client.clone(), "org"));
    let store = AppSessionStore::new(bound.clone());
    let tasks = Arc::new(crate::http::tasks::worker::DurableTaskStore::new(
        bound,
        "org".into(),
    ));
    let mcp = MemoryMcp::new_http(service, "org", plan, tasks, true)
        .with_durable_app_sessions(Arc::new(store));

    let opened = mcp
        .open_app(Parameters(OpenAppParams {
            app: "ingestion_review".to_string(),
            target_type: None,
            target_id: None,
            from_entity_id: None,
            to_entity_id: None,
            source_text: Some("Alpha release is scheduled for Friday.".to_string()),
            draft_episode_id: None,
            as_of: None,
            as_of_left: None,
            as_of_right: None,
            time_axis: None,
            view: None,
            cursor: None,
            page_size: None,
            max_depth: None,
            ttl_seconds: None,
        }))
        .await
        .expect("open durable ingestion review app")
        .0
        .result;

    let payload = mcp
        .read_app_resource_payload("ingestion_review", &opened.session_id)
        .await
        .expect("read durable ingestion review payload");
    let item_id = payload["items"][0]["item_id"]
        .as_str()
        .expect("draft item id")
        .to_string();

    let approve = mcp
        .app_command(Parameters(AppCommandParams {
            session_id: opened.session_id.clone(),
            action: "approve_items".to_string(),
            item_ids: vec![item_id],
            target_ids: Vec::new(),
            target_id: None,
            item_id: None,
            patch_json: None,
            reason: None,
            dry_run: None,
            confirmed: None,
            format: None,
            direction: None,
            depth: None,
        }))
        .await
        .expect("approve durable ingestion review item")
        .0;
    assert_eq!(approve.status, "success");

    (mcp, opened.session_id)
}

#[cfg(all(feature = "mcp-apps", feature = "streamable-http"))]
#[tokio::test]
async fn durable_app_session_limit_is_a_tool_error() {
    let (mcp, _) = durable_ingestion_review_ready_to_close(crate::operations::quota::QuotaPlan {
        max_open_app_sessions: 1,
        ..Default::default()
    })
    .await;
    let args = serde_json::from_value(json!({
        "app":"ingestion_review", "source_text":"Another draft."
    }))
    .expect("valid operator request");
    let Err(ToolFailure::Execution(error)) = mcp.open_app(Parameters(args)).await else {
        panic!("session limit must be a tool error")
    };
    let result = crate::mcp::execution_error_result(error);
    assert_eq!(result.is_error, Some(true));
    let body = serde_json::to_string(&result.content).expect("tool error");
    assert!(body.contains("app_session_cap_reached"), "{body}");
    assert!(!body.contains("capture identity"));
}

#[cfg(feature = "mcp-apps")]
fn closing_command_input(session_id: &str, action: &str) -> AppCommandParams {
    AppCommandParams {
        session_id: session_id.to_string(),
        action: action.to_string(),
        item_ids: Vec::new(),
        target_ids: Vec::new(),
        target_id: None,
        item_id: None,
        patch_json: None,
        reason: None,
        dry_run: None,
        confirmed: None,
        format: None,
        direction: None,
        depth: None,
    }
}

#[cfg(all(feature = "mcp-apps", feature = "streamable-http"))]
async fn withdrawn_review() -> (MemoryMcp, String, String) {
    use crate::memory::api::{RetractOutcome, WithdrawalStore};
    let (mcp, session) = durable_ingestion_review_ready_to_close(Default::default()).await;
    let payload = mcp
        .read_app_resource_payload("ingestion_review", &session)
        .await
        .expect("visible");
    let draft = payload["source"]["draft_episode_id"]
        .as_str()
        .expect("draft")
        .to_owned();
    let db = mcp.service.db_client_for_port();
    let ids = db
        .query(
            "SELECT VALUE public_id FROM agent_source_identity WHERE episode_id=$episode LIMIT 1",
            Some(serde_json::json!({"episode":draft})),
            "org",
        )
        .await
        .expect("map");
    let store = crate::storage::EpisodeStoreClient::new(db, "org");
    assert_eq!(
        store
            .withdraw(ids[0].as_str().expect("public source"), "retired", &[])
            .await
            .expect("withdraw"),
        RetractOutcome::Retracted
    );
    (mcp, session, draft)
}

#[cfg(all(feature = "mcp-apps", feature = "streamable-http"))]
#[tokio::test]
async fn withdrawn_review_hides_resource() {
    let (mcp, session, _) = withdrawn_review().await;
    assert!(
        mcp.read_app_resource_payload("ingestion_review", &session)
            .await
            .is_err()
    );
}

#[cfg(all(feature = "mcp-apps", feature = "streamable-http"))]
#[tokio::test]
async fn withdrawn_review_rejects_reopen() {
    let (mcp, _, draft) = withdrawn_review().await;
    let params = serde_json::from_value(
        serde_json::json!({"app":"ingestion_review","draft_episode_id":draft}),
    )
    .expect("params");
    assert!(mcp.open_ingestion_review_app(&params).await.is_err());
}

#[cfg(all(feature = "mcp-apps", feature = "streamable-http"))]
#[tokio::test]
async fn withdrawn_review_rejects_commit() {
    let (mcp, session, _) = withdrawn_review().await;
    assert!(
        mcp.app_command(Parameters(closing_command_input(&session, "commit_review")))
            .await
            .is_err()
    );
}

#[cfg(all(feature = "mcp-apps", feature = "streamable-http"))]
#[tokio::test]
async fn withdrawn_review_rejects_status_change() {
    let (mcp, session, draft) = withdrawn_review().await;
    let mut input = closing_command_input(&session, "approve_items");
    input.item_ids = vec![format!("draft:{draft}")];
    assert!(mcp.app_command(Parameters(input)).await.is_err());
}

#[cfg(all(feature = "mcp-apps", feature = "streamable-http"))]
#[tokio::test]
async fn withdrawn_review_allows_cancel() {
    let (mcp, session, _) = withdrawn_review().await;
    mcp.app_command(Parameters(closing_command_input(&session, "cancel_review")))
        .await
        .expect("cancel");
}

/// Regression: over the durable (HTTP SaaS) app-session path a closing
/// command such as `commit_review` must report success, commit exactly one
/// fact, and delete the session row. Previously the durable write-back
/// branched on `action == "close_session"`, then read the session that
/// `execute_app_command` had just removed and turned a successful commit
/// into a spurious `Unknown or closed app session` error.
#[cfg(all(feature = "mcp-apps", feature = "streamable-http"))]
#[tokio::test]
async fn durable_commit_review_reports_success_and_closes_session() {
    let (mcp, session_id) = durable_ingestion_review_ready_to_close(Default::default()).await;

    let commit = mcp
        .app_command(Parameters(closing_command_input(
            &session_id,
            "commit_review",
        )))
        .await
        .expect("commit_review must succeed over the durable path")
        .0;

    assert_eq!(commit.status, "success");
    assert_eq!(commit.guidance.as_deref(), Some("This session is closed."));
    assert_eq!(
        commit.result.details.as_ref().expect("details")["committed_count"],
        1,
        "exactly one approved fact must be committed"
    );
    assert!(
        mcp.read_app_resource_payload("ingestion_review", &session_id)
            .await
            .is_err(),
        "the durable session row must be deleted after a closing command"
    );
}

/// `cancel_review` closes the session without writing a fact. It must also
/// report success and delete the durable row — the same closure family the
/// action-name branch used to mishandle.
#[cfg(all(feature = "mcp-apps", feature = "streamable-http"))]
#[tokio::test]
async fn durable_cancel_review_reports_success_and_closes_session() {
    let (mcp, session_id) = durable_ingestion_review_ready_to_close(Default::default()).await;

    let cancel = mcp
        .app_command(Parameters(closing_command_input(
            &session_id,
            "cancel_review",
        )))
        .await
        .expect("cancel_review must succeed over the durable path")
        .0;

    assert_eq!(cancel.status, "success");
    assert_eq!(cancel.guidance.as_deref(), Some("This session is closed."));
    assert!(
        mcp.read_app_resource_payload("ingestion_review", &session_id)
            .await
            .is_err(),
        "the durable session row must be deleted after a closing command"
    );
}

/// The app-session guidance must steer callers to continue the *same*
/// session. Re-calling `open_app` to "refresh" opens a new session and
/// (for ingestion review) re-ingests, which is exactly what produced
/// duplicated episodes and lost sessions.
#[cfg(feature = "mcp-apps")]
#[tokio::test]
async fn app_session_guidance_forbids_reopening_to_refresh() {
    let mcp = create_test_mcp().await.with_operator_catalog();

    let opened = mcp
        .open_app(Parameters(OpenAppParams {
            app: "ingestion_review".to_string(),
            target_type: None,
            target_id: None,
            from_entity_id: None,
            to_entity_id: None,
            source_text: Some("Review this ingestion draft".to_string()),
            draft_episode_id: None,
            as_of: None,
            as_of_left: None,
            as_of_right: None,
            time_axis: None,
            view: None,
            cursor: None,
            page_size: None,
            max_depth: None,
            ttl_seconds: None,
        }))
        .await
        .expect("open ingestion review app")
        .0;

    let open_guidance = opened.guidance.expect("open_app guidance");
    assert!(
        open_guidance.contains("do not call `open_app` again"),
        "open_app must warn against reopening: {open_guidance}"
    );

    let session_id = opened.result.session_id;
    let payload = mcp
        .read_app_resource_payload("ingestion_review", &session_id)
        .await
        .expect("read payload");
    let item_id = payload["items"][0]["item_id"]
        .as_str()
        .expect("draft item id")
        .to_string();

    let approve = mcp
        .app_command(Parameters(AppCommandParams {
            session_id,
            action: "approve_items".to_string(),
            item_ids: vec![item_id],
            target_ids: Vec::new(),
            target_id: None,
            item_id: None,
            patch_json: None,
            reason: None,
            dry_run: None,
            confirmed: None,
            format: None,
            direction: None,
            depth: None,
        }))
        .await
        .expect("approve item")
        .0;

    let command_guidance = approve.guidance.expect("app_command guidance");
    assert!(
        command_guidance.contains("Do not call `open_app` again"),
        "app_command must warn against reopening: {command_guidance}"
    );
}

#[cfg(feature = "mcp-apps")]
#[tokio::test]
async fn lifecycle_app_commands_archive_and_restore_candidates() {
    let mcp = create_test_mcp().await.with_operator_catalog();
    let stale_episode_id = crate::service::memory_container_shims::memory_capabilities_ingest::IngestCapability::ingest_from_service(
            mcp.service().as_ref(),
            IngestRequest {
                source_context: None,
                source_type: "meeting".to_string(),
                source_id: "stale-lifecycle-episode".to_string(),
                content: "Legacy launch plan that should be archived.".to_string(),
                t_ref: Utc.with_ymd_and_hms(2025, 1, 10, 9, 0, 0).unwrap(),
                t_ingested: None,
                policy_tags: vec![],
            },
            None,
        )
        .await
        .expect("ingest stale episode");

    let open_result = mcp
        .open_app(Parameters(OpenAppParams {
            app: "lifecycle".to_string(),
            target_type: None,
            target_id: None,
            from_entity_id: None,
            to_entity_id: None,
            source_text: None,
            draft_episode_id: None,
            as_of: None,
            as_of_left: None,
            as_of_right: None,
            time_axis: None,
            view: None,
            cursor: None,
            page_size: None,
            max_depth: None,
            ttl_seconds: None,
        }))
        .await
        .expect("open lifecycle app")
        .0
        .result;

    let initial_payload = mcp
        .read_app_resource_payload("lifecycle", &open_result.session_id)
        .await
        .expect("read lifecycle payload");
    assert!(
        initial_payload["dashboard"]["archival_candidate_ids"]
            .as_array()
            .expect("candidate ids array")
            .iter()
            .any(|value| value.as_str() == Some(stale_episode_id.as_str()))
    );

    let archive = mcp
        .app_command(Parameters(AppCommandParams {
            session_id: open_result.session_id.clone(),
            action: "archive_candidates".to_string(),
            item_ids: Vec::new(),
            target_ids: vec![stale_episode_id.clone()],
            target_id: None,
            item_id: None,
            patch_json: None,
            reason: None,
            dry_run: Some(false),
            confirmed: Some(true),
            format: None,
            direction: None,
            depth: None,
        }))
        .await
        .expect("archive lifecycle candidate")
        .0;

    assert_eq!(archive.status, "success");
    assert!(archive.result.refresh_required);
    let archived_episode = mcp
        .service()
        .find_episode_record(&stale_episode_id)
        .await
        .expect("load archived episode")
        .expect("archived episode exists");
    assert_eq!(archived_episode["status"], "archived");

    let archived_payload = mcp
        .read_app_resource_payload("lifecycle", &open_result.session_id)
        .await
        .expect("read archived lifecycle payload");
    assert!(
        !archived_payload["dashboard"]["archival_candidate_ids"]
            .as_array()
            .expect("candidate ids array")
            .iter()
            .any(|value| value.as_str() == Some(stale_episode_id.as_str()))
    );

    let restore = mcp
        .app_command(Parameters(AppCommandParams {
            session_id: open_result.session_id.clone(),
            action: "restore_archived".to_string(),
            item_ids: Vec::new(),
            target_ids: vec![stale_episode_id.clone()],
            target_id: None,
            item_id: None,
            patch_json: None,
            reason: None,
            dry_run: None,
            confirmed: Some(true),
            format: None,
            direction: None,
            depth: None,
        }))
        .await
        .expect("restore archived lifecycle candidate")
        .0;

    assert_eq!(restore.status, "success");
    let restored_episode = mcp
        .service()
        .find_episode_record(&stale_episode_id)
        .await
        .expect("load restored episode")
        .expect("restored episode exists");
    assert_eq!(restored_episode["status"], "active");
    assert!(
        restored_episode
            .get("archived_at")
            .is_none_or(serde_json::Value::is_null)
    );
}

#[cfg(feature = "mcp-apps")]
#[tokio::test]
async fn lifecycle_app_dry_run_actions_report_without_mutating_state() {
    let mcp = create_test_mcp().await.with_operator_catalog();
    let open_result = mcp
        .open_app(Parameters(OpenAppParams {
            app: "lifecycle".to_string(),
            target_type: None,
            target_id: None,
            from_entity_id: None,
            to_entity_id: None,
            source_text: None,
            draft_episode_id: None,
            as_of: None,
            as_of_left: None,
            as_of_right: None,
            time_axis: None,
            view: None,
            cursor: None,
            page_size: None,
            max_depth: None,
            ttl_seconds: None,
        }))
        .await
        .expect("open lifecycle app")
        .0
        .result;

    let recompute = mcp
        .app_command(Parameters(AppCommandParams {
            session_id: open_result.session_id.clone(),
            action: "recompute_decay".to_string(),
            item_ids: Vec::new(),
            target_ids: Vec::new(),
            target_id: None,
            item_id: None,
            patch_json: None,
            reason: None,
            dry_run: Some(true),
            confirmed: None,
            format: None,
            direction: None,
            depth: None,
        }))
        .await
        .expect("run lifecycle recompute dry-run")
        .0;

    assert_eq!(recompute.status, "success");
    let recompute_details = recompute.result.details.expect("recompute details");
    assert_eq!(recompute_details["dry_run"], true);
    assert_eq!(recompute_details["invalidated"], 0);

    let rebuild = mcp
        .app_command(Parameters(AppCommandParams {
            session_id: open_result.session_id,
            action: "rebuild_communities".to_string(),
            item_ids: Vec::new(),
            target_ids: Vec::new(),
            target_id: None,
            item_id: None,
            patch_json: None,
            reason: None,
            dry_run: Some(true),
            confirmed: None,
            format: None,
            direction: None,
            depth: None,
        }))
        .await
        .expect("run lifecycle rebuild dry-run")
        .0;

    assert_eq!(rebuild.status, "success");
    let rebuild_details = rebuild.result.details.expect("rebuild details");
    assert_eq!(rebuild_details["dry_run"], true);
    assert_eq!(rebuild_details["rebuilt"], 0);
}

#[test]
fn normalize_public_app_name_maps_all_known_apps() {
    assert_eq!(
        MemoryMcp::normalize_public_app_name("inspector"),
        Some("inspector")
    );
    assert_eq!(
        MemoryMcp::normalize_public_app_name("memory_inspector"),
        Some("inspector")
    );
    assert_eq!(MemoryMcp::normalize_public_app_name("diff"), Some("diff"));
    assert_eq!(
        MemoryMcp::normalize_public_app_name("temporal_diff"),
        Some("diff")
    );
    assert_eq!(
        MemoryMcp::normalize_public_app_name("ingestion_review"),
        Some("ingestion_review")
    );
    assert_eq!(
        MemoryMcp::normalize_public_app_name("ingestion"),
        Some("ingestion_review")
    );
    assert_eq!(
        MemoryMcp::normalize_public_app_name("lifecycle"),
        Some("lifecycle")
    );
    assert_eq!(
        MemoryMcp::normalize_public_app_name("lifecycle_console"),
        Some("lifecycle")
    );
    assert_eq!(MemoryMcp::normalize_public_app_name("graph"), Some("graph"));
    assert_eq!(
        MemoryMcp::normalize_public_app_name("graph_path"),
        Some("graph")
    );
    assert_eq!(MemoryMcp::normalize_public_app_name("unknown_app"), None);
}

#[test]
fn shallow_merge_object_combines_keys() {
    use std::collections::HashMap;
    let mut target: HashMap<String, Value> = HashMap::new();
    target.insert("a".to_string(), json!(1));
    let mut patch: HashMap<String, Value> = HashMap::new();
    patch.insert("b".to_string(), json!(2));
    patch.insert("a".to_string(), json!(99));

    // Note: shallow_merge_object works on serde_json::Map, not HashMap
    let mut target_map = serde_json::Map::new();
    target_map.insert("a".to_string(), json!(1));
    let mut patch_map = serde_json::Map::new();
    patch_map.insert("b".to_string(), json!(2));
    patch_map.insert("a".to_string(), json!(99));
    shallow_merge_object(&mut target_map, &patch_map);
    assert_eq!(target_map["a"], 99); // overwritten
    assert_eq!(target_map["b"], 2); // added
}

#[test]
fn summarize_ingestion_review_items_counts_by_status() {
    let items = vec![
        json!({"status": "approved"}),
        json!({"status": "approved"}),
        json!({"status": "rejected"}),
        json!({"status": "pending"}),
    ];
    let summary = summarize_ingestion_review_items(&items);
    assert_eq!(summary["total"], 4);
    assert_eq!(summary["approved"], 2);
    assert_eq!(summary["rejected"], 1);
    assert_eq!(summary["pending"], 1);
    assert_eq!(summary["committable"], 2);
}

#[test]
fn summarize_ingestion_review_items_handles_empty() {
    let summary = summarize_ingestion_review_items(&[]);
    assert_eq!(summary["total"], 0);
    assert_eq!(summary["committable"], 0);
}

#[cfg(all(feature = "mcp-apps", feature = "streamable-http"))]
mod review_races {
    use super::*;
    use crate::http::app_sessions::store::AppSessionStore;
    use crate::http::test_db::{QueryHook, with_hook};
    use crate::storage::client::BoundDbClient;
    use tokio::sync::Notify;

    #[derive(Default)]
    struct PauseRead {
        loaded: Notify,
        resume: Notify,
        paused: std::sync::atomic::AtomicBool,
    }

    #[async_trait::async_trait]
    impl QueryHook for PauseRead {
        async fn after(&self, sql: &str) {
            if sql.contains("SELECT * FROM app_session")
                && !self.paused.swap(true, std::sync::atomic::Ordering::SeqCst)
            {
                self.loaded.notify_one();
                self.resume.notified().await;
            }
        }
    }

    #[tokio::test]
    async fn cancellation_wins_before_commit_and_leaves_no_fact() {
        let (mcp, session) = durable_ingestion_review_ready_to_close(Default::default()).await;
        let db = BoundDbClient::new(mcp.service.db_client_for_port(), "org");
        let pause = Arc::new(PauseRead::default());
        let stale = mcp
            .clone()
            .with_durable_app_sessions(Arc::new(AppSessionStore::new(with_hook(
                &db,
                pause.clone(),
            ))));
        let commit =
            stale.app_command(Parameters(closing_command_input(&session, "commit_review")));
        let cancel = async {
            pause.loaded.notified().await;
            mcp.app_command(Parameters(closing_command_input(&session, "cancel_review")))
                .await
                .expect("cancel");
            pause.resume.notify_one();
        };
        let (result, ()) = tokio::time::timeout(std::time::Duration::from_secs(10), async {
            tokio::join!(commit, cancel)
        })
        .await
        .expect("race completed");
        let facts = db
            .query_rows("SELECT id FROM fact", None)
            .await
            .expect("facts");
        assert!(facts.is_empty(), "commit wrote a fact after cancellation");
        assert!(result.is_err(), "stale commit must fail");
    }

    struct FailClose;

    #[async_trait::async_trait]
    impl QueryHook for FailClose {
        async fn before(
            &self,
            _: &dyn DbClient,
            sql: &str,
            _: &str,
        ) -> Result<(), crate::MemoryError> {
            if sql.contains("DELETE FROM app_session") {
                return Err(crate::MemoryError::Storage("interrupted close".into()));
            }
            Ok(())
        }
    }

    async fn interrupted_review() -> (MemoryMcp, String, BoundDbClient) {
        let (mcp, session) = durable_ingestion_review_ready_to_close(Default::default()).await;
        let db = BoundDbClient::new(mcp.service.db_client_for_port(), "org");
        let broken = mcp.clone().with_durable_app_sessions(Arc::new(
            AppSessionStore::new(with_hook(&db, Arc::new(FailClose))).with_outbox(),
        ));
        let action = |name| Parameters(closing_command_input(&session, name));
        assert!(broken.app_command(action("commit_review")).await.is_err());
        assert_eq!(
            db.query_rows("SELECT id FROM fact", None)
                .await
                .unwrap()
                .len(),
            1
        );
        (mcp, session, db)
    }

    #[tokio::test]
    async fn interrupted_review_freezes_the_approved_selection() {
        let (mcp, session, _) = interrupted_review().await;
        let payload = mcp
            .read_app_resource_payload("ingestion_review", &session)
            .await
            .expect("review");
        let mut input = closing_command_input(&session, "reject_items");
        input.item_ids = vec![payload["items"][0]["item_id"].as_str().unwrap().to_owned()];
        assert!(
            mcp.app_command(Parameters(input)).await.is_err(),
            "edited a committing review"
        );
    }

    #[tokio::test]
    async fn interrupted_review_commit_cannot_be_cancelled_and_can_resume() {
        let (mcp, session, db) = interrupted_review().await;
        let action = |name| Parameters(closing_command_input(&session, name));
        assert!(
            mcp.app_command(action("cancel_review")).await.is_err(),
            "cancel accepted after fact commit"
        );
        let recovered = mcp
            .app_command(action("commit_ingestion_review"))
            .await
            .expect("retry");
        assert!(recovered.0.result.resource_uri.is_none());
        assert_eq!(
            db.query_rows("SELECT id FROM fact", None)
                .await
                .unwrap()
                .len(),
            1
        );
    }
}

#[cfg(all(feature = "mcp-apps", feature = "streamable-http"))]
#[tokio::test]
async fn refused_review_commit_does_not_prevent_cancellation() {
    let (mcp, session, _) = withdrawn_review().await;
    assert!(
        mcp.app_command(Parameters(closing_command_input(&session, "commit_review")))
            .await
            .is_err()
    );
    mcp.app_command(Parameters(closing_command_input(&session, "cancel_review")))
        .await
        .expect("uncommitted review remains cancellable");
}

#[cfg(feature = "mcp-apps")]
#[tokio::test]
async fn local_commit_and_cancel_cannot_both_take_effect() {
    let mcp = create_test_mcp().await.with_operator_catalog();
    let params = serde_json::from_value(
        json!({"app":"ingestion_review","source_text":"Local review race."}),
    )
    .unwrap();
    let session = mcp
        .open_app(Parameters(params))
        .await
        .unwrap()
        .0
        .result
        .session_id;
    let payload = mcp
        .read_app_resource_payload("ingestion_review", &session)
        .await
        .unwrap();
    let mut approve = closing_command_input(&session, "approve_items");
    approve.item_ids = vec![payload["items"][0]["item_id"].as_str().unwrap().to_owned()];
    mcp.app_command(Parameters(approve)).await.unwrap();
    let run = |action| mcp.app_command(Parameters(closing_command_input(&session, action)));
    let (commit, cancel) = tokio::time::timeout(std::time::Duration::from_secs(10), async {
        tokio::join!(biased; run("commit_review"),run("cancel_review"))
    })
    .await
    .expect("both commands returned");
    assert_ne!(commit.is_ok(), cancel.is_ok());
    let facts = mcp
        .service
        .db_client_for_port()
        .query("SELECT id FROM fact", None, "org")
        .await
        .unwrap();
    assert_eq!(facts.as_array().unwrap().len(), usize::from(commit.is_ok()));
}
