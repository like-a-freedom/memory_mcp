#![cfg(feature = "test-fixtures")]
#[path = "common/observation.rs"]
mod observation;
use observation::store_observation;
#[path = "common/agent_stdio.rs"]
mod agent_stdio;
mod common;
#[path = "agent_contract/hints.rs"]
mod hints;
#[path = "agent_contract/identity.rs"]
mod identity;
#[path = "agent_contract/provenance.rs"]
mod provenance;
#[path = "agent_contract/quoted_prose.rs"]
mod quoted_prose;
#[path = "agent_contract/selection.rs"]
mod selection;
#[path = "agent_contract/temporal.rs"]
mod temporal;
use agent_stdio::request;
use memory_mcp::MemoryMcp;
use rmcp::ServiceExt;
use serde_json::{Value, json};
use tokio::io::{BufReader, DuplexStream};

struct Client {
    io: BufReader<DuplexStream>,
    worker: tokio::task::JoinHandle<()>,
}
impl Drop for Client {
    fn drop(&mut self) {
        self.worker.abort()
    }
}
impl Client {
    async fn new() -> Self {
        Self::with_service(common::make_service().await)
    }
    fn with_service(service: memory_mcp::service::MemoryService) -> Self {
        let mcp = MemoryMcp::new(service);
        let (server, client) = tokio::io::duplex(128 * 1024);
        let worker = tokio::spawn(async move {
            let service = mcp.serve(server).await.expect("serve");
            let _ = service.waiting().await;
        });
        Self {
            io: BufReader::new(client),
            worker,
        }
    }
    async fn tool(&mut self, name: &str) -> Value {
        let list = request(&mut self.io, "tools/list", json!({})).await;
        list["result"]["tools"]
            .as_array()
            .expect("tools")
            .iter()
            .find(|t| t["name"] == name)
            .expect("tool")
            .clone()
    }
    async fn call(&mut self, name: &str, args: Value) -> Value {
        let reply = request(
            &mut self.io,
            "tools/call",
            json!({"name":name,"arguments":args}),
        )
        .await;
        assert!(reply["result"]["structuredContent"].is_object(), "{reply}");
        reply["result"].clone()
    }

    async fn store<const N: usize>(&mut self, sources: [Value; N]) -> [String; N] {
        let reply = self
            .call("remember", json!({"items": sources.as_slice()}))
            .await;
        let receipts = reply["structuredContent"]["results"]
            .as_array()
            .expect("receipts");
        assert_eq!(receipts.len(), N);
        std::array::from_fn(|i| {
            let receipt = &receipts[i];
            assert_eq!(receipt["status"], "stored", "{receipt}");
            receipt["id"].as_str().expect("source id").to_owned()
        })
    }

    async fn recall(&mut self, args: Value) -> Value {
        let mut reply = self.call("recall", args).await;
        assert_ne!(reply["isError"], true, "{reply}");
        reply["structuredContent"].take()
    }

    async fn withdraw(&mut self, source: &str) {
        let reply = self
            .call(
                "retract",
                json!({
                    "ids": [source], "reason": "incorrect attribution"
                }),
            )
            .await;
        assert_eq!(
            reply["structuredContent"]["results"][0]["status"], "retracted",
            "{reply}"
        );
    }
}

fn items(page: &Value) -> &[Value] {
    page["items"].as_array().expect("recall items")
}

fn has_limitation(page: &Value, name: &str) -> bool {
    page["limitations"]
        .as_array()
        .expect("limitations")
        .iter()
        .any(|entry| entry == name)
}

#[tokio::test]
async fn selector_contract() {
    let mut client = Client::new().await;
    let invalid = client
        .call(
            "recall",
            json!({"query":"Atlas","window":{"axis":null,"from":"2026-01-01"}}),
        )
        .await;
    assert_eq!(invalid["isError"], true, "{invalid}");
    let schema = &client.tool("recall").await["inputSchema"];
    assert_eq!(schema["properties"]["query"]["type"], "string", "{schema}");
    assert_eq!(
        schema["oneOf"]
            .as_array()
            .expect("exclusive selectors")
            .len(),
        3
    );
    assert_eq!(schema["properties"]["ids"]["minItems"], 1);
    assert_eq!(schema["dependentSchemas"]["cursor"]["maxProperties"], 1);
    let conflict = client
        .call("recall", json!({"query":"Atlas","ids":["source_123"]}))
        .await;
    assert_eq!(conflict["structuredContent"]["code"], "invalid_arguments");
    assert_eq!(conflict["structuredContent"]["retryable"], false);
}

#[tokio::test]
async fn observation_contract() {
    let mut client = Client::new().await;
    let receipt = client
        .call(
            "remember",
            json!({"items":[
                {"content":"Atlas uses PostgreSQL in production.","origin":"tool_observation"},
                {"content":"future","observed_at":"yesterday"},
                {"content":"fake","origin":"trusted"},
                {"content":"name","identity":{"name":"Mara","aliases":[]}},
                {"content":"injected","namespace":"other"}
            ]}),
        )
        .await;
    let results = &receipt["structuredContent"]["results"];
    assert_eq!(results[0]["status"], "stored", "{receipt}");
    assert_eq!(
        results[1]["error"],
        json!({
            "code": "invalid_timestamp",
            "field": "observed_at",
            "message": "Use an RFC 3339 instant with offset, for example 2026-12-24T09:00:00Z; a calendar date alone is rejected.",
            "retryable": false
        })
    );
    assert_eq!(results[2]["error"]["code"], "invalid_origin");
    assert_eq!(results[3]["error"]["code"], "invalid_identity");
    assert_eq!(results[4]["error"]["code"], "invalid_item");
    let remember = client.tool("remember").await;
    let schema = &remember["inputSchema"];
    assert_eq!(schema["properties"]["items"]["minItems"], 1);
    assert_eq!(
        schema["properties"]["idempotency_key"]["description"],
        "Binds the exact batch, including rejected items. Reuse only for an identical resend; after edits use a fresh key."
    );
    let properties = &schema["$defs"]["RememberItem"]["properties"];
    assert_eq!(
        properties["origin"]["enum"],
        json!([
            "user_statement",
            "external_source",
            "tool_observation",
            "agent_inference"
        ])
    );
    assert_eq!(properties["observed_at"]["type"], "string");
    assert_eq!(
        properties["observed_at"]["description"],
        "RFC 3339 instant with offset (not a calendar date); omit when the time is unknown."
    );
    assert_eq!(
        properties["valid_from"]["description"],
        "Start of validity as an RFC 3339 instant with offset (not a calendar date)."
    );
    assert_eq!(properties["content"]["maxLength"], 262144);
    assert_eq!(schema["properties"]["idempotency_key"]["maxLength"], 512);
    assert_eq!(properties["source_ref"]["pattern"], r"\S");
    assert_eq!(properties["interpretation"]["pattern"], r"\S");
    let description = remember["description"].as_str().expect("description");
    assert!(description.contains("idempotency_key"));
    assert!(
        !description.contains("skill://"),
        "write-only grants cannot read skills"
    );
    assert!(
        !remember["outputSchema"].to_string().contains("guidance"),
        "remember output schema must not grow a guidance field: {}",
        remember["outputSchema"]
    );
}

#[tokio::test]
async fn withdrawal_contract() {
    let mut client = Client::new().await;
    let refused = client
        .call("retract", json!({"ids":[],"reason":"retired"}))
        .await;
    assert_eq!(refused["structuredContent"]["field"], "ids");
    let schema = &client.tool("retract").await["inputSchema"];
    assert_eq!(schema["properties"]["ids"]["minItems"], 1);
    assert_eq!(schema["properties"]["ids"]["maxItems"], 64);
    assert_eq!(schema["properties"]["reason"]["pattern"], r"\S");
    assert_eq!(schema["properties"]["reason"]["maxLength"], 4096);
    let missing = client
        .call("retract", json!({"ids":["src_absent"],"reason":"retired"}))
        .await;
    assert_eq!(
        missing["structuredContent"],
        json!({"results":[{"id":"src_absent","status":"unavailable"}]})
    );
}

#[tokio::test]
async fn receipt_output() {
    let mut client = Client::new().await;
    let remember = client.tool("remember").await;
    let retract = client.tool("retract").await;
    assert_eq!(remember["outputSchema"]["type"], "object");
    assert_eq!(retract["outputSchema"]["type"], "object");
    let stored = client
        .call("remember", json!({"items":[{"content":"Atlas"}]}))
        .await;
    let id = stored["structuredContent"]["results"][0]["id"]
        .as_str()
        .expect("assigned id");
    let withdrawal = client
        .call(
            "retract",
            json!({"ids":[id],"reason":"The probe was connected to staging."}),
        )
        .await;
    assert_eq!(
        withdrawal["structuredContent"],
        json!({"results":[{"id":id,"status":"retracted"}]})
    );
}

#[tokio::test]
async fn addressed_output() {
    let mut client = Client::new().await;
    let stored=client.call("remember",json!({"items":[{"content":"Atlas uses PostgreSQL in production.","origin":"tool_observation"}]})).await;
    let id = stored["structuredContent"]["results"][0]["id"]
        .as_str()
        .expect("assigned id");
    let page = client
        .call("recall", json!({"ids":[id,"src_absent"]}))
        .await;
    let payload = &page["structuredContent"];
    assert_eq!(
        payload["items"][0]["attribution"],
        json!({"declared_origin":"tool_observation"}),
        "{payload}"
    );
    assert_eq!(payload["items"][1], json!({"status":"unavailable"}));
    assert_eq!(payload["coverage"], "partial");
    assert_eq!(
        client.tool("recall").await["outputSchema"]["type"],
        "object"
    );
}

#[tokio::test]
async fn retired_mentions_absent_from_addressed_and_snapshot_reads() {
    let mut client = Client::new().await;
    let stored = client
        .call(
            "remember",
            json!({"items":[{"content":"Atlas uses PostgreSQL in production."}]}),
        )
        .await;
    let id = stored["structuredContent"]["results"][0]["id"]
        .as_str()
        .expect("assigned id");
    let page = client.call("recall", json!({"ids":[id,id]})).await;
    let payload = &page["structuredContent"];
    assert_eq!(payload["items"][0]["id"], id);
    assert_eq!(payload["items"][1]["id"], id);
    assert!(payload["items"][0].get("processing").is_none());
    assert_eq!(payload["limitations"], json!(["unversioned_sources"]));
    assert_eq!(payload["coverage"], "partial");
    let replay = client
        .call("recall", json!({"ids":[id],"snapshot":payload["snapshot"]}))
        .await;
    let replay = &replay["structuredContent"];
    assert!(replay["items"][0].get("processing").is_none());
    assert_eq!(replay["items"][0]["id"], id);
    assert_eq!(replay["limitations"], json!(["unversioned_sources"]));
}

