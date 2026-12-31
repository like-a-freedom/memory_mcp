use super::*;
use serde_json::json;
use std::{path::Path, process::Stdio};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout, Command},
};

const PROTOCOL: &str = "2026-07-28";
const MAX_FRAME: u64 = 1024 * 1024;
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Tool {
    Remember,
    Recall,
    Retract,
}
impl Tool {
    fn grant(self) -> &'static str {
        match self {
            Self::Remember => "memory:write",
            Self::Recall => "memory:read",
            Self::Retract => "memory:retract",
        }
    }
    fn validate(self, schema: &Value) -> Result<()> {
        let fields: &[(&str, &str)] = match self {
            Self::Remember => &[("items", "array")],
            Self::Recall => &[("query", "string"), ("ids", "array"), ("cursor", "string")],
            Self::Retract => &[("ids", "array"), ("reason", "string")],
        };
        let required = match schema.get("required") {
            None => &[][..],
            Some(v) => v
                .as_array()
                .ok_or("invalid schema requirements")?
                .as_slice(),
        };
        let expected = if self == Self::Recall {
            &[][..]
        } else {
            fields
        };
        if schema["type"] != "object"
            || fields
                .iter()
                .any(|(field, kind)| schema["properties"][field]["type"] != *kind)
            || required.len() != expected.len()
            || expected
                .iter()
                .any(|(field, _)| !required.iter().any(|v| v == field))
        {
            return Err("incompatible input schema".into());
        }
        Ok(())
    }
}

