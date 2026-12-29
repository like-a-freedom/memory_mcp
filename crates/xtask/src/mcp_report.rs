//! Classify individual checks without modifying the official runner's results.
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Clone, Copy, clap::ValueEnum)]
pub enum Catalog {
    Agent,
    Operator,
}

type Totals = BTreeMap<&'static str, BTreeMap<String, usize>>;

fn count(totals: &mut Totals, group: &'static str, status: &str) {
    *totals
        .entry(group)
        .or_default()
        .entry(status.to_owned())
        .or_default() += 1;
}

// Frozen server selection in @modelcontextprotocol/conformance 0.2.0,
// requirements/2026-07-28.yaml. Reject missing, duplicate and foreign scenarios.
const REQUIREMENTS: &[(&str, &[&str])] = &[
    (
        "scored",
        &[
            "server-stateless",
            "completion-complete",
            "tools-list",
            "tools-call-simple-text",
            "tools-call-image",
            "tools-call-audio",
            "tools-call-embedded-resource",
            "tools-call-mixed-content",
            "tools-call-error",
            "tools-call-with-progress",
            "server-sse-multiple-streams",
            "resources-list",
            "resources-read-text",
            "resources-read-binary",
            "resources-templates-read",
            "sep-2164-resource-not-found",
            "prompts-list",
            "prompts-get-simple",
            "prompts-get-with-args",
            "prompts-get-embedded-resource",
            "prompts-get-with-image",
            "dns-rebinding-protection",
            "caching",
            "input-required-result-basic-elicitation",
            "input-required-result-basic-sampling",
            "input-required-result-basic-list-roots",
            "input-required-result-request-state",
            "input-required-result-multiple-input-requests",
            "input-required-result-multi-round",
            "input-required-result-missing-input-response",
            "input-required-result-non-tool-request",
            "input-required-result-result-type",
            "input-required-result-unsupported-methods",
            "input-required-result-tampered-state",
            "input-required-result-capability-check",
            "input-required-result-ignore-extra-params",
            "input-required-result-validate-input",
        ],
    ),
    (
        "pending",
        &[
            "json-schema-2020-12",
            "http-header-validation",
            "http-custom-header-server-validation",
        ],
    ),
    (
        "extension",
        &[
            "tasks-lifecycle",
            "tasks-capability-negotiation",
            "tasks-wire-fields",
            "tasks-request-state-removal",
            "tasks-mrtr-input",
            "tasks-request-headers",
            "tasks-dispatch-and-envelope",
            "tasks-status-notifications",
            "tasks-required-task-error",
            "tasks-mrtr-composition",
        ],
    ),
];

fn category(catalog: Catalog, scenario: &str, id: &str) -> &'static str {
    match (scenario, id) {
        // A bad JSON-RPC response is always a defect, even to a probe for an absent feature.
        (_, "wire-schema-valid") => "required",
        ("caching", "sep-2549-prompts-list-caching-hints") => "unsupported",
        (
            "server-stateless",
            "sep-2575-server-rejects-undeclared-capability"
            | "sep-2575-missing-capability-http-400",
        ) => "applicable",
        (
            "server-stateless",
            "sep-2575-http-server-no-independent-requests-on-stream"
            | "sep-2575-server-no-log-without-loglevel"
            | "sep-2575-server-sends-prompts-list-changed-on-subscription"
            | "sep-2575-server-sends-tools-list-changed-on-subscription",
        ) => "unsupported",
        (
            "server-stateless",
            "sep-2575-server-sends-subscription-ack"
            | "sep-2575-server-tags-subscription-id"
            | "sep-2575-server-honors-notification-filter",
        ) if matches!(catalog, Catalog::Agent) => "unsupported",
        ("resources-templates-read", _) if matches!(catalog, Catalog::Agent) => "unsupported",
        (
            "tools-call-simple-text"
            | "tools-call-error"
            | "resources-read-text"
            | "resources-templates-read"
            | "json-schema-2020-12",
            _,
        ) => "applicable",
        ("tasks-mrtr-input" | "tasks-mrtr-composition" | "tasks-status-notifications", _) => {
            "unsupported"
        }
        (name, _) if name.starts_with("tasks-") => match catalog {
            Catalog::Agent => "applicable",
            Catalog::Operator => "unsupported",
        },
        (
            "completion-complete"
            | "resources-read-binary"
            | "http-custom-header-server-validation"
            | "tools-call-image"
            | "tools-call-audio"
            | "tools-call-embedded-resource"
            | "tools-call-mixed-content"
            | "tools-call-with-progress",
            _,
        ) => "unsupported",
        (name, _) if name.starts_with("prompts-") || name.starts_with("input-required-result-") => {
            "unsupported"
        }
        _ => "required",
    }
}

