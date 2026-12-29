use super::{Catalog, run};
use serde_json::{Value, json};
use std::path::Path;

fn scenario(root: &Path, name: &str, checks: Value) {
    let dir = root.join(format!("server-{name}-2026-12-29T17-49-06-319Z"));
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("checks.json"), checks.to_string()).unwrap();
}

fn partial_report(root: &Path, catalog: Catalog) -> Value {
    let mut output = Vec::new();
    let error = run(root, catalog, &mut output).expect_err("partial run");
    assert_eq!(error, "incomplete requirements run");
    serde_json::from_slice(&output).expect("JSON report")
}

#[test]
fn separates_checks_without_changing_the_official_failures() {
    let root = tempfile::tempdir().unwrap();
    scenario(
        root.path(),
        "caching",
        json!([
            {"id":"sep-2549-resources-read-caching-hints","status":"SUCCESS"},
            {"id":"sep-2549-prompts-list-caching-hints","status":"FAILURE"}
        ]),
    );
    scenario(
        root.path(),
        "tools-call-error",
        json!([
            {"id":"tools-call-error","status":"FAILURE"},
            {"id":"wire-schema-valid","status":"SUCCESS"}
        ]),
    );
    let out = partial_report(root.path(), Catalog::Agent);
    assert_eq!(out["official"]["scored"]["FAILURE"], 2);
    assert_eq!(out["profile"]["required"]["SUCCESS"], 2);
    assert_eq!(out["profile"]["unsupported"]["FAILURE"], 1);
    assert_eq!(out["profile"]["applicable"]["FAILURE"], 1);
    assert_eq!(
        out["scenarios"]["tools-call-error"]["checks"][0]["status"],
        "FAILURE"
    );
    assert_eq!(out["complete"], false);
}

#[test]
fn distinguishes_operator_templates_and_subscription_ack_from_agent_opt_out() {
    let root = tempfile::tempdir().unwrap();
    scenario(
        root.path(),
        "resources-templates-read",
        json!([
            {"id":"resources-templates-read","status":"FAILURE"}
        ]),
    );
    scenario(
        root.path(),
        "server-stateless",
        json!([
            {"id":"sep-2575-server-sends-subscription-ack","status":"SKIPPED"},
            {"id":"sep-2575-server-tags-subscription-id","status":"SKIPPED"},
            {"id":"sep-2575-server-rejects-undeclared-capability","status":"FAILURE"},
            {"id":"sep-2575-server-no-log-without-loglevel","status":"FAILURE"},
            {"id":"sep-2575-http-server-meta-invalid-400","status":"SUCCESS"},
            {"id":"sep-2575-http-server-meta-invalid-400","status":"SUCCESS"}
        ]),
    );
    let agent = partial_report(root.path(), Catalog::Agent);
    let operator = partial_report(root.path(), Catalog::Operator);
    assert_eq!(agent["profile"]["unsupported"]["SKIPPED"], 2);
    assert_eq!(agent["profile"]["unsupported"]["FAILURE"], 2);
    assert_eq!(operator["profile"]["required"]["SKIPPED"], 2);
    assert_eq!(operator["profile"]["applicable"]["FAILURE"], 2);
    assert_eq!(operator["profile"]["required"]["SUCCESS"], 2);
    assert_eq!(operator["official"], agent["official"]);
}

#[test]
fn keeps_extension_and_pending_checks_visible_outside_the_official_score() {
    let root = tempfile::tempdir().unwrap();
    scenario(
        root.path(),
        "tasks-lifecycle",
        json!([{"id":"tasks-sync-tool-call","status":"FAILURE"}]),
    );
    scenario(
        root.path(),
        "http-header-validation",
        json!([{"id":"sep-2243-server-reject-invalid-headers","status":"SUCCESS"}]),
    );
    scenario(
        root.path(),
        "input-required-result-ignore-extra-params",
        json!([
            {"id":"sep-2322-ignore-unexpected-params","status":"WARNING"},
            {"id":"wire-schema-valid","status":"FAILURE"}
        ]),
    );
    let out = partial_report(root.path(), Catalog::Agent);
    assert_eq!(out["official"]["extension"]["FAILURE"], 1);
    assert_eq!(out["official"]["pending"]["SUCCESS"], 1);
    assert_eq!(out["official"]["scored"]["FAILURE"], 1);
    assert_eq!(out["scored_scenarios"], json!({"present":1,"failed":1}));
    assert_eq!(out["scored_profile"]["required"], json!({"FAILURE":1}));
    assert!(out["scored_profile"].get("applicable").is_none());
    assert_eq!(out["profile"]["required"]["FAILURE"], 1);
    assert_eq!(out["profile"]["applicable"]["FAILURE"], 1);
    assert_eq!(out["profile"]["unsupported"]["WARNING"], 1);
}

fn rejects(root: &Path, reason: &str) {
    let error = run(root, Catalog::Agent, std::io::sink()).expect_err("invalid run");
    assert!(error.contains(reason), "{error}");
}