pub struct Server {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    id: u32,
}
impl Server {
    pub fn start(binary: &Path, store: &Path, tools: &[Tool]) -> Result<Self> {
        let grants = tools
            .iter()
            .map(|t| t.grant())
            .collect::<Vec<_>>()
            .join(",");
        let mut child = Command::new(binary)
            .arg("serve")
            .env_clear()
            .current_dir(store)
            .env("SURREALDB_EMBEDDED", "true")
            .env("SURREALDB_DATA_DIR", store.join("db"))
            .env("SURREALDB_DB_NAME", "synthetic_eval")
            .env("SURREALDB_NAMESPACE", "main")
            .env("SURREALDB_USERNAME", "root")
            .env("SURREALDB_PASSWORD", "root")
            .env("EMBEDDINGS_ENABLED", "false")
            .env("NER_EXTRACTOR", "regex")
            .env("MEMORY_LOG_FILE", store.join("server.log"))
            .env("MEMORY_MCP_STDIO_GRANTS", grants)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()?;
        Ok(Self {
            input: child.stdin.take().ok_or("stdin")?,
            output: BufReader::new(child.stdout.take().ok_or("stdout")?),
            child,
            id: 0,
        })
    }
    pub async fn close(mut self) -> Result<()> {
        if self.child.try_wait()?.is_none() {
            self.child.kill().await?;
        }
        Ok(())
    }
    async fn send(&mut self, frame: Value) -> Result<()> {
        let mut bytes = serde_json::to_vec(&frame)?;
        if bytes.len() >= MAX_FRAME as usize {
            return Err("oversized request".into());
        }
        bytes.push(b'\n');
        self.input.write_all(&bytes).await?;
        Ok(())
    }
    async fn request(&mut self, method: &str, mut params: Value) -> Result<Value> {
        params["_meta"] = json!({
            "io.modelcontextprotocol/protocolVersion": PROTOCOL,
            "io.modelcontextprotocol/clientInfo": {"name":"memory-agent-eval","version":env!("CARGO_PKG_VERSION")},
            "io.modelcontextprotocol/clientCapabilities": {}
        });
        self.id += 1;
        self.send(json!({"jsonrpc":"2.0","id":self.id,"method":method,"params":params}))
            .await?;
        for _ in 0..32 {
            let mut bytes = Vec::new();
            (&mut self.output)
                .take(MAX_FRAME)
                .read_until(b'\n', &mut bytes)
                .await?;
            if bytes.last() != Some(&b'\n') {
                return Err("truncated or oversized MCP reply".into());
            }
            let mut frame: Value = serde_json::from_slice(&bytes)?;
            if frame["jsonrpc"] != "2.0" {
                return Err("invalid JSON-RPC version".into());
            }
            if frame.get("id").is_none()
                && frame["method"]
                    .as_str()
                    .is_some_and(|s| s.starts_with("notifications/"))
            {
                continue;
            }
            if frame["id"] != self.id
                || frame.get("error").is_some()
                || frame["result"]["resultType"] != "complete"
            {
                return Err(format!("invalid response to {method}").into());
            }
            let result = frame["result"].take();
            // The grant-specific Memory catalog must never be reused across runs.
            if method != "tools/call" && (result["cacheScope"] != "private" || result["ttlMs"] != 0)
            {
                return Err(format!("invalid cache policy for {method}").into());
            }
            return Ok(result);
        }
        Err("notification limit exceeded".into())
    }
    pub async fn discover(&mut self, expected: &[Tool]) -> Result<Value> {
        let info = self.request("server/discover", json!({})).await?;
        if !info["supportedVersions"]
            .as_array()
            .is_some_and(|versions| versions.iter().any(|v| v == PROTOCOL))
            || !info["capabilities"]["tools"].is_object()
        {
            return Err(
                format!("unsupported MCP discovery: expected {PROTOCOL} with tools").into(),
            );
        }
        let mut catalog = BTreeMap::new();
        let mut cursors = BTreeSet::new();
        let mut params = json!({});
        loop {
            let page = self.request("tools/list", params).await?;
            for entry in page["tools"].as_array().ok_or("missing tools")? {
                let tool: Tool = serde_json::from_value(entry["name"].clone())?;
                tool.validate(&entry["inputSchema"])?;
                if !expected.contains(&tool) || catalog.insert(tool, entry.clone()).is_some() {
                    return Err("unexpected or repeated tool".into());
                }
            }
            let Some(next) = page.get("nextCursor") else {
                break;
            };
            let cursor = next.as_str().ok_or("invalid cursor")?;
            if cursor.is_empty() || !cursors.insert(cursor.to_owned()) || cursors.len() > 16 {
                return Err("invalid discovery pagination".into());
            }
            params = json!({"cursor":cursor});
        }
        if catalog.len() != expected.len() {
            return Err("required grant unavailable".into());
        }
        Ok(serde_json::to_value(catalog)?)
    }
    pub async fn call(&mut self, tool: Tool, args: &Value) -> Result<Value> {
        let mut r = self
            .request("tools/call", json!({"name":tool,"arguments":args}))
            .await?;
        if !matches!(r.get("isError"), None | Some(Value::Bool(false)))
            || !r["content"].is_array()
            || !r["structuredContent"].is_object()
        {
            return Err("MCP tool failure or missing structured content".into());
        }
        let body = r["structuredContent"].take();
        match tool {
            Tool::Recall
                if !body["items"].is_array()
                    || !matches!(body["coverage"].as_str(), Some("complete" | "partial")) =>
            {
                return Err("invalid recall".into());
            }
            Tool::Remember | Tool::Retract => {
                let items = if tool == Tool::Remember {
                    &args["items"]
                } else {
                    &args["ids"]
                };
                let results = body["results"].as_array().ok_or("missing receipts")?;
                if results.len() != items.as_array().ok_or("missing items")?.len()
                    || results
                        .iter()
                        .enumerate()
                        .any(|(i, r)| match (tool, r["status"].as_str()) {
                            (Tool::Remember, Some("stored")) => {
                                r["index"] != i || r["id"].as_str().is_none_or(str::is_empty)
                            }
                            (Tool::Remember, Some("rejected")) => {
                                r["index"] != i || !r["error"]["code"].is_string()
                            }
                            (
                                Tool::Retract,
                                Some("retracted" | "already_retracted" | "unavailable"),
                            ) => r["id"] != items[i],
                            _ => true,
                        })
                {
                    return Err("invalid receipt alignment".into());
                }
            }
            _ => {}
        }
        Ok(body)
    }
}
