//! The pinned Python grader owns task semantics. Rust checks the evidence binding
//! and derives accuracy from every row, independently of the upstream totals.
use super::super::*;
use serde_json::json;
use std::{path::Path, process::Stdio, time::Duration};

pub struct DolphinBench;

fn pin() -> Result<Value> {
    Ok(serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/evals/DOLPHINBENCH_RELEASE.json"
    )))?)
}

fn valid_hash(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

#[async_trait::async_trait]
impl external::Verifier for DolphinBench {
    fn id(&self) -> &'static str {
        "dolphinbench"
    }
    async fn verify(&self, input: &Path) -> Result<Value> {
        let receipt = std::env::var("DOLPHINBENCH_RECEIPT_SHA256")
            .map_err(|_| "missing trusted DOLPHINBENCH_RECEIPT_SHA256")?;
        if !valid_hash(&receipt) {
            return Err("invalid controller pin".into());
        }
        let crate_root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let script = crate_root.join("participants/dolphinbench/verify_import.py");
        let python = crate_root.join("../../target/dolphin-p0/venv/bin/python");
        let mut command = tokio::process::Command::new(python);
        command
            .args(["-I", "-B"])
            .arg(&script)
            .arg(input)
            .arg(&receipt)
            .current_dir(crate_root)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("GIT_NO_LAZY_FETCH", "1")
            .stdin(Stdio::null())
            .kill_on_drop(true);
        let output = tokio::time::timeout(Duration::from_secs(600), command.output()).await??;
        if !output.status.success() {
            return Err("DolphinBench verification failed (check pinned environment, archive and controller evidence)".into());
        }
        let projection: Value = serde_json::from_slice(&output.stdout)?;
        bind_and_reduce(projection, &receipt, &report::file_digest(&script)?)
    }
}