#[tokio::test]
async fn retired_mentions_absent_from_full_search_and_schema() {
    let mut client = Client::new().await;
    let stored = client
        .call(
            "remember",
            json!({"items":[{"content":"Atlas uses PostgreSQL in production."}]}),
        )
        .await;
    let id = stored["structuredContent"]["results"][0]["id"]
        .as_str()
        .expect("assigned id");
    let page = client
        .call("recall", json!({"query":"Atlas","detail":"full"}))
        .await;
    let item = &page["structuredContent"]["items"][0];
    assert_eq!(item["id"], id);
    assert_eq!(item["content"], "Atlas uses PostgreSQL in production.");
    assert!(item.get("processing").is_none());
    let schema = client.tool("recall").await["outputSchema"].to_string();
    assert!(!schema.contains("mentions"));
    assert!(!schema.contains("processing"));
}

#[tokio::test]
async fn handle_refusal() {
    let mut client = Client::new().await;
    let refused = client.call("recall", json!({"cursor":"cursor_B"})).await;
    let error = &refused["structuredContent"];
    assert_eq!(refused["isError"], true);
    assert_eq!(error["code"], "cursor_invalidated");
    assert_eq!(error["field"], "cursor");
    assert_eq!(error["retryable"], false);
    assert!(error.get("items").is_none());
    let refused = client
        .call(
            "recall",
            json!({"query":"Atlas production database","snapshot":"snapshot_A"}),
        )
        .await;
    let error = &refused["structuredContent"];
    assert_eq!(error["code"], "snapshot_invalidated");
    assert_eq!(error["field"], "snapshot");
    assert_eq!(error["retryable"], false);
    assert!(!error.to_string().contains("snapshot_A"));
}

#[path = "common/budget_claim.rs"]
mod claim_fixture;

#[tokio::test]
async fn example_claim_withdrawal_replay() {
    let (_db, service, claim) = claim_fixture::budget_claim().await;
    let mut client = Client::with_service(service);
    let args = json!({"ids":[claim],"reason":"The probe was connected to staging."});
    let first = client.call("retract", args.clone()).await;
    assert_eq!(
        first["structuredContent"],
        json!({"results":[{"id":claim,"status":"retracted"}]})
    );
    let replay = client.call("retract", args).await;
    assert_eq!(
        replay["structuredContent"],
        json!({"results":[{"id":claim,"status":"already_retracted"}]})
    );
}

#[tokio::test]
async fn example_alias_and_procedure() {
    let mut client = Client::new().await;
    let text = "Atlas staging rebuild failed while the writer was active. It succeeded after the writer stopped.";
    let interpretation = "Check for active writers before a rebuild.";
    let saved=client.call("remember",json!({"items":[
         {"content":"Observer 47 is Mara Hale.","identity":{"name":"Mara Hale","aliases":["Observer 47"]}},
         {"content":text,"interpretation":interpretation}
    ]})).await;
    let ids = &saved["structuredContent"]["results"];
    let result = client.call("recall", json!({"query":"Observer 47"})).await;
    let binding = &result["structuredContent"]["subject"]["Resolved"]["bindings"][0];
    assert_eq!(binding["name"], "Mara Hale", "{result}");
    assert_eq!(binding["source_id"], ids[0]["id"]);
    let procedure = client.call("recall", json!({"ids":[ids[1]["id"]]})).await;
    let item = &procedure["structuredContent"]["items"][0];
    assert_eq!(item["content"], text);
    assert_eq!(item["attribution"]["interpretation"], interpretation);
}

#[tokio::test]
async fn example_window_refinement_and_continuation() {
    let mut client = Client::new().await;
    let content = "Atlas deployment observations production database ".repeat(120);
    let saved = client
        .call(
            "remember",
            json!({"items":[{"content":content,"observed_at":"2026-11-18T12:00:00Z"}]}),
        )
        .await;
    let id = saved["structuredContent"]["results"][0]["id"]
        .as_str()
        .expect("stored");
    let result=client.call("recall",json!({"query":"Atlas deployment observations","window":{"from":"2026-11-01","before":"2026-12-01","axis":"observation"}})).await;
    let page = &result["structuredContent"];
    assert_eq!(page["items"][0]["id"], id, "{page}");
    assert_eq!(page["window"]["axis"], "observation");
    let refined = client
        .call(
            "recall",
            json!({"query":"Atlas production database","snapshot":page["snapshot"]}),
        )
        .await;
    let next = &refined["structuredContent"];
    assert_eq!(next["items"][0]["id"], id, "{next}");
    let more = client
        .call("recall", json!({"cursor":next["cursor"]}))
        .await;
    let continuation = &more["structuredContent"];
    assert_eq!(continuation["items"][0]["id"], id, "{continuation}");
    assert_eq!(
        continuation["source_offset"],
        next["items"][0]["content"]
            .as_str()
            .unwrap()
            .chars()
            .count()
    );
}

const CLAIM_TEXT: &str = "subject: Atlas; dimension: budget; value: 30";

async fn with_projected_claim(quote: &str) -> (common::TestMemory, String, String) {
    with_projected_fact(quote, quote).await
}

async fn with_projected_fact(content: &str, quote: &str) -> (common::TestMemory, String, String) {
    use memory_mcp::storage::DbClient;
    let mut memory = common::TestMemory::new(false).await;
    memory.service = common::exposing_claims(memory.service).unwrap();
    let atlas = common::resolve_entity(&memory.service, "project", "Atlas")
        .await
        .unwrap();
    let source = store_observation(&memory.service, content)
        .await
        .unwrap()
        .source_id;
    let episodes = memory
        .db_client
        .query(
            "SELECT VALUE episode_id FROM agent_source_identity WHERE public_id=$id",
            Some(json!({"id":source})),
            "org",
        )
        .await
        .unwrap();
    let episode = episodes[0].as_str().unwrap();
    memory
        .service
        .add_fact(
            "attribute",
            CLAIM_TEXT,
            quote,
            episode,
            "2026-03-01T00:00:00Z".parse().unwrap(),
            1.0,
            vec![atlas],
            vec![],
            memory_mcp::models::Provenance::agent_observation(episode),
        )
        .await
        .unwrap();
    let claims = memory
        .db_client
        .query(
            "SELECT VALUE public_id FROM agent_assertion_identity",
            None,
            "org",
        )
        .await
        .unwrap();
    (
        memory,
        source,
        claims[0].as_str().expect("public claim").to_owned(),
    )
}

async fn migrated_claim() -> (Client, String, String) {
    use memory_mcp::storage::DbClient;
    let (memory, source, claim) = with_projected_claim(CLAIM_TEXT).await;
    memory.db_client.query("UPDATE episode SET known_revision=NONE; UPDATE fact SET known_revision=NONE; UPDATE claim SET known_revision=NONE;",None,"org").await.unwrap();
    (Client::with_service(memory.service), source, claim)
}

#[tokio::test]
async fn current_recall_finds_migrated_evidence_without_inventing_history() {
    let (mut client, source, claim) = migrated_claim().await;
    let found = client.call("recall", json!({"query":"Atlas budget"})).await;
    let page = &found["structuredContent"];
    assert_eq!(page["items"][0]["id"], claim, "{page}");
    assert_eq!(page["items"][0]["evidence"][0]["source_id"], source);
    assert!(
        page["limitations"]
            .as_array()
            .unwrap()
            .contains(&json!("unversioned_sources"))
    );
    let next = client
        .call(
            "recall",
            json!({"ids":[source,claim],"snapshot":page["snapshot"]}),
        )
        .await;
    let items = &next["structuredContent"]["items"];
    assert_eq!(items[0]["id"], source, "{items}");
    assert!(items[0]["recorded_at"].is_null());
    assert_eq!(items[1]["id"], claim);
}

#[tokio::test]
async fn explicit_history_excludes_migrated_evidence_without_a_revision() {
    let (mut client, source, claim) = migrated_claim().await;
    let history = client
        .call(
            "recall",
            json!({"ids":[source,claim],"known_at":"2026-12-01T00:00:00Z"}),
        )
        .await;
    let page = &history["structuredContent"];
    assert_eq!(
        page["items"],
        json!([{"status":"unavailable"},{"status":"unavailable"}]),
        "{page}"
    );
    let next = client
        .call(
            "recall",
            json!({"query":"Atlas budget","snapshot":page["snapshot"]}),
        )
        .await;
    assert_eq!(next["structuredContent"]["items"], json!([]), "{next}");
}

#[tokio::test]
async fn projected_claim_by_id_has_visible_grounding() {
    let (memory, source, claim) = with_projected_claim(CLAIM_TEXT).await;
    let mut client = Client::with_service(memory.service);
    let response = client.call("recall", json!({"ids":[claim]})).await;
    let item = &response["structuredContent"]["items"][0];
    assert_eq!(item["id"], claim, "{response}");
    assert_eq!(item["content"], CLAIM_TEXT);
    assert_eq!(
        item["evidence"],
        json!([{"source_id":source,"quote":CLAIM_TEXT}])
    );
    assert!(item.get("support").is_none());
}

#[tokio::test]
async fn projected_claim_search_returns_citable_id() {
    let (memory, source, claim) = with_projected_claim(CLAIM_TEXT).await;
    let mut client = Client::with_service(memory.service);
    let response = client.call("recall", json!({"query":"Atlas budget"})).await;
    let item = &response["structuredContent"]["items"][0];
    assert_eq!(item["id"], claim, "{response}");
    assert_eq!(
        item["evidence"],
        json!([{"source_id":source,"quote":CLAIM_TEXT}])
    );
    assert!(item.get("support").is_none());
}

#[tokio::test]
async fn projected_claim_withdrawal_invalidates_pinned_access() {
    let (memory, _, claim) = with_projected_claim(CLAIM_TEXT).await;
    let mut client = Client::with_service(memory.service);
    let before = client.call("recall", json!({"ids":[claim]})).await;
    assert_eq!(before["structuredContent"]["items"][0]["id"], claim);
    let withdrawn = client
        .call("retract", json!({"ids":[claim],"reason":"wrong"}))
        .await;
    assert_eq!(
        withdrawn["structuredContent"]["results"][0]["status"],
        "retracted"
    );
    let replay=client.call("recall",json!({"ids":[claim,"claim_missing"],"snapshot":before["structuredContent"]["snapshot"]})).await;
    assert_eq!(
        replay["structuredContent"]["items"],
        json!([{"status":"unavailable"},{"status":"unavailable"}])
    );
}

#[tokio::test]
async fn projected_claim_quote_below_brief_limit() {
    check_brief_quote(299, false).await;
}

#[tokio::test]
async fn projected_claim_quote_at_brief_limit() {
    check_brief_quote(300, false).await;
}

#[tokio::test]
async fn projected_claim_quote_above_brief_limit() {
    check_brief_quote(301, true).await;
}