#[test]
fn rejects_empty_check_lists() {
    let root = tempfile::tempdir().unwrap();
    scenario(root.path(), "tools-list", json!([]));
    rejects(root.path(), "empty checks");
}

#[test]
fn rejects_unknown_status_instead_of_counting_it_as_a_pass() {
    let root = tempfile::tempdir().unwrap();
    scenario(
        root.path(),
        "tools-list",
        json!([{"id":"tools-list","status":"BROKEN"}]),
    );
    rejects(root.path(), "unknown check status");
}

#[test]
fn rejects_scenarios_outside_the_pinned_requirement_set() {
    let root = tempfile::tempdir().unwrap();
    scenario(
        root.path(),
        "tools-call-not-in-revision",
        json!([{"id":"test","status":"SUCCESS"}]),
    );
    rejects(root.path(), "unknown scenario");
}

#[test]
fn rejects_duplicate_runs_instead_of_overwriting_earlier_failures() {
    let root = tempfile::tempdir().unwrap();
    let name = "tools-list";
    scenario(
        root.path(),
        name,
        json!([{"id":"tools-list","status":"FAILURE"}]),
    );
    std::fs::rename(
        root.path()
            .join("server-tools-list-2026-12-29T17-49-06-319Z"),
        root.path()
            .join("server-tools-list-2026-12-29T18-49-06-319Z"),
    )
    .unwrap();
    scenario(
        root.path(),
        name,
        json!([{"id":"tools-list","status":"SUCCESS"}]),
    );
    rejects(root.path(), "duplicate scenario");
}

fn run_with_failure(scenario_name: &str, check_id: &str) -> Result<(), String> {
    let root = tempfile::tempdir().unwrap();
    for &(_, names) in super::REQUIREMENTS {
        for &name in names {
            let check = if name == scenario_name {
                json!({"id":check_id, "status":"FAILURE"})
            } else {
                json!({"id":"wire-schema-valid", "status":"SUCCESS"})
            };
            scenario(root.path(), name, json!([check]));
        }
    }
    run(root.path(), Catalog::Agent, std::io::sink())
}

#[test]
fn unsupported_scored_failure_still_fails_the_official_run() {
    let error = run_with_failure("prompts-list", "prompts-list").unwrap_err();
    assert_eq!(error, "scored conformance checks failed");
}

#[test]
fn unscored_fixture_failures_do_not_count_toward_the_official_score() {
    run_with_failure("tasks-lifecycle", "tasks-sync-tool-call").unwrap();
}

#[test]
fn unscored_wire_schema_failure_is_a_local_protocol_regression() {
    let error = run_with_failure("tasks-lifecycle", "wire-schema-valid").unwrap_err();
    assert_eq!(error, "required profile checks failed");
}

#[test]
fn skipped_required_check_makes_complete_report_inconclusive() {
    let root = tempfile::tempdir().unwrap();
    for &(_, names) in super::REQUIREMENTS {
        for &name in names {
            let status = if name == "tools-list" {
                "SKIPPED"
            } else {
                "SUCCESS"
            };
            scenario(
                root.path(),
                name,
                json!([{"id":"wire-schema-valid", "status": status}]),
            );
        }
    }
    let mut output = Vec::new();
    let error = run(root.path(), Catalog::Agent, &mut output).expect_err("required skip must fail");
    assert_eq!(error, "required profile checks skipped");
    let report: Value = serde_json::from_slice(&output).unwrap();
    assert_eq!(report["complete"], true);
    assert_eq!(report["profile"]["required"]["SKIPPED"], 1);
}

#[test]
fn all_skipped_checks_are_inconclusive() {
    let root = tempfile::tempdir().unwrap();
    for &(_, names) in super::REQUIREMENTS {
        for &name in names {
            scenario(
                root.path(),
                name,
                json!([{"id":"wire-schema-valid", "status":"SKIPPED"}]),
            );
        }
    }
    let mut output = Vec::new();
    assert_eq!(
        run(root.path(), Catalog::Agent, &mut output).unwrap_err(),
        "required profile checks skipped"
    );
    let report: Value = serde_json::from_slice(&output).unwrap();
    assert_eq!(report["complete"], true);
    assert_eq!(report["scored_scenarios"]["failed"], 0);
}

#[test]
fn skipped_unsupported_check_does_not_fail_a_complete_run() {
    let root = tempfile::tempdir().unwrap();
    for &(_, names) in super::REQUIREMENTS {
        for &name in names {
            let check = if name == "prompts-list" {
                json!({"id":"prompts-list", "status":"SKIPPED"})
            } else {
                json!({"id":"wire-schema-valid", "status":"SUCCESS"})
            };
            scenario(root.path(), name, json!([check]));
        }
    }
    run(root.path(), Catalog::Agent, std::io::sink()).expect("unsupported skip is allowed");
}
