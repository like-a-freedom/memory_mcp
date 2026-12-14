use super::*;
// Authenticate the exact receipt snapshot used for both data hashes. Never reopen
// mutable paths from the submission after the child has finished validation.
pub(super) fn bind_and_reduce(
    mut projection: Value,
    receipt: &str,
    validator: &str,
) -> Result<Value> {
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
