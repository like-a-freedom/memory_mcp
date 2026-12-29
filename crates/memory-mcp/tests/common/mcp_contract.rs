//! Wire assertions shared by the real HTTP and stdio server tests.
use serde_json::Value;

pub fn private_result(reply: &Value) -> &Value {
    let result = &reply["result"];
    assert_eq!(result["resultType"], "complete", "{reply}");
    assert_eq!(result["cacheScope"], "private", "{reply}");
    assert_eq!(result["ttlMs"], 0, "{reply}");
    result
}

pub fn tool_payload(reply: &Value, is_error: bool) -> &Value {
    let result = &reply["result"];
    assert_eq!(result["resultType"], "complete", "{reply}");
    assert_eq!(
        result
            .get("isError")
            .map(|v| v.as_bool().expect("boolean isError"))
            .unwrap_or(false),
        is_error,
        "{reply}"
    );
    let block = &result["content"][0];
    assert_eq!(block["type"], "text", "{reply}");
    let text: Value =
        serde_json::from_str(block["text"].as_str().expect("text")).expect("JSON text");
    let payload = &result["structuredContent"];
    assert!(payload.is_object(), "{reply}");
    assert_eq!(&text, payload);
    payload
}

#[cfg(feature = "mcp-apps")]
pub fn session_uri(listing: &Value, session: &Value) -> String {
    let id = session["session_id"].as_str().expect("session id");
    let uri = session["resource_uri"].as_str().expect("session URI");
    private_result(listing)["resourceTemplates"]
        .as_array()
        .expect("templates")
        .iter()
        .filter_map(|t| t["uriTemplate"].as_str())
        .filter(|s| s.contains("{session_id}"))
        .map(|s| s.replace("{session_id}", id))
        .find(|candidate| candidate == uri)
        .expect("session URI must be obtainable from a published template")
}
