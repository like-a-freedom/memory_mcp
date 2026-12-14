//! Observe only the authorized wire result. Neither request values nor
//! arbitrary response strings may become metric labels.
use super::{CallToolRequestParams, CallToolResponse, ErrorData};
use crate::shared::observability::*;
use serde_json::Value;
use std::time::Instant;

pub(super) struct AgentCall {
    started: Instant,
    tool: &'static str,
    selector: &'static str,
    outcome: &'static str,
}

impl AgentCall {
    pub(super) fn start(request: &CallToolRequestParams) -> Option<Self> {
        let tool = agent_tool(&request.name)?;
        let selector = match &request.arguments {
            Some(args) if args.contains_key("cursor") => "cursor",
            Some(args) if args.contains_key("ids") => "ids",
            _ => "query",
        };
        Some(Self {
            started: Instant::now(),
            tool,
            selector,
            outcome: "interrupted",
        })
    }

    pub(super) fn finish(&mut self, response: &Result<CallToolResponse, ErrorData>) {
        self.outcome = match response {
            Ok(CallToolResponse::Task(_)) => "accepted",
            Ok(CallToolResponse::Complete(result)) => {
                let body = result.structured_content.as_ref().unwrap_or(&Value::Null);
                if result.is_error == Some(true) {
                    match body["code"].as_str() {
                        Some("unavailable") => "error",
                        Some("forbidden") => "forbidden",
                        Some("cursor_invalidated") => "cursor_invalidated",
                        Some("snapshot_invalidated") => "snapshot_invalidated",
                        Some("invalid_arguments" | "idempotency_conflict") => "invalid",
                        _ => "refused",
                    }
                } else if self.tool == "recall" {
                    if let Some(text) = result.content.first().and_then(|block| block.as_text()) {
                        metrics::histogram!(METRIC_AGENT_BYTES,"selector"=>self.selector)
                            .record(text.text.len() as f64);
                    }
                    record_page(body, self.selector);
                    "ok"
                } else {
                    record_receipts(body, self.tool)
                }
            }
            Err(error) if error.code == rmcp::model::ErrorCode::INTERNAL_ERROR => "error",
            _ => "refused",
        };
    }
}

impl Drop for AgentCall {
    fn drop(&mut self) {
        metrics::counter!(METRIC_AGENT_CALLS,"tool"=>self.tool,"outcome"=>self.outcome)
            .increment(1);
        metrics::histogram!(METRIC_AGENT_DURATION,"tool"=>self.tool)
            .record(self.started.elapsed().as_secs_f64());
    }
}

pub(crate) fn record_receipts(body: &Value, tool: &'static str) -> &'static str {
    let Some(rows) = body["results"].as_array() else {
        return "error";
    };
    let mut refused = 0;
    for row in rows {
        let status = match row["status"].as_str() {
            Some("stored") => "stored",
            Some("rejected") => "rejected",
            Some("unfinished") => "unfinished",
            Some("retracted") => "retracted",
            Some("already_retracted") => "already_retracted",
            Some("unavailable") => "unavailable",
            _ => "other",
        };
        if matches!(status, "rejected" | "unfinished" | "unavailable" | "other") {
            refused += 1;
        }
        metrics::counter!(METRIC_AGENT_RESULTS,"tool"=>tool,"result"=>status).increment(1);
        if row.get("warning").is_some() {
            metrics::counter!(METRIC_AGENT_RESULTS,"tool"=>tool,"result"=>"warning").increment(1);
        }
    }
    if refused == 0 {
        "ok"
    } else if refused == rows.len() {
        "rejected"
    } else {
        "mixed"
    }
}

fn record_page(body: &Value, selector: &'static str) {
    let signal = |kind: &'static str| {
        metrics::counter!(METRIC_AGENT_PAGES,"selector"=>selector,"signal"=>kind).increment(1)
    };
    signal("all");
    if body["cursor"].is_string() {
        signal("has_more");
    }
    let Some(items) = body["items"].as_array() else {
        return;
    };
    if items.is_empty() {
        signal("empty");
    }
    let missing = items
        .iter()
        .filter(|item| item["status"] == "unavailable")
        .count();
    if missing > 0 {
        signal("unavailable");
    }
    if missing < items.len() {
        signal("evidence");
    }
    if body["coverage"] == "partial" {
        signal("partial");
    }
    if body["conflicts"]
        .as_array()
        .is_some_and(|pairs| !pairs.is_empty())
    {
        signal("conflict");
    }
    if let Some(reasons) = body["limitations"].as_array() {
        for name in [
            "truncated",
            "incomplete_citation",
            "unversioned_sources",
            "ambiguous_subject",
            "ambiguous_axis",
            "explicit_occurrence_days_only",
            "dated_observations_only",
            "unverified_basis",
        ] {
            if reasons.iter().any(|v| v == name) {
                signal(name);
            }
        }
    }
}
