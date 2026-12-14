//! Static suite definitions. No legacy profile parser or product internals.
mod agent;
mod external;
use eval_harness::{RatioMetricSpec, RatioReducer, SuiteReducer};
pub use external::import;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
mod suites {
    pub mod agent_memory;
    pub mod dolphinbench;
    pub mod lifecycle;
}

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    schema_version: String,
    profile: String,
    time_budget_seconds: u64,
    suites: Vec<Declaration>,
    gates: Vec<Gate>,
}
impl Profile {
    fn config(&self, id: &str) -> Result<&Value> {
        self.suites
            .iter()
            .find(|d| d.id == id)
            .map(|d| &d.config)
            .ok_or("unregistered suite".into())
    }
}
#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
struct Declaration {
    id: String,
    config: Value,
}
#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
struct Gate {
    suite_id: String,
    metric: String,
    hard_floor: f64,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub struct Key {
    suite: String,
    case: String,
    trial: u32,
}

#[async_trait::async_trait]
pub trait Suite: Sync {
    fn grants(&self) -> &'static [Tool];
    fn mode(&self) -> EvalMode;
    fn identity(&self) -> Value;
    async fn execute(&self, trial: &mut Trial<'_>, key: &Key, config: &Value) -> Result<()>;
    fn grade(&self, events: &[Event], key: &Key, config: &Value) -> Result<CaseStatus>;
    fn id(&self) -> &'static str;
    fn cases(&self, config: Value) -> Result<Vec<(String, u32)>>;
    /// Override this hook with the evidence consumed by a suite-specific reducer.
    fn evidence(
        &self,
        status: CaseStatus,
        _events: &[Event],
        _key: &Key,
        _config: &Value,
    ) -> Result<BTreeMap<String, MetricEvidence>> {
        Ok(BTreeMap::from([(
            "success".into(),
            MetricEvidence::Ratio {
                numerator: u64::from(status == CaseStatus::Passed),
                denominator: 1,
            },
        )]))
    }
    fn metrics(&self) -> &'static [RatioMetricSpec] {
        &[RatioMetricSpec {
            evidence_key: "success",
            metric_name: "success_rate",
        }]
    }
    fn reducer(&self) -> Box<dyn SuiteReducer> {
        Box::new(RatioReducer::new(self.id(), self.metrics()))
    }
}
pub enum Registered {
    Native(Native),
    External(&'static dyn external::Verifier),
}
impl Registered {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Native(_) => "native",
            Self::External(_) => "external",
        }
    }
    fn native(&self) -> Result<&Native> {
        match self {
            Self::Native(n) => Ok(n),
            Self::External(_) => Err("external suite requires import".into()),
        }
    }
}
pub struct Native {
    suite: &'static dyn Suite,
    reducer: Box<dyn SuiteReducer>,
}
pub type Registry = BTreeMap<&'static str, Registered>;
pub fn registry() -> Result<Registry> {
    let definitions: &[&dyn Suite] = &[
        &suites::lifecycle::Lifecycle,
        &suites::agent_memory::AgentMemory,
    ];
    let mut registry = build_registry(definitions.iter().map(|&s| (s, s.reducer())))?;
    let external: &[&dyn external::Verifier] = &[&suites::dolphinbench::DolphinBench];
    for &suite in external {
        if suite.id().is_empty()
            || registry
                .insert(suite.id(), Registered::External(suite))
                .is_some()
        {
            return Err("invalid or duplicate definition".into());
        }
    }
    Ok(registry)
}
pub fn build_registry(
    definitions: impl IntoIterator<Item = (&'static dyn Suite, Box<dyn SuiteReducer>)>,
) -> Result<Registry> {
    let mut map = Registry::new();
    for (suite, reducer) in definitions {
        if suite.id().is_empty()
            || reducer.suite_id().as_str() != suite.id()
            || map
                .insert(suite.id(), Registered::Native(Native { suite, reducer }))
                .is_some()
        {
            return Err("invalid or duplicate definition".into());
        }
    }
    Ok(map)
}
pub fn prepare(p: Profile, registry: &Registry) -> Result<Vec<Key>> {
    if p.schema_version != "memory-mcp-eval-profile/v2"
        || p.profile != "agent-memory"
        || !(1..=86400).contains(&p.time_budget_seconds)
        || p.suites.is_empty()
    {
        return Err("invalid profile, suite selection or budget (1..86400 seconds)".into());
    }
    let mut ids = BTreeSet::new();
    let mut keys = BTreeSet::new();
    for d in p.suites {
        let suite = registry
            .get(d.id.as_str())
            .ok_or("unknown suite")?
            .native()?
            .suite;
        let cases = suite.cases(d.config)?;
        if !ids.insert(d.id.clone()) || cases.is_empty() {
            return Err("duplicate or empty suite".into());
        }
        for (case, n) in cases {
            if case.trim().is_empty() || n == 0 || keys.len() + n as usize > 10000 {
                return Err("invalid case or trial count (1..10000 per run)".into());
            }
            for trial in 0..n {
                if !keys.insert(Key {
                    suite: d.id.clone(),
                    case: case.clone(),
                    trial,
                }) {
                    return Err("duplicate trial key".into());
                }
            }
        }
    }
    let mut seen = BTreeSet::new();
    for g in p.gates {
        if !ids.contains(&g.suite_id)
            || !registry[g.suite_id.as_str()]
                .native()?
                .suite
                .metrics()
                .iter()
                .any(|m| m.metric_name == g.metric)
            || !(0.0..=1.0).contains(&g.hard_floor)
            || !seen.insert((g.suite_id, g.metric))
        {
            return Err("invalid metric gate".into());
        }
    }
    Ok(keys.into_iter().collect())
}
mod mcp;
use mcp::{Server, Tool};
mod capture;
mod report;
use capture::{Event, Trial};
use eval_harness::{CaseStatus, EvalMode, MetricEvidence};
pub use report::{Partition, replay, run};
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn phase_rejects_escalation() {
        assert!(agent::authorize(&[Tool::Recall], &[Tool::Remember]).is_err());
    }
    #[test]
    fn phase_cannot_grant_itself_extra_tools() {
        assert!(agent::authorize(&[Tool::Recall], &[Tool::Recall, Tool::Retract]).is_err());
    }
}
#[cfg(test)]
mod registration_tests {
    use super::*;
    #[test]
    fn cannot_register_same_definition_twice() {
        let suite = &suites::lifecycle::Lifecycle as &dyn Suite;
        assert!(build_registry([(suite, suite.reducer()), (suite, suite.reducer())]).is_err());
    }
    #[test]
    fn reject_reducer_for_different_suite() {
        let reducer: Box<dyn SuiteReducer> = Box::new(eval_harness::CountReducer::new("other"));
        assert!(build_registry([(&suites::lifecycle::Lifecycle as &dyn Suite, reducer)]).is_err());
    }
}