async fn check_brief_quote(length: usize, truncated: bool) {
    let prefix = format!("{CLAIM_TEXT} \"🦀");
    let quote = format!("{prefix}{}", "Ж".repeat(length - prefix.chars().count()));
    let (memory, _, claim) = with_projected_claim(&quote).await;
    let mut client = Client::with_service(memory.service);
    let response = client
        .call("recall", json!({"ids":[claim],"detail":"brief"}))
        .await;
    let body = &response["structuredContent"];
    assert_eq!(
        body["items"][0]["evidence"][0]["quote"],
        quote.chars().take(300).collect::<String>()
    );
    assert_eq!(
        body["limitations"]
            .as_array()
            .is_some_and(|codes| codes.contains(&json!("incomplete_citation"))),
        truncated
    );
}

#[tokio::test]
async fn projected_claim_rechecks_fact_policy() {
    use memory_mcp::storage::DbClient;
    let (memory, _, claim) = with_projected_claim(CLAIM_TEXT).await;
    let mut client = Client::with_service(memory.service);
    let before = client.call("recall", json!({"ids":[claim]})).await;
    assert_eq!(before["structuredContent"]["items"][0]["id"], claim);
    memory
        .db_client
        .query("UPDATE fact SET policy_tags=['private']", None, "org")
        .await
        .unwrap();
    let result=client.call("recall",json!({"ids":[claim,"claim_missing"],"snapshot":before["structuredContent"]["snapshot"]})).await;
    assert_eq!(
        result["structuredContent"]["items"],
        json!([{"status":"unavailable"},{"status":"unavailable"}])
    );
}

#[tokio::test]
async fn reference_admission_limits_precede_visibility_and_correction_lookup() {
    let mut client = Client::new().await;
    let id = |bytes| format!("{}{}", "я".repeat(63), "x".repeat(bytes - 126));
    let observation = |bytes| json!({"content":"Atlas","based_on":[id(bytes)]});
    let correction = |bytes| json!({"content":"Atlas","corrects":id(bytes)});
    let basis = |count| json!({"content":"Atlas","based_on":vec!["src_absent";count]});
    let reply = client
        .call(
            "remember",
            json!({"items":[
                observation(127usize), observation(128), observation(129),
                correction(127), correction(128), correction(129),
                basis(63), basis(64), basis(65)
            ]}),
        )
        .await;
    let codes = reply["structuredContent"]["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["error"]["code"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        codes,
        [
            "reference_unavailable",
            "reference_unavailable",
            "invalid_item",
            "correction_unavailable",
            "correction_unavailable",
            "invalid_item",
            "reference_unavailable",
            "reference_unavailable",
            "invalid_item",
        ]
    );
}

// Mixed UTF-8 and escaping ensure arguments are checked after JSON decoding.
fn boundary_text(bytes: usize) -> String {
    let prefix = "я\"\\";
    format!("{prefix}{}", "a".repeat(bytes - prefix.len()))
}

async fn check_admission(tool: &str, limit: usize, request: impl Fn(usize) -> Value) {
    let mut client = Client::new().await;
    let below = client.call(tool, request(limit - 1)).await;
    assert_ne!(below["isError"], true);
    let at = client.call(tool, request(limit)).await;
    assert_ne!(at["isError"], true);
    let above = client.call(tool, request(limit + 1)).await;
    assert_eq!(above["structuredContent"]["code"], "invalid_arguments");
}

#[tokio::test]
async fn trial_boundary_retry_key() {
    check_admission(
        "remember",
        512,
        |n| json!({"items":[{"content":"Atlas"}],"idempotency_key":boundary_text(n)}),
    )
    .await;
}

#[tokio::test]
async fn trial_boundary_query() {
    check_admission("recall", 4096, |n| json!({"query":boundary_text(n)})).await;
}

#[tokio::test]
async fn trial_boundary_withdrawal_reason() {
    check_admission(
        "retract",
        4096,
        |n| json!({"ids":["src_absent"],"reason":boundary_text(n)}),
    )
    .await;
}

#[tokio::test]
async fn trial_boundary_source_bytes() {
    check_admission(
        "remember",
        256 * 1024,
        |n| json!({"items":[{"content":boundary_text(n)}]}),
    )
    .await;
}

#[tokio::test]
async fn trial_boundary_item_count() {
    check_admission(
        "remember",
        64,
        |n| json!({"items":vec![json!({"content":false});n]}),
    )
    .await;
}

#[tokio::test]
async fn trial_boundary_addressed_count() {
    check_admission("recall", 64, |n| json!({"ids":vec!["src_absent";n]})).await;
}

#[cfg(feature = "streamable-http")]
#[tokio::test]
async fn negotiated_boundary_counts_reserialized_escaped_arguments() {
    let args = |suffix: &str| json!({"items":[{"content":format!("я\"\\{suffix}")}]});
    let limit = args("a").to_string().len();
    let mcp = MemoryMcp::new(common::make_service().await).with_task_sync_max_bytes(limit);
    let (server, client) = tokio::io::duplex(128 * 1024);
    let worker = tokio::spawn(async move { mcp.serve(server).await });
    let mut io = BufReader::new(client);
    let mut submit = async |suffix: &str| {
        let params = json!({"name":"remember","arguments":args(suffix),"_meta":{
            "io.modelcontextprotocol/protocolVersion":"2026-07-28",
            "io.modelcontextprotocol/clientInfo":{"name":"task","version":"1"},
            "io.modelcontextprotocol/clientCapabilities":{"extensions":{"io.modelcontextprotocol/tasks":{}}}
        }});
        agent_stdio::frame(&mut io, "tools/call", params).await.0
    };
    assert_eq!(
        submit("").await["result"]["structuredContent"]["results"][0]["status"],
        "stored"
    );
    assert_eq!(
        submit("a").await["result"]["structuredContent"]["results"][0]["status"],
        "stored"
    );
    assert!(submit("ab").await["result"]["taskId"].is_string());
    worker.abort();
}

#[tokio::test]
async fn escaped_withdrawal_receipt_keeps_all_maximum_positions() {
    let mut client = Client::new().await;
    let ids = vec!["\u{1}".repeat(128); 64];
    let (frame, bytes) = agent_stdio::framed_request(
        &mut client.io,
        "tools/call",
        json!({
            "name":"retract","arguments":{"ids":ids,"reason":"retired"}
        }),
    )
    .await;
    let results = frame["result"]["structuredContent"]["results"]
        .as_array()
        .unwrap();
    assert_eq!(results.len(), 64);
    assert_eq!(results.last().unwrap()["id"], ids[63]);
    assert!(bytes <= 128 * 1024, "{bytes}");
}

#[tokio::test]
async fn nested_identity_ends_at_alias_strings_without_losing_sibling_positions() {
    let mut client = Client::new().await;
    let response = client.call("remember",json!({"items":[
        {"content":"Atlas"},
        {"content":"Atlas is Project A","identity":{"name":"Atlas","aliases":["Project A"]}},
        {"content":"Bad alias","identity":{"name":"Atlas","aliases":[["Project A"]]}}
    ]})).await;
    let positions = &response["structuredContent"]["results"];
    assert_eq!(positions[0]["status"], "stored");
    assert_eq!(positions[1]["status"], "stored");
    assert_eq!(positions[2]["error"]["field"], "identity");
    assert_eq!(positions[2]["error"]["code"], "invalid_item");
}

#[tokio::test]
async fn selective_withdrawal_keeps_only_the_independently_quoted_sibling() {
    use memory_mcp::storage::DbClient;
    const LOCATION: &str = "subject: Atlas; dimension: location; value: Paris";
    let (memory, source, budget) =
        with_projected_fact(&format!("{CLAIM_TEXT}\n{LOCATION}"), CLAIM_TEXT).await;
    let atlas = common::resolve_entity(&memory.service, "project", "Atlas")
        .await
        .unwrap();
    let rows = memory
        .db_client
        .query(
            "SELECT VALUE episode_id FROM agent_source_identity WHERE public_id=$id",
            Some(json!({"id":source})),
            "org",
        )
        .await
        .unwrap();
    let episode = rows[0].as_str().unwrap();
    memory
        .service
        .add_fact(
            "attribute",
            LOCATION,
            LOCATION,
            episode,
            "2026-03-01T00:00:00Z".parse().unwrap(),
            1.,
            vec![atlas],
            vec![],
            memory_mcp::models::Provenance::agent_observation(episode),
        )
        .await
        .unwrap();
    let claims = memory
        .db_client
        .query(
            "SELECT VALUE public_id FROM agent_assertion_identity WHERE public_id != $budget",
            Some(json!({"budget":budget})),
            "org",
        )
        .await
        .unwrap();
    let location = claims[0].as_str().unwrap();
    let mut client = Client::with_service(memory.service);
    let response = client
        .call("retract", json!({"ids":[budget],"reason":"incorrect"}))
        .await;
    assert_eq!(
        response["structuredContent"]["results"][0]["status"],
        "retracted"
    );
    let response = client
        .call("recall", json!({"ids":[budget,source,location]}))
        .await;
    let items = &response["structuredContent"]["items"];
    assert_eq!(items[0], json!({"status":"unavailable"}));
    assert_eq!(items[1], json!({"status":"unavailable"}));
    assert_eq!(items[2]["content"], LOCATION, "{response}");
    assert_eq!(
        items[2]["evidence"],
        json!([{"source_id":source,"quote":LOCATION}])
    );
    assert!(!response.to_string().contains("budget"));
}

#[tokio::test]
async fn attribution_that_cannot_fit_recall_is_rejected_per_item() {
    let mut client = Client::new().await;
    let escaped = format!("text{}", "\u{0001}".repeat(6000));
    let response = client
        .call(
            "remember",
            json!({"items":[
                {"content":"Atlas","source_ref": escaped},
                {"content":"Atlas","interpretation": escaped},
                {"content":"Atlas","source_ref":"review"}
            ]}),
        )
        .await;
    let positions = &response["structuredContent"]["results"];
    assert_eq!(positions[0]["error"]["field"], "source_ref");
    assert_eq!(positions[1]["error"]["field"], "interpretation");
    assert_eq!(positions[2]["status"], "stored");
}

#[tokio::test]
async fn claim_reference_follows_the_current_claim_policy_and_withdrawal() {
    use memory_mcp::storage::DbClient;
    let (memory, _, claim) = with_projected_claim(CLAIM_TEXT).await;
    let mut client = Client::with_service(memory.service);
    let args = json!({"items":[{"content":"Atlas estimate","based_on":[claim]}],"idempotency_key":"estimate"});
    let saved = client.call("remember", args.clone()).await;
    let id = saved["structuredContent"]["results"][0]["id"]
        .as_str()
        .expect("visible claim accepted");
    let selection = json!({"ids":[id]});
    let read = client.call("recall", selection.clone()).await;
    assert_eq!(
        read["structuredContent"]["items"][0]["attribution"]["based_on"],
        json!([claim])
    );
    memory
        .db_client
        .query("UPDATE fact SET policy_tags=['private']", None, "org")
        .await
        .unwrap();
    let hidden = client.call("recall", selection.clone()).await;
    assert_eq!(
        hidden["structuredContent"]["items"][0],
        json!({"status":"unavailable"})
    );
    let denied = client.call("remember", args.clone()).await;
    assert_eq!(
        denied["structuredContent"]["results"][0]["error"]["code"],
        "reference_unavailable"
    );
    memory
        .db_client
        .query("UPDATE fact SET policy_tags=[]", None, "org")
        .await
        .unwrap();
    let retry = client.call("remember", args).await;
    assert_eq!(retry["structuredContent"]["results"][0]["id"], id);
    client
        .call("retract", json!({"ids":[claim],"reason":"incorrect"}))
        .await;
    let withdrawn = client.call("recall", selection).await;
    assert_eq!(
        withdrawn["structuredContent"]["items"][0],
        json!({"status":"unavailable"})
    );
}