// Authenticate the exact receipt snapshot used for both data hashes. Never reopen
// mutable paths from the submission after the child has finished validation.
fn bind_and_reduce(mut projection: Value, receipt: &str, validator: &str) -> Result<Value> {
    use sha2::{Digest, Sha256};
    let text = projection
        .as_object_mut()
        .and_then(|v| v.remove("receipt_text"))
        .ok_or("missing receipt")?;
    let raw = text.as_str().ok_or("invalid receipt")?;
    if projection["receipt_sha256"] != receipt
        || projection["validator_sha256"] != validator
        || hex::encode(Sha256::digest(raw.as_bytes())) != receipt
        || projection["controller"] != serde_json::from_str::<Value>(raw)?
    {
        return Err("evidence identity changed".into());
    }
    reduce(projection)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Task {
    persona: String,
    test_id: String,
    duration_ms: f64,
    passed: bool,
    actions_sha256: String,
    grade_sha256: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Phase {
    records: usize,
    total_duration_ms: f64,
    median_duration_ms: f64,
    total_cost_usd: f64,
}
impl Phase {
    fn valid(&self, n: usize) -> bool {
        self.records == n
            && self.median_duration_ms <= self.total_duration_ms
            && [
                self.total_cost_usd,
                self.median_duration_ms,
                self.total_duration_ms,
            ]
            .iter()
            .all(|v| v.is_finite() && *v >= 0.)
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Phases {
    ingestion: Phase,
    tests: Phase,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Projection {
    schema_version: String,
    upstream_commit: String,
    receipt_sha256: String,
    validator_sha256: String,
    controller: Value,
    phases: Phases,
    passes: usize,
    passes_by_persona: BTreeMap<String, usize>,
    rows: Vec<Task>,
}

fn reduce(mut value: Value) -> Result<Value> {
    let p: Projection = serde_json::from_value(value.clone())?;
    let release = pin()?;
    if p.schema_version != "dolphinbench-import/v1"
        || p.upstream_commit != release["commit"]
        || p.controller["release_sha256"] != release["manifest_sha256"]
        || !valid_hash(&p.receipt_sha256)
        || !valid_hash(&p.validator_sha256)
        || !p.phases.ingestion.valid(13539)
        || !p.phases.tests.valid(600)
        || p.rows.len() != 600
    {
        return Err("invalid DolphinBench projection or phase totals".into());
    }
    let mut counts = BTreeMap::from([
        ("alex".to_owned(), 0usize),
        ("morgan".to_owned(), 0),
        ("riley".to_owned(), 0),
    ]);
    let mut seen = BTreeSet::new();
    let mut times = Vec::with_capacity(600);
    for row in &p.rows {
        let passed = counts.get_mut(&row.persona).ok_or("unknown persona")?;
        if row.test_id.len() != 3
            || !row.test_id.bytes().all(|b| b.is_ascii_digit())
            || !(1..=200).contains(&row.test_id.parse::<u16>()?)
            || !seen.insert((&row.persona, &row.test_id))
            || !valid_hash(&row.actions_sha256)
            || !valid_hash(&row.grade_sha256)
            || !row.duration_ms.is_finite()
            || row.duration_ms < 0.
        {
            return Err("invalid or duplicate task evidence".into());
        }
        *passed += usize::from(row.passed);
        times.push(row.duration_ms);
    }
    let passed = counts.values().sum::<usize>();
    let total = times.iter().sum::<f64>();
    times.sort_by(f64::total_cmp);
    let median = times[299].midpoint(times[300]);
    let stats = p.phases.tests;
    if counts != p.passes_by_persona
        || passed != p.passes
        || !total.is_finite()
        || (stats.total_duration_ms - total).abs() > 1e-12 * total
        || stats.median_duration_ms != median
    {
        return Err("task totals disagree with validation".into());
    }
    value["accuracy"] = json!(passed as f64 / 600.);
    value["accuracy_by_persona"] = serde_json::to_value(
        counts
            .into_iter()
            .map(|(k, n)| (k, n as f64 / 200.))
            .collect::<BTreeMap<_, _>>(),
    )?;
    value["verdict"] = Value::Null;
    value["suite"] = json!("dolphinbench");
    Ok(value)
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fixture() -> Value {
        let hash = "a".repeat(64);
        let mut rows = vec![];
        for name in ["alex", "morgan", "riley"] {
            for id in 1..=200 {
                rows.push(
                    json!({"persona":name,"test_id":format!("{id:03}"),"passed":id!=1,
                       "duration_ms":2,"actions_sha256":hash,"grade_sha256":hash}),
                );
            }
        }
        json!({"schema_version":"dolphinbench-import/v1","receipt_sha256":hash,"validator_sha256":hash,
        "upstream_commit":pin().unwrap()["commit"],"controller":{"release_sha256":pin().unwrap()["manifest_sha256"],"kind":"synthetic"},
        "passes":597,"passes_by_persona":{"alex":199,"morgan":199,"riley":199},
        "rows":rows,"phases":{
            "ingestion":{"records":13539,"total_duration_ms":13539,"median_duration_ms":1,"total_cost_usd":4},
            "tests":{"records":600,"total_duration_ms":1200,"median_duration_ms":2,"total_cost_usd":1}
        }})
    }

    #[test]
    fn projection_must_match_trusted_controller_bytes() {
        use sha2::{Digest, Sha256};
        let mut p = fixture();
        let text = p["controller"].to_string();
        let pin = hex::encode(Sha256::digest(text.as_bytes()));
        p["receipt_text"] = json!(text);
        p["receipt_sha256"] = json!(pin);
        let validator = "a".repeat(64);
        assert!(bind_and_reduce(p.clone(), &pin, &validator).is_ok());
        p["controller"]["kind"] = json!("participant");
        assert!(bind_and_reduce(p, &pin, &validator).is_err());
    }

    #[test]
    fn ordinary_failures_are_valid_without_a_quality_gate() {
        let result = reduce(fixture()).unwrap();
        assert_eq!(result["accuracy"], 0.995);
        assert!(result["verdict"].is_null());
        assert_eq!(result["rows"].as_array().unwrap().len(), 600);
    }

    #[test]
    fn every_task_can_pass() {
        let mut p = fixture();
        for row in p["rows"].as_array_mut().unwrap() {
            row["passed"] = json!(true);
        }
        p["passes"] = json!(600);
        p["passes_by_persona"] = json!({"alex":200,"morgan":200,"riley":200});
        assert_eq!(reduce(p).unwrap()["accuracy"], 1.);
    }

    #[test]
    fn invalid_measurements_have_no_score() {
        for (path, value) in [
            ("/rows/1/test_id", json!("001")),
            ("/rows/1/persona", json!("unknown")),
            ("/rows/1/grade_sha256", json!("")),
            ("/rows/1/duration_ms", json!(-1)),
            ("/passes", json!(598)),
            ("/passes_by_persona/alex", json!(200)),
            ("/phases/tests/total_duration_ms", json!(1199)),
            ("/phases/tests/median_duration_ms", json!(0)),
            ("/phases/ingestion/total_cost_usd", json!(-1)),
            ("/phases/tests/total_cost_usd", Value::Null),
            ("/upstream_commit", json!("foreign")),
            ("/schema_version", json!("v2")),
        ] {
            let mut p = fixture();
            *p.pointer_mut(path).unwrap() = value;
            assert!(reduce(p).is_err(), "{path}");
        }
    }

    #[test]
    fn missing_task_invalidates_run() {
        let mut p = fixture();
        p["rows"].as_array_mut().unwrap().pop();
        assert!(reduce(p).is_err());
    }
}
