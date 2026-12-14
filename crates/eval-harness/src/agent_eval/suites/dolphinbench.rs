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

mod evidence;
use evidence::bind_and_reduce;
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

    fn score(mut p: Value) -> Result<Value> {
        use sha2::{Digest, Sha256};
        let text = fixture()["controller"].to_string();
        let receipt = hex::encode(Sha256::digest(text.as_bytes()));
        p["receipt_text"] = json!(text);
        p["receipt_sha256"] = json!(receipt);
        bind_and_reduce(p, &receipt, &"a".repeat(64))
    }

    #[test]
    fn projection_must_match_trusted_controller_bytes() {
        let mut p = fixture();
        p["controller"]["kind"] = json!("participant");
        assert!(score(p).is_err());
    }

    #[test]
    fn ordinary_failures_are_valid_without_a_quality_gate() {
        let result = score(fixture()).unwrap();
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
        assert_eq!(score(p).unwrap()["accuracy"], 1.);
    }

    macro_rules! rejects {
        ($name:ident, $path:literal, $value:expr) => {
            #[test]
            fn $name() {
                let mut p = fixture();
                *p.pointer_mut($path).unwrap() = $value;
                assert!(score(p).is_err());
            }
        };
    }
    rejects!(duplicate_task, "/rows/1/test_id", json!("001"));
    rejects!(unknown_persona, "/rows/1/persona", json!("unknown"));
    rejects!(empty_grade, "/rows/1/grade_sha256", json!(""));
    rejects!(negative_duration, "/rows/1/duration_ms", json!(-1));
    rejects!(wrong_passes, "/passes", json!(598));
    rejects!(wrong_persona_total, "/passes_by_persona/alex", json!(200));
    rejects!(wrong_time, "/phases/tests/total_duration_ms", json!(1199));
    rejects!(wrong_median, "/phases/tests/median_duration_ms", json!(0));
    rejects!(negative_cost, "/phases/ingestion/total_cost_usd", json!(-1));
    rejects!(missing_cost, "/phases/tests/total_cost_usd", Value::Null);
    rejects!(foreign_commit, "/upstream_commit", json!("foreign"));
    rejects!(wrong_schema, "/schema_version", json!("v2"));
    #[test]
    fn missing_task_invalidates_run() {
        let mut p = fixture();
        p["rows"].as_array_mut().unwrap().pop();
        assert!(score(p).is_err());
    }
}