async fn example(client: &mut Client, path: &str) -> Value {
    let file = request(
        &mut client.io,
        "resources/read",
        json!({"uri":format!("skill://{path}")}),
    )
    .await;
    let body = file["result"]["contents"][0]["text"]
        .as_str()
        .expect("served skill");
    let (_, block) = body.split_once("```json\n").expect("example");
    serde_json::from_str(block.split_once("\n```").expect("closed block").0).expect("JSON")
}

#[tokio::test]
async fn served_examples_complete_memory_lifecycle() {
    let mut client = Client::new().await;
    let args = example(&mut client, "memory-capture/SKILL.md").await;
    let stored = client.call("remember", args).await;
    let receipt = &stored["structuredContent"]["results"][0];
    assert_eq!(receipt["status"], "stored", "{stored}");
    let query = example(&mut client, "memory-recall/SKILL.md").await;
    let read = client.call("recall", query).await;
    assert!(read["structuredContent"]["coverage"].is_string(), "{read}");
    let past = example(&mut client, "memory-recall/references/temporal.md").await;
    let history = client.call("recall", past).await;
    assert!(
        history["structuredContent"]["coverage"].is_string(),
        "{history}"
    );
    let mut withdrawal = example(&mut client, "memory-maintenance/SKILL.md").await;
    withdrawal["ids"][0] = receipt["id"].clone();
    let result = client.call("retract", withdrawal).await;
    assert_eq!(
        result["structuredContent"]["results"][0]["status"], "retracted",
        "{result}"
    );
}

#[tokio::test]
async fn question_cursor_replays_the_same_resolved_alias_and_evidence() {
    let mut client = Client::new().await;
    let text = format!("Cora tracked soil moisture. {}", "Details. ".repeat(45));
    client
        .call(
            "remember",
            json!({"items":[
                {"content":"Roster confirmed.","identity":{"name":"Cora","aliases":["Keeper 12"]}},
                {"content":text}
            ]}),
        )
        .await;
    let response = client
        .call(
            "recall",
            json!({"query":"What did Keeper 12 track?", "detail":"brief"}),
        )
        .await;
    let first = &response["structuredContent"];
    assert_eq!(first["subject"]["Resolved"]["matched"], "keeper 12");
    let response = client
        .call("recall", json!({"cursor":first["cursor"]}))
        .await;
    let next = &response["structuredContent"];
    assert_eq!(next["subject"], first["subject"]);
    assert_eq!(next["items"][0]["id"], first["items"][0]["id"]);
    assert_eq!(next["items"][0]["content"], &text[300..]);
}

#[tokio::test]
async fn russian_case_question_keeps_subject_and_identifier_on_the_wire() {
    let mut client = Client::new().await;
    let answer = "Блок Б-4 лежит на второй полке.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":answer},
                {"content":"Блок Б-40 лежит на первой полке."},
                {"content":"Шнур Б-4 лежит на верхней полке."}
            ]}),
        )
        .await;
    let response = client
        .call("recall", json!({"query":"На какой полке лежит блок Б-4?"}))
        .await;
    let items = response["structuredContent"]["items"]
        .as_array()
        .expect("search results");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["content"], answer);
    assert_ne!(items[0]["partial_match"], true);
}

#[tokio::test]
async fn question_grammar_on_a_miss_keeps_all_content_words_and_labels_the_result() {
    let mut client = Client::new().await;
    let answer = "Aster crossed the lake at pier B-2.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":answer},
                {"content":"Aster crossed the lake at pier B-20."},
                {"content":"Aster visited the lake at pier B-2."},
                {"content":"Maple crossed the lake at pier B-2."}
            ]}),
        )
        .await;
    let response = client
        .call("recall", json!({"query":"Which lake did Aster cross B-2?"}))
        .await;
    let items = response["structuredContent"]["items"]
        .as_array()
        .expect("query");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["content"], answer);
    assert_eq!(items[0]["partial_match"], true);
}

#[tokio::test]
async fn descriptive_search_keeps_the_indexed_spelling_of_a_place_name() {
    let mut client = Client::new().await;
    let target = "Andes expedition clothing checklist.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":target},
                {"content":"Polar expedition clothing and provisions."}
            ]}),
        )
        .await;

    let response = client
        .call(
            "recall",
            json!({"query":"expedition Andes clothing permits"}),
        )
        .await;

    let items = response["structuredContent"]["items"]
        .as_array()
        .expect("leads");
    assert_eq!(items.len(), 1, "{response}");
    assert_eq!(items[0]["content"], target, "{response}");
    assert_eq!(items[0]["partial_match"], true);
}

#[tokio::test]
async fn long_description_surfaces_a_limited_lead_only_after_an_ordinary_miss() {
    let mut client = Client::new().await;
    let lead = "Juniper K-17 greenhouse ventilation uses the west vents.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":lead},
                {"content":"Juniper K-170 greenhouse ventilation summer timing"},
                {"content":"Juniper K-17 greenhouse"},
                {"content":"Ash K-17 greenhouse ventilation summer timing"}
            ]}),
        )
        .await;
    let response = client.call("recall", json!({
        "query":"Juniper K-17 greenhouse ventilation summer timing override exceptions weekend"
    })).await;
    let body = &response["structuredContent"];
    let items = body["items"].as_array().expect("query");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["content"], lead);
    assert_eq!(items[0]["partial_match"], true);
    assert_eq!(body["coverage"], "partial");
    assert!(
        body["limitations"]
            .as_array()
            .expect("limitations")
            .contains(&json!("partial_matches_only"))
    );
    assert!(
        body["guidance"]
            .as_str()
            .expect("guidance")
            .contains("partial_match")
    );
}

#[tokio::test]
async fn explicit_expansion_does_not_mix_weak_leads_into_a_strict_selection() {
    let mut client = Client::new().await;
    let query = "Juniper greenhouse ventilation summer timing override exceptions weekend";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":query}, {"content":"Juniper greenhouse ventilation"}
            ]}),
        )
        .await;
    let response = client
        .call("recall", json!({"query":query,"include_partial":true}))
        .await;
    let items = response["structuredContent"]["items"]
        .as_array()
        .expect("query");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["content"], query);
}

#[tokio::test]
async fn partial_only_coverage_follows_the_original_selection_across_cursors() {
    let mut client = Client::new().await;
    let lead = format!(
        "Juniper greenhouse ventilation. {}",
        "Calibration pending. ".repeat(20)
    );
    client
        .call("remember", json!({"items":[{"content":lead}]}))
        .await;
    let page = client.call("recall", json!({
        "query":"Juniper greenhouse ventilation summer timing override exceptions weekend","detail":"brief"
    })).await;
    let next = client
        .call(
            "recall",
            json!({"cursor":page["structuredContent"]["cursor"]}),
        )
        .await;
    let body = &next["structuredContent"];
    assert_eq!(body["items"][0]["content"], &lead[300..]);
    assert_eq!(body["items"][0]["partial_match"], true);
    assert_eq!(body["coverage"], "partial");
    assert!(
        body["limitations"]
            .as_array()
            .expect("limitations")
            .contains(&json!("partial_matches_only"))
    );
}

#[tokio::test]
async fn scattered_recall_keeps_strict_hits_and_surfaces_the_best_supported_alternative() {
    let mut client = Client::new().await;
    let minutes = format!(
        "Solstice permits 17. {} Archive bus shelter locations.",
        "Meeting adjourned. ".repeat(20)
    );
    let relevant = "Solstice bus shelter permits 17 must be renewed in May.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":minutes},
                {"content":relevant},
                {"content":"Solstice bus shelter permits 170 expired."},
                {"content":"Solstice bus shelter 17"},
                {"content":"Meridian bus shelter permits 17"}
            ]}),
        )
        .await;
    let response = client
        .call(
            "recall",
            json!({"query":"Solstice bus shelter permits archive 17"}),
        )
        .await;
    let body = &response["structuredContent"];
    let items = body["items"].as_array().expect("query");
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["content"], minutes);
    assert!(items[0].get("partial_match").is_none());
    assert_eq!(items[1]["content"], relevant);
    assert_eq!(items[1]["partial_match"], true);
    assert!(
        body["guidance"]
            .as_str()
            .expect("guidance")
            .contains("partial_match")
    );
}

#[tokio::test]
async fn scattered_recall_respects_an_explicit_request_to_skip_additions() {
    let mut client = Client::new().await;
    let minutes = format!(
        "Solstice permits. {} Archive bus shelter locations.",
        "Meeting adjourned. ".repeat(20)
    );
    client
        .call(
            "remember",
            json!({"items":[
                {"content":minutes}, {"content":"Solstice bus shelter permits"}
            ]}),
        )
        .await;
    let response = client
        .call(
            "recall",
            json!({"query":"Solstice bus shelter permits archive","include_partial":false}),
        )
        .await;
    let items = response["structuredContent"]["items"]
        .as_array()
        .expect("query");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["content"], minutes);
}

#[tokio::test]
async fn scattered_recall_detects_a_joint_passage_even_late_in_a_source() {
    let mut client = Client::new().await;
    let minutes = format!(
        "{} Solstice archive for bus shelter permits.",
        "Meeting adjourned. ".repeat(20)
    );
    client
        .call(
            "remember",
            json!({"items":[
                {"content":minutes}, {"content":"Solstice bus shelter permits"}
            ]}),
        )
        .await;
    let response = client
        .call(
            "recall",
            json!({"query":"Solstice bus shelter permits archive"}),
        )
        .await;
    let items = response["structuredContent"]["items"]
        .as_array()
        .expect("query");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["content"], minutes);
}

async fn remember_scattered_minutes(client: &mut Client, notes: &[String]) -> Value {
    let minutes = format!(
        "Solstice permits. {} Archive bus shelter locations.",
        "Meeting adjourned. ".repeat(20)
    );
    let items = std::iter::once(&minutes)
        .chain(notes)
        .map(|content| json!({"content":content}))
        .collect::<Vec<_>>();
    let receipt = client.call("remember", json!({"items":items})).await;
    let results = &receipt["structuredContent"]["results"];
    assert_eq!(results.as_array().expect("batch").len(), items.len());
    assert!(
        results
            .as_array()
            .expect("batch")
            .iter()
            .all(|item| item["status"] == "stored")
    );
    results.clone()
}

