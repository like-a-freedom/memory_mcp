use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream};
pub async fn request(io: &mut BufReader<DuplexStream>, method: &str, params: Value) -> Value {
    framed_request(io, method, params).await.0
}
pub async fn framed_request(
    io: &mut BufReader<DuplexStream>,
    method: &str,
    mut params: Value,
) -> (Value, usize) {
    params["_meta"] = json!({
        "io.modelcontextprotocol/protocolVersion":"2026-07-28",
        "io.modelcontextprotocol/clientInfo":{"name":"wire","version":"1"},
        "io.modelcontextprotocol/clientCapabilities":{}
    });
    frame(io, method, params).await
}

pub async fn frame(
    io: &mut BufReader<DuplexStream>,
    method: &str,
    params: Value,
) -> (Value, usize) {
    let wire = json!({"jsonrpc":"2.0","id":1,"method":method,"params":params});
    io.get_mut()
        .write_all(format!("{wire}\n").as_bytes())
        .await
        .expect("send");
    let mut line = String::new();
    tokio::time::timeout(std::time::Duration::from_secs(5), io.read_line(&mut line))
        .await
        .expect("deadline")
        .expect("reply");
    (serde_json::from_str(&line).expect("json"), line.len())
}
