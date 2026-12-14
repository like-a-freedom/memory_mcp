use super::*;
use capture::Trace;
use eval_harness::{
    CorpusSplit, EvalCaseOutcome, GateStatus, LabelTrust, RunVerdict, derive_run_verdict,
    evaluate_metric_gate, evaluate_missing_metric,
};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    path::Path,
    time::Duration,
};
use tokio::time::Instant;

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Partition {
    index: usize,
    count: usize,
}
impl std::str::FromStr for Partition {
    type Err = String;
    fn from_str(raw: &str) -> std::result::Result<Self, String> {
        let parse = || {
            let (i, n) = raw.split_once('/')?;
            Some(Self {
                index: i.parse().ok()?,
                count: n.parse().ok()?,
            })
        };
        parse()
            .filter(|p| p.count > 1 && p.index < p.count)
            .ok_or("expected zero-based INDEX/COUNT, COUNT >= 2".into())
    }
}
pub fn digest(value: &impl Serialize) -> Result<String> {
    Ok(hex::encode(Sha256::digest(serde_json::to_vec(value)?)))
}
pub(super) fn file_digest(path: &Path) -> Result<String> {
    let mut hash = Sha256::new();
    use std::io::Read;
    let mut f = File::open(path)?;
    let mut buf = [0; 65536];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    Ok(hex::encode(hash.finalize()))
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Bundle {
    schema_version: String,
    profile: Profile,
    binary_sha256: String,
    definitions: BTreeMap<String, String>,
    expected: Vec<Key>,
    partition: Option<Partition>,
    traces: Vec<Trace>,
}
fn definitions(p: &Profile, r: &Registry) -> Result<BTreeMap<String, String>> {
    p.suites
        .iter()
        .map(|d| {
            let s = r[d.id.as_str()].native()?.suite;
            Ok((d.id.clone(), digest(&(s.identity(), s.grants()))?))
        })
        .collect()
}
fn selected(keys: &[Key], part: Option<Partition>) -> Result<Vec<Key>> {
    if part.is_some_and(|p| p.count < 2 || p.count > keys.len() || p.index >= p.count) {
        return Err("invalid or empty shard".into());
    }
    Ok(keys
        .iter()
        .enumerate()
        .filter(|(i, _)| part.is_none_or(|p| i % p.count == p.index))
        .map(|(_, k)| k.clone())
        .collect())
}
pub async fn run(
    reg: &Registry,
    p: Profile,
    output: &Path,
    partition: Option<Partition>,
) -> Result<u8> {
    let expected = prepare(p.clone(), reg)?;
    let keys = selected(&expected, partition)?;
    let deadline = Instant::now() + Duration::from_secs(p.time_budget_seconds);
    let binary = fs::canonicalize(std::env::var("MEMORY_MCP_BINARY")?)?;
    let mut bundle = Bundle {
        schema_version: "memory-mcp-agent-trace/v1".into(),
        binary_sha256: file_digest(&binary)?,
        definitions: definitions(&p, reg)?,
        profile: p,
        expected,
        partition,
        traces: vec![],
    };
    fs::create_dir(output)?;
    let dir = output.canonicalize()?;
    let mut journal = File::create_new(dir.join("events.jsonl"))?;
    for key in keys {
        let trace = capture::capture(
            reg[key.suite.as_str()].native()?.suite,
            bundle.profile.config(&key.suite)?,
            key,
            &dir,
            &binary,
            deadline,
            &mut journal,
        )
        .await?;
        let failed = trace.failure.is_some();
        bundle.traces.push(trace);
        if failed {
            break;
        }
    }
    if file_digest(&binary)? != bundle.binary_sha256 {
        return Err("server executable changed during capture".into());
    }
    publish(reg, bundle, &dir, vec![])
}
fn budget_status(times: impl IntoIterator<Item = u64>, seconds: u64) -> GateStatus {
    let sum = times.into_iter().try_fold(0_u64, u64::checked_add);
    if sum.is_some_and(|ms| ms <= seconds.saturating_mul(1000)) {
        GateStatus::Passed
    } else {
        GateStatus::Invalid
    }
}
fn publish(reg: &Registry, b: Bundle, dir: &Path, parents: Vec<String>) -> Result<u8> {
    let seal = digest(&b)?;
    serde_json::to_writer(File::create_new(dir.join("trace.json"))?, &b)?;
    let mut outcomes = vec![];
    let mut calls = 0;
    for trace in &b.traces {
        let suite = reg[trace.key.suite.as_str()].native()?.suite;
        let status = if trace.failure.is_some() {
            CaseStatus::Invalid
        } else {
            suite.grade(
                &trace.events,
                &trace.key,
                b.profile.config(&trace.key.suite)?,
            )?
        };
        let mut out = EvalCaseOutcome::new(
            &trace.key.suite,
            format!("{}#{}", trace.key.case, trace.key.trial),
            suite.mode(),
            CorpusSplit::Test,
            LabelTrust::Weak,
            status,
        );
        if status != CaseStatus::Invalid {
            out.evidence = suite.evidence(
                status,
                &trace.events,
                &trace.key,
                b.profile.config(&trace.key.suite)?,
            )?;
        }
        out.invalid_reason = trace.failure.clone();
        out.duration_ms = trace.duration_ms;
        calls += trace.events.iter().filter(|e| e.tool.is_some()).count();
        outcomes.push(out);
    }
    let mut summaries = vec![];
    for d in &b.profile.suites {
        let rows: Vec<_> = outcomes
            .iter()
            .filter(|o| o.suite_id() == d.id)
            .cloned()
            .collect();
        if rows.is_empty() {
            continue;
        }
        if rows.iter().all(|o| o.status == CaseStatus::Invalid) {
            summaries.push(eval_harness::SuiteSummary {
                suite_id: d.id.clone(),
                mode: rows[0].mode,
                total: rows.len(),
                passed: 0,
                invalid: rows.len(),
                quality_failed: 0,
                metrics: BTreeMap::new(),
            });
        } else {
            summaries.extend(reg[d.id.as_str()].native()?.reducer.reduce(&rows)?);
        }
    }
    let mut gates = vec![];
    if b.partition.is_none() {
        for g in &b.profile.gates {
            let decision = match summaries
                .iter()
                .find(|s| s.suite_id == g.suite_id)
                .and_then(|s| s.metrics.get(&g.metric))
            {
                Some(v) => {
                    let mut gate = evaluate_metric_gate(*v, Some(g.hard_floor), None, None);
                    gate.suite_id = g.suite_id.clone();
                    gate.metric = g.metric.clone();
                    gate
                }
                None => evaluate_missing_metric(&g.suite_id, &g.metric),
            };
            gates.push(decision);
        }
    }
    let budget = budget_status(
        b.traces.iter().map(|t| t.duration_ms),
        b.profile.time_budget_seconds,
    );
    let verdict = derive_run_verdict(&outcomes, &gates, budget.clone(), &[]);
    let shard = b.partition.is_some();
    let report = json!({
        "schema_version":"memory-mcp-agent-eval/v1",
        "trace_sha256":seal,"parents":parents,"binary_sha256":b.binary_sha256,
        "definitions":b.definitions,"profile_sha256":digest(&b.profile)?,
        "partition":b.partition,"expected":b.expected.len(),"observed":outcomes.len(),
        "summaries":summaries,"outcomes":outcomes,"gates":gates,"budget":budget,
        "tool_calls":calls,"tokens":null,"cost":null,"verdict":(!shard).then_some(verdict)
    });
    serde_json::to_writer_pretty(File::create_new(dir.join("result.json"))?, &report)?;
    println!(
        "{} of {} trials recorded ({})",
        outcomes.len(),
        b.expected.len(),
        if shard {
            "shard".to_string()
        } else {
            format!("{verdict:?}")
        }
    );
    Ok(match verdict {
        RunVerdict::Invalid => 2,
        RunVerdict::QualityFailed if !shard => 1,
        _ => 0,
    })
}

fn read_bundle(reg: &Registry, dir: &Path) -> Result<(Bundle, String)> {
    let json: Value = serde_json::from_reader(File::open(dir.join("result.json"))?)?;
    let b: Bundle = serde_json::from_reader(File::open(dir.join("trace.json"))?)?;
    let seal = digest(&b)?;
    if json["trace_sha256"] != seal {
        return Err("trace digest mismatch".into());
    }
    if json["schema_version"] != "memory-mcp-agent-eval/v1"
        || b.schema_version != "memory-mcp-agent-trace/v1"
        || prepare(b.profile.clone(), reg)? != b.expected
        || definitions(&b.profile, reg)? != b.definitions
    {
        return Err("incompatible evidence".into());
    }
    if b.traces
        .iter()
        .map(|t| &t.key)
        .ne(selected(&b.expected, b.partition)?.iter())
        || b.traces
            .iter()
            .any(|t| t.failure.is_some() || t.catalog.is_none())
    {
        return Err("incomplete or invalid evidence".into());
    }
    Ok((b, seal))
}
pub fn replay(
    reg: &Registry,
    inputs: &[std::path::PathBuf],
    output: &Path,
    merge: bool,
) -> Result<u8> {
    let mut inputs = inputs.iter();
    let (mut b, first) = read_bundle(reg, inputs.next().ok_or("missing input")?)?;
    let mut parents = vec![first];
    if merge {
        let part = b.partition.ok_or("expected shards")?;
        let mut indices = BTreeSet::from([part.index]);
        for dir in inputs {
            let (next, seal) = read_bundle(reg, dir)?;
            let p = next.partition.ok_or("expected partition")?;
            if p.count != part.count
                || !indices.insert(p.index)
                || next.binary_sha256 != b.binary_sha256
                || next.profile != b.profile
                || next.definitions != b.definitions
            {
                return Err("duplicate or incompatible shard".into());
            }
            b.traces.extend(next.traces);
            parents.push(seal);
        }
        if indices.len() != part.count {
            return Err("missing partition".into());
        }
        b.traces.sort_by(|a, b| a.key.cmp(&b.key));
        b.partition = None;
    } else if b.partition.is_some() || inputs.len() != 0 {
        return Err("rescore requires one complete run".into());
    }
    let mut catalogs = BTreeMap::new();
    for t in &b.traces {
        if catalogs
            .insert(&t.key.suite, &t.catalog)
            .is_some_and(|c| c != &t.catalog)
        {
            return Err("incompatible MCP catalog".into());
        }
    }
    fs::create_dir(output)?;
    publish(reg, b, output, parents)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn combined_trials_must_fit_the_declared_budget() {
        assert_eq!(budget_status([650, 600], 1), GateStatus::Invalid);
    }
    #[test]
    fn time_cost_is_checked_without_integer_wrap() {
        assert_eq!(budget_status([u64::MAX, 1], 90), GateStatus::Invalid);
    }
}