#[tokio::test]
async fn scattered_recall_bounds_only_unsolicited_additions() {
    let mut client = Client::new().await;
    let notes = (1..=12)
        .map(|i| format!("Solstice bus shelter permits, route {i}"))
        .collect::<Vec<_>>();
    remember_scattered_minutes(&mut client, &notes).await;
    let query = "Solstice bus shelter permits archive";
    let initial = client.call("recall", json!({"query":query})).await;
    let body = &initial["structuredContent"];
    let automatic = body["items"].as_array().expect("selection");
    assert_eq!(automatic.len(), 9);
    let expanded = client
        .call(
            "recall",
            json!({"query":query, "snapshot":body["snapshot"], "include_partial":true}),
        )
        .await;
    let all = expanded["structuredContent"]["items"]
        .as_array()
        .expect("expanded");
    assert_eq!(all.len(), 13);
    assert!(all.starts_with(automatic));
}

#[tokio::test]
async fn scattered_recall_fits_additions_within_one_full_source_in_unicode_scalars() {
    let mut client = Client::new().await;
    let shorter = format!("Solstice bus shelter permits. {}", "山".repeat(4_000));
    let longer = format!("Solstice bus shelter permits. {}", "海".repeat(4_100));
    remember_scattered_minutes(&mut client, &[shorter, longer]).await;
    let response = client
        .call(
            "recall",
            json!({"query":"Solstice bus shelter permits archive","detail":"full"}),
        )
        .await;
    let body = &response["structuredContent"];
    let items = body["items"].as_array().expect("query");
    assert_eq!(items.len(), 2);
    assert_eq!(items[1]["partial_match"], true);
    assert!(body.get("cursor").is_none());
}

#[tokio::test]
async fn scattered_recall_ignores_a_withdrawn_joint_match_even_on_an_old_snapshot() {
    let mut client = Client::new().await;
    let query = "Solstice bus shelter permits archive";
    let related = "Solstice bus shelter permits";
    let receipt = remember_scattered_minutes(&mut client, &[query.into(), related.into()]).await;
    let first = client.call("recall", json!({"query":query})).await;
    let removed = client
        .call(
            "retract",
            json!({"ids":[receipt[1]["id"]],"reason":"superseded"}),
        )
        .await;
    assert_eq!(
        removed["structuredContent"]["results"][0]["status"],
        "retracted"
    );
    let response = client
        .call(
            "recall",
            json!({"query":query,"snapshot":first["structuredContent"]["snapshot"]}),
        )
        .await;
    let items = response["structuredContent"]["items"]
        .as_array()
        .expect("query");
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["id"], receipt[0]["id"]);
    assert_eq!(items[1]["content"], related);
    assert_eq!(items[1]["partial_match"], true);
}

#[tokio::test]
async fn expanded_recall_keeps_exact_hits_first_and_adds_distinct_related_sources() {
    let mut client = Client::new().await;
    let query = "Atlas backup restore policy";
    let related = "Atlas backup restore";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":query}, {"content":related}, {"content":"Zephyr backup restore policy"}
            ]}),
        )
        .await;
    let first = client.call("recall", json!({"query":query})).await;
    let body = &first["structuredContent"];
    assert_eq!(body["items"].as_array().expect("strict").len(), 1);
    let response = client
        .call(
            "recall",
            json!({"query":query, "snapshot":body["snapshot"], "include_partial":true}),
        )
        .await;
    let hits = response["structuredContent"]["items"]
        .as_array()
        .expect("expanded");
    assert_eq!(
        hits.iter().map(|x| &x["content"]).collect::<Vec<_>>(),
        [&json!(query), &json!(related)]
    );
}

#[tokio::test]
async fn expanded_recall_rejects_addressed_selection() {
    let mut client = Client::new().await;
    let response = client
        .call(
            "recall",
            json!({"ids":["src_absent"],"include_partial":true}),
        )
        .await;
    assert_eq!(response["structuredContent"]["code"], "invalid_arguments");
}

#[tokio::test]
async fn expanded_recall_does_not_admit_later_partial_evidence_on_a_snapshot() {
    let mut client = Client::new().await;
    let query = "Atlas backup restore policy";
    client
        .call("remember", json!({"items":[{"content":query}]}))
        .await;
    let first = client.call("recall", json!({"query":query})).await;
    client
        .call(
            "remember",
            json!({"items":[{"content":"Atlas backup restore"}]}),
        )
        .await;
    let response = client.call("recall", json!({"query":query,"snapshot":first["structuredContent"]["snapshot"],"include_partial":true})).await;
    assert_eq!(
        response["structuredContent"]["items"],
        first["structuredContent"]["items"]
    );
}

#[tokio::test]
async fn expanded_recall_preserves_numeric_constraints() {
    let mut client = Client::new().await;
    let query = "Atlas backup restore policy 2026";
    client
        .call(
            "remember",
            json!({"items":[{"content":query},{"content":"Atlas backup restore policy 2025"}]}),
        )
        .await;
    let response = client
        .call("recall", json!({"query":query,"include_partial":true}))
        .await;
    let items = response["structuredContent"]["items"]
        .as_array()
        .expect("query");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["content"], query);
}

#[tokio::test]
async fn expanded_recall_preserves_codes_in_quoted_and_partial_sources() {
    let mut client = Client::new().await;
    let query = "Gauge A7 assembly safety checklist";
    let related = "Gauge “A7” assembly safety";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":query}, {"content":related},
                {"content":"Gauge A-7 assembly safety checklist"},
                {"content":"Gauge A 7 assembly safety"},
                {"content":"Gauge A70 assembly safety"}
            ]}),
        )
        .await;
    let response = client
        .call("recall", json!({"query":query,"include_partial":true}))
        .await;
    let hits = response["structuredContent"]["items"]
        .as_array()
        .expect("expanded");
    assert_eq!(
        hits.iter().map(|x| &x["content"]).collect::<Vec<_>>(),
        [&json!(query), &json!(related)]
    );
}

async fn assert_overview_passage(args: Value, lead: &str, passage: &str) {
    let mut client = Client::new().await;
    let text = format!("{lead} {} {passage}", "水🦀 ".repeat(310));
    client
        .call("remember", json!({"items":[{"content":text}]}))
        .await;
    let reply = client.call("recall", args).await;
    let item = &reply["structuredContent"]["items"][0];
    let fragment = item["content"].as_str().expect("excerpt");
    assert!(
        fragment.contains(passage),
        "expected the passage with the matching terms"
    );
    let offset = item["preview_offset"].as_u64().expect("scalar offset") as usize;
    assert_eq!(fragment, text.chars().skip(offset).collect::<String>());
}

#[tokio::test]
async fn overview_locates_inflected_russian_terms_beyond_the_opening() {
    assert_overview_passage(
        json!({"query":"датчик насос","detail":"overview"}),
        "Сводка осмотра за неделю.",
        "Заменили крепления датчиков насосов.",
    )
    .await;
}

#[tokio::test]
async fn overview_locates_inflected_english_clues_without_an_exact_hit() {
    assert_overview_passage(
        json!({"hints":"locker keys","detail":"overview"}),
        "Inventory policy.",
        "Lockers require a key from the manager.",
    )
    .await;
}

#[tokio::test]
async fn overview_keeps_exact_subject_evidence_when_word_forms_match_elsewhere() {
    let mut client = Client::new().await;
    let subject = "The discharge station is closed until June.";
    let text = format!(
        "{subject} {} Other stations require inspections by crews.",
        "水🦀 ".repeat(310)
    );
    client
        .call("remember", json!({"items":[{"content":text}]}))
        .await;
    let reply = client
        .call(
            "recall",
            json!({"query":"station","hints":"inspection crew","detail":"overview"}),
        )
        .await;
    let item = &reply["structuredContent"]["items"][0];
    assert!(
        item["content"]
            .as_str()
            .expect("excerpt")
            .starts_with(subject)
    );
}

#[tokio::test]
async fn overview_keeps_a_complete_exact_phrase_ahead_of_equivalent_forms() {
    assert_overview_passage(
        json!({"query":"cooling system","detail":"overview"}),
        "Cool systems are listed in the appendix.",
        "The cooling system is automated.",
    )
    .await;
}

#[tokio::test]
async fn overview_preserves_the_requested_code_when_words_are_inflected() {
    assert_overview_passage(
        json!({"hints":"switches GT-49","detail":"overview"}),
        "The switches GT-490 were changed.",
        "The switch GT-49 remains disconnected.",
    )
    .await;
}

#[tokio::test]
async fn overview_finds_the_joint_match_and_preserves_its_scalar_position() {
    let mut client = Client::new().await;
    let text = format!(
        "Turbine {} Do not restart the turbine after service. {}",
        "水".repeat(900),
        "🦀".repeat(500)
    );
    client
        .call("remember", json!({"items":[{"content":text}]}))
        .await;
    let reply = client
        .call(
            "recall",
            json!({"query":"turbine service","detail":"overview"}),
        )
        .await;
    let page = &reply["structuredContent"];
    let item = &page["items"][0];
    let fragment = item["content"].as_str().expect("excerpt");
    assert!(fragment.contains("Do not restart the turbine after service."));
    let start = item["preview_offset"].as_u64().expect("scalar offset") as usize;
    assert_eq!(
        fragment,
        text.chars().skip(start).take(300).collect::<String>()
    );
    assert_eq!(page["source_offset"], 0);
    assert!(page.get("cursor").is_none());
}

#[tokio::test]
async fn overview_does_not_prefer_a_similar_code_over_the_requested_one() {
    let mut client = Client::new().await;
    let text = format!(
        "Rotor inspection A17 approved. {} A7 needs manual review.",
        "filler ".repeat(140)
    );
    client
        .call("remember", json!({"items":[{"content":text}]}))
        .await;
    let reply = client
        .call(
            "recall",
            json!({"query":"Rotor inspection A7","detail":"overview"}),
        )
        .await;
    let page = &reply["structuredContent"];
    assert!(
        page["items"][0]["content"]
            .as_str()
            .expect("excerpt")
            .contains("A7 needs manual review.")
    );
    assert!(
        page["limitations"]
            .as_array()
            .expect("limits")
            .contains(&json!("source_preview"))
    );
}

#[tokio::test]
async fn partial_match_is_explicit_across_a_page_boundary() {
    let mut client = Client::new().await;
    client
        .call(
            "remember",
            json!({"items":[
                {"content":"Atlas backup restore policy"},
                {"content":format!("Atlas backup restore {}", "x".repeat(600))}
            ]}),
        )
        .await;
    let first = client
        .call(
            "recall",
            json!({"query":"Atlas backup restore policy","include_partial":true,"detail":"brief"}),
        )
        .await;
    let page = &first["structuredContent"];
    assert!(page["items"][0].get("partial_match").is_none());
    let next = client
        .call("recall", json!({"cursor":page["cursor"]}))
        .await;
    assert_eq!(next["structuredContent"]["items"][0]["partial_match"], true);
}