pub fn run(root: &Path, catalog: Catalog, output: impl std::io::Write) -> Result<(), String> {
    let mut expected: BTreeMap<_, _> = REQUIREMENTS
        .iter()
        .flat_map(|(tier, names)| names.iter().map(move |name| (*name, *tier)))
        .collect();
    let mut profile = Totals::new();
    let mut scored_profile = Totals::new();
    let mut scored_scenarios = 0;
    let mut failed_scenarios = 0;
    let mut official = Totals::new();
    let mut scenarios = BTreeMap::new();
    for entry in std::fs::read_dir(root).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if !path.is_dir() {
            continue;
        }
        let dir = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        // Runner suffix: -YYYY-MM-DDTHH-MM-SS-mmmZ.
        let name = dir
            .strip_prefix("server-")
            .and_then(|s| s.rsplit_once('T'))
            .and_then(|(date, _)| date.rsplitn(4, '-').nth(3))
            .ok_or_else(|| format!("unrecognized scenario directory: {dir}"))?;
        if scenarios.contains_key(name) {
            return Err(format!("duplicate scenario: {name}"));
        }
        let tier = expected
            .remove(name)
            .ok_or_else(|| format!("unknown scenario: {name}"))?;
        let data = std::fs::read(path.join("checks.json")).map_err(|e| format!("{dir}: {e}"))?;
        let checks: Vec<Value> =
            serde_json::from_slice(&data).map_err(|e| format!("{dir}: {e}"))?;
        if checks.is_empty() {
            return Err(format!("{dir}: empty checks"));
        }
        if tier == "scored" {
            scored_scenarios += 1;
            if checks.iter().any(|check| check["status"] == "FAILURE") {
                failed_scenarios += 1;
            }
        }
        let mut rows = Vec::new();
        for check in checks {
            let id = check["id"]
                .as_str()
                .filter(|id| !id.trim().is_empty())
                .ok_or_else(|| format!("{dir}: missing check id"))?;
            let status = check["status"]
                .as_str()
                .ok_or_else(|| format!("{dir}: missing status"))?;
            if !matches!(status, "SUCCESS" | "SKIPPED" | "FAILURE" | "WARNING") {
                return Err(format!("{dir}: unknown check status {status}"));
            }
            let group = category(catalog, name, id);
            count(&mut profile, group, status);
            count(&mut official, tier, status);
            if tier == "scored" {
                count(&mut scored_profile, group, status);
            }
            rows.push(json!({"id":id,"status":status,"group":group}));
        }
        scenarios.insert(name.to_string(), json!({"scoring":tier, "checks":rows}));
    }
    let complete = expected.is_empty();
    let missing: Vec<_> = expected.into_keys().collect();
    let catalog = match catalog {
        Catalog::Agent => "agent",
        Catalog::Operator => "operator",
    };
    let report = json!({
        "revision": "2026-07-28",
        "catalog": catalog,
        "complete": complete,
        "missing": missing,
        "official": official,
        "scored_scenarios": {"present": scored_scenarios, "failed": failed_scenarios},
        "scored_profile": scored_profile,
        "profile": profile,
        "scenarios": scenarios,
    });
    serde_json::to_writer_pretty(output, &report).map_err(|e| e.to_string())?;
    if !complete {
        return Err("incomplete requirements run".into());
    }
    if failed_scenarios > 0 {
        return Err("scored conformance checks failed".into());
    }
    if profile
        .get("required")
        .is_some_and(|counts| counts.contains_key("FAILURE"))
    {
        return Err("required profile checks failed".into());
    }
    if profile
        .get("required")
        .is_some_and(|counts| counts.contains_key("SKIPPED"))
    {
        return Err("required profile checks skipped".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests;