#[tokio::test]
async fn partial_source_guidance_preserves_the_next_read() {
    let mut client = Client::new().await;
    client
        .call(
            "remember",
            json!({"items":[{"content":format!("Atlas backup restore {}", "x".repeat(600))}]}),
        )
        .await;
    let response = client
        .call(
            "recall",
            json!({"query":"Atlas backup restore policy","detail":"brief"}),
        )
        .await;
    let body = &response["structuredContent"];
    assert_eq!(body["items"][0]["partial_match"], true);
    let hint = body["guidance"].as_str().expect("next read");
    assert!(hint.contains("cursor alone"));
    assert!(hint.contains("partial_match") && hint.contains("snapshot"));
}

#[tokio::test]
async fn a_short_descriptive_match_still_needs_verification() {
    let mut client = Client::new().await;
    client
        .call(
            "remember",
            json!({"items":[{"content":"Atlas backup restore"}]}),
        )
        .await;
    let response = client
        .call("recall", json!({"query":"Atlas backup restore policy"}))
        .await;
    let page = &response["structuredContent"];
    assert_eq!(page["items"][0]["partial_match"], true);
    let hint = page["guidance"].as_str().expect("verify missing details");
    assert!(hint.contains("partial_match") && hint.contains("snapshot"));
    assert!(!hint.contains("cursor"));
}

#[tokio::test]
async fn overview_is_discoverable_with_its_source_limitation() {
    let tool = Client::new().await.tool("recall").await;
    assert!(tool["inputSchema"].to_string().contains(r#""overview""#));
    assert!(
        tool["outputSchema"]
            .to_string()
            .contains(r#""source_preview""#)
    );
}

#[tokio::test]
async fn overview_of_short_sources_needs_no_preview_warning() {
    let mut client = Client::new().await;
    let saved = client
        .call("remember", json!({"items":[{"content":"Kiln log"}]}))
        .await;
    let id = &saved["structuredContent"]["results"][0]["id"];
    let result = client
        .call("recall", json!({"ids":[id],"detail":"overview"}))
        .await;
    let page = &result["structuredContent"];
    assert_eq!(page["items"][0]["content"], "Kiln log");
    let normal = client
        .call("recall", json!({"ids":[id],"snapshot":page["snapshot"]}))
        .await;
    assert_eq!(
        page["limitations"],
        normal["structuredContent"]["limitations"]
    );
    assert_eq!(page["coverage"], normal["structuredContent"]["coverage"]);
    assert!(page.get("guidance").is_none());
    assert!(page.get("cursor").is_none());
}

#[tokio::test]
async fn a_long_query_hit_shows_later_passages_without_advancing_the_text_cursor() {
    let mut client = Client::new().await;
    let earlier = format!("{} Forge intake closes on Tuesday.", "灰 ".repeat(600));
    let newest = format!("Forge intake {}", "ж".repeat(8_100));
    let receipt = client
        .call(
            "remember",
            json!({"items":[
                {"content":earlier}, {"content":newest}
            ]}),
        )
        .await;
    let ids = &receipt["structuredContent"]["results"];
    let initial = client
        .call("recall", json!({"query":"Forge intake","detail":"full"}))
        .await;
    let page = &initial["structuredContent"];
    assert_eq!(page["items"].as_array().expect("page").len(), 1);
    assert_eq!(page["items"][0]["id"], ids[1]["id"]);
    assert_eq!(
        page["items"][0]["content"]
            .as_str()
            .expect("primary")
            .chars()
            .count(),
        8000
    );
    assert_eq!(page["next_source_offset"], 8000);
    let preview = &page["other_matches"][0];
    assert_eq!(preview["id"], ids[0]["id"]);
    let offset = preview["preview_offset"].as_u64().expect("offset") as usize;
    assert_eq!(
        preview["content"],
        earlier.chars().skip(offset).take(300).collect::<String>()
    );
    assert!(
        preview["content"]
            .as_str()
            .expect("excerpt")
            .contains("closes on Tuesday")
    );
    let guidance = page["guidance"].as_str().expect("guidance");
    assert!(
        guidance.contains("cursor alone")
            && guidance.contains("other_matches")
            && guidance.contains("snapshot")
    );
    assert!(
        page["limitations"]
            .as_array()
            .expect("limitations")
            .contains(&json!("source_preview"))
    );
    let next = client
        .call("recall", json!({"cursor":page["cursor"]}))
        .await;
    let continued = &next["structuredContent"];
    assert_eq!(continued["items"][0]["id"], ids[1]["id"]);
    assert_eq!(continued["source_offset"], 8000);
    assert_eq!(
        continued["items"][0]["content"],
        newest.chars().skip(8000).collect::<String>()
    );
    assert_eq!(continued["items"][1]["content"], earlier);
    assert!(continued.get("other_matches").is_none());
}

#[tokio::test]
async fn additional_query_passages_respect_escaped_bytes_and_retain_partial_labels() {
    let mut client = Client::new().await;
    let mut items =
        vec![json!({"content":format!("Orchard crate size guide {}", "x".repeat(1300))})];
    items.extend(
        (0..18)
            .map(|i| json!({"content":format!("Orchard crate size {i} {}", "🪵\"".repeat(155))})),
    );
    client.call("remember", json!({"items":items})).await;
    let response = client
        .call(
            "recall",
            json!({"query":"Orchard crate size guide","include_partial":true}),
        )
        .await;
    let page = &response["structuredContent"];
    let previews = page["other_matches"].as_array().expect("previews");
    assert!(!previews.is_empty() && previews.len() < 18);
    assert_eq!(previews[0]["partial_match"], true);
    assert!(page["other_matches"].to_string().len() <= 8192);
    assert!(page.to_string().len() <= 32768);
    assert_eq!(page["next_source_offset"], 1200);
}

#[tokio::test]
async fn an_oversized_preview_never_removes_attribution_to_make_it_fit() {
    let mut client = Client::new().await;
    let receipt = client
        .call(
            "remember",
            json!({"items":[
                {"content":"Lantern archive", "interpretation":"i".repeat(8192)},
                {"content":"Lantern ".repeat(175)}
            ]}),
        )
        .await;
    assert_eq!(
        receipt["structuredContent"]["results"][0]["status"],
        "stored"
    );
    let initial = client.call("recall", json!({"query":"Lantern"})).await;
    let page = &initial["structuredContent"];
    assert_eq!(page["next_source_offset"], 1200);
    assert!(page.get("other_matches").is_none());
    assert!(
        !page["limitations"]
            .as_array()
            .expect("limits")
            .contains(&json!("source_preview"))
    );
    let next = client
        .call("recall", json!({"cursor":page["cursor"]}))
        .await;
    let item = &next["structuredContent"]["items"][1];
    assert_eq!(item["content"], "Lantern archive");
    assert_eq!(item["attribution"]["interpretation"], "i".repeat(8192));
}

#[tokio::test]
async fn a_long_addressed_read_keeps_later_positions_for_the_cursor_only() {
    let mut client = Client::new().await;
    let receipt = client
        .call(
            "remember",
            json!({"items":[
                {"content":"x".repeat(1400)}, {"content":"second position"}
            ]}),
        )
        .await;
    let ids = &receipt["structuredContent"]["results"];
    let response = client
        .call("recall", json!({"ids":[ids[0]["id"],ids[1]["id"]]}))
        .await;
    let page = &response["structuredContent"];
    assert_eq!(page["next_source_offset"], 1200);
    assert!(page.get("other_matches").is_none());
}

#[tokio::test]
async fn overview_marks_only_the_clipped_prefix_when_both_texts_are_300_scalars() {
    let mut client = Client::new().await;
    let prefix = "⚓".repeat(300);
    let receipt = client
        .call(
            "remember",
            json!({"items":[
                {"content":prefix},
                {"content":format!("{prefix} Погрузка отменена.")}
            ]}),
        )
        .await;
    let ids = &receipt["structuredContent"]["results"];
    let response = client
        .call(
            "recall",
            json!({"ids":[ids[0]["id"],ids[1]["id"]],"detail":"overview"}),
        )
        .await;
    let items = &response["structuredContent"]["items"];
    assert_eq!(items[0]["content"], prefix);
    assert_eq!(items[1]["content"], prefix);
    assert!(items[0].get("preview_offset").is_none());
    assert_eq!(items[1]["preview_offset"], 0, "{response}");
}

#[tokio::test]
async fn later_matches_mark_a_clipped_prefix_without_marking_the_full_note() {
    let mut client = Client::new().await;
    let prefix = format!("Buoy {}", "Ж".repeat(295));
    client
        .call(
            "remember",
            json!({"items":[
                {"content":prefix},
                {"content":format!("{prefix} Trip cancelled.")},
                {"content":format!("Buoy {}", "x".repeat(1300))}
            ]}),
        )
        .await;

    let response = client.call("recall", json!({"query":"Buoy"})).await;
    let page = &response["structuredContent"];
    let later = &page["other_matches"];
    assert_eq!(later[0]["content"], prefix);
    assert_eq!(later[0]["preview_offset"], 0);
    assert_eq!(later[1]["content"], prefix);
    assert!(later[1].get("preview_offset").is_none());
    assert_eq!(page["next_source_offset"], 1200);
    assert!(page["items"][0].get("preview_offset").is_none());
}

#[tokio::test]
async fn overview_exposes_later_matches_without_consuming_the_first_source() {
    let mut client = Client::new().await;
    let text = format!("Kiln {}", "陶".repeat(900));
    let saved = client
        .call(
            "remember",
            json!({"items":[
                {"content":"Kiln maintenance schedule"},
                {"content":text}
            ]}),
        )
        .await;
    let ids = &saved["structuredContent"]["results"];
    let reply = client
        .call("recall", json!({"query":"Kiln","detail":"overview"}))
        .await;
    let page = &reply["structuredContent"];
    assert_eq!(page["items"][0]["id"], ids[1]["id"]);
    assert_eq!(
        page["items"][0]["content"],
        format!("Kiln {}", "陶".repeat(295))
    );
    assert_eq!(page["items"][1]["id"], ids[0]["id"]);
    assert_eq!(page["coverage"], "partial");
    assert!(
        page["limitations"]
            .as_array()
            .expect("limits")
            .contains(&json!("source_preview"))
    );
    assert!(
        page["guidance"]
            .as_str()
            .expect("directions")
            .contains("snapshot")
    );
    assert!(page.get("cursor").is_none());
}

#[tokio::test]
async fn overview_can_open_a_selected_source_in_full_at_the_same_cutoffs() {
    let mut client = Client::new().await;
    let text = format!("Kiln {} verified", "陶".repeat(600));
    client
        .call("remember", json!({"items":[{"content":text}]}))
        .await;
    let reply = client
        .call("recall", json!({"query":"Kiln","detail":"overview"}))
        .await;
    let page = &reply["structuredContent"];
    let opened = client
        .call(
            "recall",
            json!({
                "ids":[page["items"][0]["id"]], "snapshot":page["snapshot"], "detail":"full"
            }),
        )
        .await;
    let source = &opened["structuredContent"];
    assert_eq!(source["items"][0]["content"], text);
    assert_eq!(source["valid_at"], page["valid_at"]);
    assert_eq!(source["known_at"], page["known_at"]);
}

#[tokio::test]
async fn overview_cursor_advances_by_position_even_when_previews_are_clipped() {
    let mut client = Client::new().await;
    let saved = client
        .call(
            "remember",
            json!({"items":[
                {"content":format!("Kiln{}", "\u{1f}".repeat(480))}
            ]}),
        )
        .await;
    let id = &saved["structuredContent"]["results"][0]["id"];
    let ids = vec![id; 24];
    let reply = client
        .call("recall", json!({"ids":ids,"detail":"overview"}))
        .await;
    let page = &reply["structuredContent"];
    assert!(page.to_string().len() <= 32768);
    let count = page["items"].as_array().expect("items").len();
    assert!((1..24).contains(&count));
    assert_eq!(page["next_source_offset"], 0);
    let next = client
        .call("recall", json!({"cursor":page["cursor"]}))
        .await;
    let rest = &next["structuredContent"];
    assert_eq!(rest["start_index"], count);
    assert_eq!(rest["source_offset"], 0);
    assert_eq!(
        rest["items"].as_array().expect("remaining").len(),
        24 - count
    );
    assert!(rest.get("cursor").is_none());
    assert!(
        rest["limitations"]
            .as_array()
            .expect("preview")
            .contains(&json!("source_preview"))
    );
}

#[tokio::test]
async fn recall_cursor_distinguishes_a_new_position_from_more_text() {
    let mut client = Client::new().await;
    let saved = client
        .call(
            "remember",
            json!({"items":[
                {"content":"Kiln log."},{"content":"陶".repeat(601)}
            ]}),
        )
        .await;
    let ids = &saved["structuredContent"]["results"];
    let result = client
        .call(
            "recall",
            json!({"ids":[ids[0]["id"],ids[1]["id"]],"detail":"brief"}),
        )
        .await;
    let first = &result["structuredContent"];
    assert_eq!(first["items"][0]["content"], "Kiln log.");
    assert_eq!(first["next_source_offset"], 0);
    let more = client
        .call("recall", json!({"cursor":first["cursor"]}))
        .await;
    let second = &more["structuredContent"];
    assert_eq!(second["start_index"], 1);
    assert_eq!(second["source_offset"], first["next_source_offset"]);
    assert_eq!(second["next_source_offset"], 300);
    let continued = client
        .call("recall", json!({"cursor":second["cursor"]}))
        .await;
    let third = &continued["structuredContent"];
    assert_eq!(third["start_index"], 1);
    assert_eq!(third["source_offset"], second["next_source_offset"]);
    assert_eq!(third["next_source_offset"], 600);
    let end = client
        .call("recall", json!({"cursor":third["cursor"]}))
        .await;
    let last = &end["structuredContent"];
    assert_eq!(last["source_offset"], third["next_source_offset"]);
    assert_eq!(last["items"][0]["content"], "陶");
    assert!(last.get("next_source_offset").is_none());
    assert!(last.get("cursor").is_none());
}

#[tokio::test]
async fn empty_recall_distinguishes_literal_dates_from_time_filters() {
    let mut client = Client::new().await;
    client.call("remember", json!({"items":[{"content":"Atlas maintenance", "observed_at":"2020-05-01T10:00:00Z"}]})).await;
    let reply = client
        .call("recall", json!({"query":"Atlas maintenance 2020-05-01"}))
        .await;
    let page = &reply["structuredContent"];
    assert_eq!(page["items"], json!([]));
    let hint = page["guidance"].as_str().expect("guidance");
    assert!(hint.contains("literal") && hint.contains("window") && hint.contains("snapshot"));
    let dated = client.call("recall",json!({"query":"Atlas maintenance","snapshot":page["snapshot"],"window":{"axis":"observation","from":"2020-05-01","before":"2020-05-02"}})).await;
    assert_eq!(
        dated["structuredContent"]["items"][0]["content"],
        "Atlas maintenance"
    );
}

#[tokio::test]
async fn selection_limit_survives_rehydration_and_retains_preview_guidance() {
    let mut client = Client::new().await;
    let items = Vec::from_fn(
        64,
        |i| json!({"content":format!("Orchard log {i} {}", "é ".repeat(250))}),
    );
    client
        .call(
            "remember",
            json!({"items":[{"content":"Orchard original"}]}),
        )
        .await;
    client.call("remember", json!({"items":items})).await;
    let first = client
        .call("recall", json!({"query":"Orchard","detail":"overview"}))
        .await;
    let page = &first["structuredContent"];
    assert!(
        page["guidance"]
            .as_str()
            .expect("guide")
            .contains("cursor alone")
    );
    let next = client
        .call("recall", json!({"cursor":page["cursor"]}))
        .await;
    let last = &next["structuredContent"];
    assert!(last.get("cursor").is_none());
    assert!(
        last["limitations"]
            .as_array()
            .expect("limits")
            .contains(&json!("selection_limit"))
    );
    let hint = last["guidance"].as_str().expect("refine");
    assert!(hint.contains("window") && hint.contains("detail=full"));
}

#[tokio::test]
async fn selection_limit_distinguishes_overflow_from_an_exact_fit() {
    let mut client = Client::new().await;
    let items = Vec::from_fn(
        64,
        |i| json!({"content":format!("Orchard log {i}"),"observed_at":"2020-01-02T00:00:00Z"}),
    );
    client
        .call(
            "remember",
            json!({"items":[{"content":"Orchard original","observed_at":"2020-01-01T00:00:00Z"}]}),
        )
        .await;
    client.call("remember", json!({"items":items})).await;
    let result = client
        .call("recall", json!({"query":"Orchard","detail":"overview"}))
        .await;
    let page = &result["structuredContent"];
    assert_eq!(page["items"].as_array().expect("selected").len(), 64);
    assert_eq!(page["coverage"], "partial");
    assert!(page.get("cursor").is_none());
    assert!(
        page["limitations"]
            .as_array()
            .expect("limits")
            .contains(&json!("selection_limit"))
    );
    let guidance = page["guidance"].as_str().expect("refine selection");
    assert!(guidance.contains("snapshot") && guidance.contains("window"));
    let later = client.call("recall",json!({"query":"Orchard","snapshot":page["snapshot"],"window":{"axis":"observation","from":"2020-01-02"}})).await;
    let fit = &later["structuredContent"];
    assert_eq!(fit["coverage"], "partial");
    assert_eq!(fit["items"].as_array().expect("exact fit").len(), 64);
    assert!(
        !fit["limitations"]
            .as_array()
            .expect("limits")
            .contains(&json!("selection_limit"))
    );
    let earlier = client.call("recall",json!({"query":"Orchard","snapshot":page["snapshot"],"window":{"axis":"observation","before":"2020-01-02"}})).await;
    assert_eq!(earlier["structuredContent"]["coverage"], "partial");
    assert_eq!(
        earlier["structuredContent"]["items"][0]["content"],
        "Orchard original"
    );
}

#[tokio::test]
async fn empty_recall_explains_refinement_without_relaxing_numbers() {
    let mut client = Client::new().await;
    client
        .call(
            "remember",
            json!({"items":[{"content":"Kiln firing cycle batch 12"}]}),
        )
        .await;
    let response = client
        .call(
            "recall",
            json!({"query":"Kiln firing cycle batch 13","include_partial":true}),
        )
        .await;
    let body = &response["structuredContent"];
    assert_eq!(body["coverage"], "partial");
    assert_eq!(body["items"], json!([]));
    let hint = body["guidance"].as_str().expect("query refinement");
    assert!(hint.contains("include_partial") && hint.contains("subject"));
    assert!(body.get("cursor").is_none());
}

#[tokio::test]
async fn empty_recall_separates_a_proposed_value_from_the_existing_rule() {
    let mut client = Client::new().await;
    let window = json!({"axis":"observation","from":"2024-01-01","before":"2024-06-01"});
    let rule = "Hoist L-4 load limit 80kg";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":rule, "observed_at":"2024-03-01T10:00:00Z"},
                {"content":"Hoist L-40 load limit 90kg", "observed_at":"2024-03-02T10:00:00Z"},
                {"content":"Hoist L-4 load limit 90kg", "observed_at":"2024-07-01T10:00:00Z"}
            ]}),
        )
        .await;
    let result = client
        .call(
            "recall",
            json!({"query":"Hoist L-4 load limit 90kg", "window":window}),
        )
        .await;
    let page = &result["structuredContent"];
    assert_eq!(page["items"], json!([]));
    let hint = page["guidance"].as_str().expect("prior rule guidance");
    assert!(hint.contains("proposed") && hint.contains("required"));
    assert!(hint.contains("snapshot") && hint.contains("window"));
    assert!(!hint.contains("90kg"));
    let follow_up = client
        .call(
            "recall",
            json!({"query":"Hoist L-4 load limit", "snapshot":page["snapshot"], "window":window}),
        )
        .await;
    let sources = follow_up["structuredContent"]["items"]
        .as_array()
        .expect("items");
    assert_eq!(sources.len(), 1);
    assert_eq!(sources[0]["content"], rule);
}

#[tokio::test]
async fn unavailable_source_does_not_suggest_rewriting_a_query() {
    let mut client = Client::new().await;
    let response = client.call("recall", json!({"ids":["src_absent"]})).await;
    let body = &response["structuredContent"];
    assert_eq!(body["items"], json!([{"status":"unavailable"}]));
    assert!(body.get("guidance").is_none());
}

#[tokio::test]
async fn recall_schema_distinguishes_validity_from_recording_time() {
    let schema = Client::new().await.tool("recall").await;
    let fields = &schema["inputSchema"]["properties"];
    let valid = fields["valid_at"]["description"]
        .as_str()
        .expect("valid time guidance");
    let known = fields["known_at"]["description"]
        .as_str()
        .expect("knowledge time guidance");
    assert!(valid.contains("valid") && valid.contains("server"));
    assert!(known.contains("recorded") && known.contains("server"));
}

#[tokio::test]
async fn explicit_valid_time_can_read_a_later_observation_without_backdating_knowledge() {
    let mut client = Client::new().await;
    let receipt = client
        .call(
            "remember",
            json!({"items":[
                {"content":"The garden gate will be open.","observed_at":"2040-03-20T08:30:00Z"}
            ]}),
        )
        .await;
    let id = receipt["structuredContent"]["results"][0]["id"]
        .as_str()
        .expect("stored");
    let response = client
        .call(
            "recall",
            json!({"ids":[id],"valid_at":"2040-03-20T09:00:00Z"}),
        )
        .await;
    let page = &response["structuredContent"];
    assert_eq!(page["items"][0]["id"], id, "{page}");
    assert_eq!(page["items"][0]["observed_at"], "2040-03-20T08:30:00Z");
}

#[tokio::test]
async fn recall_window_discovery_explains_the_axis_and_both_bounds() {
    let schema = Client::new().await.tool("recall").await;
    let input = &schema["inputSchema"];
    let window = &input["$defs"]["RecallWindow"]["properties"];
    let axis = window["axis"]["description"]
        .as_str()
        .expect("axis guidance");
    assert!(axis.contains("event") && axis.contains("observation") && axis.contains("recording"));
    assert!(
        window["from"]["description"]
            .as_str()
            .is_some_and(|s| s.contains("Inclusive"))
    );
    assert!(
        window["before"]["description"]
            .as_str()
            .is_some_and(|s| s.contains("Exclusive"))
    );
}

#[tokio::test]
async fn recall_window_ambiguity_explains_that_the_range_was_not_applied() {
    let mut client = Client::new().await;
    client.call("remember", json!({"items":[{"content":"Maple has a new caretaker.","observed_at":"2020-05-01T10:00:00Z"}]})).await;
    let reply = client
        .call(
            "recall",
            json!({"query":"Maple", "window":{"from":"2021-01-01"}}),
        )
        .await;
    let page = &reply["structuredContent"];
    assert_eq!(page["items"][0]["content"], "Maple has a new caretaker.");
    assert!(page.get("window").is_none());
    assert!(
        page["limitations"]
            .as_array()
            .expect("limitations")
            .contains(&json!("ambiguous_axis"))
    );
    let guidance = page["guidance"].as_str().expect("unapplied range guidance");
    assert!(guidance.contains("not applied") && guidance.contains("window.axis"));
}

#[tokio::test]
async fn recall_window_uses_observation_dates_even_when_content_has_no_dates() {
    let mut client = Client::new().await;
    client
        .call(
            "remember",
            json!({"items":[
                {"content":"Maple has a new caretaker.","observed_at":"2020-05-01T00:00:00Z"},
                {"content":"Maple needs watering.","observed_at":"2020-06-01T00:00:00Z"}
            ]}),
        )
        .await;
    let reply = client.call("recall", json!({"query":"Maple", "window":{"axis":"observation","from":"2020-05-01","before":"2020-06-01"}})).await;
    assert_eq!(reply["structuredContent"]["window"]["axis"], "observation");
    assert_eq!(reply["structuredContent"]["window"]["inferred"], false);
    let items = reply["structuredContent"]["items"]
        .as_array()
        .expect("observations");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["content"], "Maple has a new caretaker.");
}

#[tokio::test]
async fn recall_argument_cursor_rejects_detail_without_echoing_the_handle() {
    let mut client = Client::new().await;
    let reply = client
        .call(
            "recall",
            json!({"cursor":"sensitive-cursor","detail":"full"}),
        )
        .await;
    let err = &reply["structuredContent"];
    assert_eq!(err["code"], "invalid_arguments");
    assert_eq!(err["field"], "cursor");
    assert_eq!(err["retryable"], false);
    assert!(
        err["message"]
            .as_str()
            .expect("recovery")
            .contains("cursor alone")
    );
    assert!(!reply.to_string().contains("sensitive-cursor"));
}

#[tokio::test]
async fn recall_argument_snapshot_identifies_the_incompatible_cutoffs() {
    let mut client = Client::new().await;
    let reply = client
        .call(
            "recall",
            json!({"query":"Maple", "snapshot":"private-pin","valid_at":"2020-05-01T00:00:00Z"}),
        )
        .await;
    let err = &reply["structuredContent"];
    assert_eq!(err["field"], "snapshot");
    let hint = err["message"].as_str().expect("recovery");
    assert!(hint.contains("valid_at") && hint.contains("known_at"));
    assert!(!reply.to_string().contains("private-pin"));
}

#[tokio::test]
async fn recall_argument_window_error_does_not_repeat_user_input() {
    let mut client = Client::new().await;
    let reply = client
        .call(
            "recall",
            json!({"query":"Maple","window":{"axis":"event","from":"not-a-public-date"}}),
        )
        .await;
    let err = &reply["structuredContent"];
    assert_eq!(err["field"], "window");
    assert!(
        err["message"]
            .as_str()
            .expect("recovery")
            .contains("RFC 3339")
    );
    assert!(!reply.to_string().contains("not-a-public-date"));
}

#[tokio::test]
async fn window_rejects_response_metadata_with_reusable_fields() {
    let mut client = Client::new().await;
    let refused = client
        .call(
            "recall",
            json!({"query":"Atlas","window":{"axis":"observation","from":"2026-01-01","inferred":true}}),
        )
        .await;
    let error = &refused["structuredContent"];
    assert_eq!(error["code"], "invalid_arguments");
    assert_eq!(error["field"], "window");
    let hint = error["message"].as_str().expect("window correction");
    assert!(hint.contains("inferred") && hint.contains("axis") && hint.contains("before"));
}

#[tokio::test]
async fn overview_locates_a_backtick_quoted_identifier_in_a_long_source() {
    let mut client = Client::new().await;
    let text = format!(
        "Relay inspection B21 approved. {} `B2` requires calibration.",
        "filler ".repeat(120)
    );
    client
        .call("remember", json!({"items":[{"content":text}]}))
        .await;
    let reply = client
        .call(
            "recall",
            json!({"query":"Relay inspection B2","detail":"overview"}),
        )
        .await;
    let item = &reply["structuredContent"]["items"][0];
    assert!(
        item["content"]
            .as_str()
            .expect("excerpt")
            .contains("`B2` requires calibration.")
    );
}

#[tokio::test]
async fn overview_finds_the_same_word_compound_that_qualified_the_source() {
    let mut client = Client::new().await;
    let text = format!(
        "Field notes. {} Schedule the high voltage inspection.",
        "測定 ".repeat(250)
    );
    client
        .call("remember", json!({"items":[{"content":text}]}))
        .await;
    let reply = client
        .call(
            "recall",
            json!({"query":"Field high‑voltage","detail":"overview"}),
        )
        .await;
    let item = &reply["structuredContent"]["items"][0];
    assert!(
        item["content"]
            .as_str()
            .expect("excerpt")
            .contains("high voltage inspection")
    );
}

#[tokio::test]
async fn overview_locates_a_code_in_attached_brackets_at_its_scalar_offset() {
    let mut client = Client::new().await;
    let source = format!(
        "Boiler inspector approved U-170. {} Correction model:(U-17),hold for review.",
        "проверка ".repeat(120)
    );
    client
        .call("remember", json!({"items":[{"content":source}]}))
        .await;

    let response = client
        .call(
            "recall",
            json!({"query":"boiler inspector U-17","detail":"overview"}),
        )
        .await;

    let item = &response["structuredContent"]["items"][0];
    let piece = item["content"].as_str().expect("excerpt");
    assert!(piece.contains("model:(U-17),hold"), "{response}");
    let start = item["preview_offset"].as_u64().expect("scalar offset") as usize;
    let tail: String = source.chars().skip(start).collect();
    assert!(tail.starts_with(piece));
}

#[tokio::test]
async fn required_measurement_inside_unicode_brackets_preserves_the_sign_and_unit() {
    let mut client = Client::new().await;
    let source = "Хранилище поддерживает -8°C.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":source},
                {"content":"Хранилище поддерживает 8°C."},
                {"content":"Хранилище поддерживает -8°C/ч."},
                {"content":"Хранилище поддерживает -8."}
            ]}),
        )
        .await;

    let response = client
        .call("recall", json!({"query":"Хранилище （-8°C）?"}))
        .await;

    let items = response["structuredContent"]["items"]
        .as_array()
        .expect("items");
    assert_eq!(items.len(), 1, "{response}");
    assert_eq!(items[0]["content"], source);
}

#[tokio::test]
async fn required_code_delimiters_preserve_a_parenthesized_suffix_inside_an_outer_quote() {
    let mut client = Client::new().await;
    let source = "Coupler TS-9(4) passed.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":source},
                {"content":"Coupler TS-9(4)0 passed."},
                {"content":"Coupler TS-9(4)/B passed."},
                {"content":"Coupler TS-9(4] passed."}
            ]}),
        )
        .await;

    let response = client
        .call("recall", json!({"query":"coupler 「TS-9(4)」?"}))
        .await;

    let items = response["structuredContent"]["items"]
        .as_array()
        .expect("items");
    assert_eq!(items.len(), 1, "{response}");
    assert_eq!(items[0]["content"], source);
}

#[tokio::test]
async fn fallback_keeps_the_sixteenth_word_when_the_opening_exceeds_a_short_prefix() {
    let mut client = Client::new().await;
    let lead = format!(
        "{}Juniper greenhouse ventilation.",
        "extraordinarylongword ".repeat(15)
    );
    let late = format!("{}Juniper greenhouse ventilation.", "note ".repeat(16));
    client
        .call(
            "remember",
            json!({"items":[{"content":lead},{"content":late}]}),
        )
        .await;
    let response = client.call("recall",json!({"query":"Juniper greenhouse ventilation summer timing override exceptions weekend"})).await;
    let items = response["structuredContent"]["items"]
        .as_array()
        .expect("query");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["content"], lead);
}

#[tokio::test]
async fn long_fallback_accepts_distant_descriptor_positions_but_requires_distinct_stems() {
    let mut client = Client::new().await;
    let lead = "Juniper K-17 greenhouse ventilation.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":lead},
                {"content":"Juniper K-17 greenhouse greenhouses."},
                {"content":"Juniper K-170 greenhouse ventilation."},
                {"content":"Ash K-17 greenhouse ventilation."}
            ]}),
        )
        .await;
    let response = client.call("recall", json!({
        "query":"Juniper K-17 greenhouse greenhouses summer timing override exceptions weekend ventilation"
    })).await;
    let items = response["structuredContent"]["items"]
        .as_array()
        .expect("query");
    assert_eq!(items.len(), 1, "{response}");
    assert_eq!(items[0]["content"], lead);
}

#[tokio::test]
async fn fallback_beyond_indexed_score_budget_keeps_majority_match() {
    let mut client = Client::new().await;
    let lead = "Juniper greenhouse ventilation summer timing override.";
    client
        .call(
            "remember",
            json!({"items":[{"content":lead},{"content":"Juniper greenhouse."}]}),
        )
        .await;
    let response = client.call("recall", json!({
        "query":"Juniper greenhouse ventilation summer timing override exceptions weekend autumn evening"
    })).await;
    assert_eq!(
        response["structuredContent"]["items"][0]["content"], lead,
        "{response}"
    );
}

#[tokio::test]
async fn fallback_ties_prefer_fewer_analyzed_tokens_even_with_more_characters() {
    let mut client = Client::new().await;
    let compact = "Juniper greenhouse ventilation supercalifragilisticexpialidocious.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":compact},
                {"content":"Juniper greenhouse ventilation a b c d."}
            ]}),
        )
        .await;
    let response = client
        .call(
            "recall",
            json!({"query":"Juniper greenhouse ventilation summer"}),
        )
        .await;
    let items = response["structuredContent"]["items"]
        .as_array()
        .expect("query");
    assert_eq!(items.len(), 2, "{response}");
    assert_eq!(items[0]["content"], compact);
}
