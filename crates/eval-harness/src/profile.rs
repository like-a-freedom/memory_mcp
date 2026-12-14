use std::path::Path;

use serde::Deserialize;

use crate::domain::EvalProfile;
use crate::error::EvalError;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProfileManifest {
    pub schema_version: String,
    pub profile: EvalProfile,
    pub time_budget_seconds: u64,
    pub suites: Vec<SuiteDecl>,
    pub gates: Vec<GateDecl>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SuiteDecl {
    pub id: String,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub corpus_root: Option<String>,
    /// Optional claim rollout stage for the memory-decision integration suite.
    /// `default` omits the override and exercises the product's own default.
    #[serde(default)]
    pub claim_rollout_stage: Option<String>,
    #[serde(default)]
    pub expected_coverage: Option<ExpectedCoverage>,
    /// Select memory-decision probes; empty means the complete corpus.
    #[serde(default)]
    pub case_ids: Vec<String>,
    /// Full rollout diagnostics; omitted preserves the existing gate until its replacement is reviewed.
    #[serde(default)]
    pub diagnostics: Option<bool>,
}

#[cfg(any(feature = "legacy", test))]
impl SuiteDecl {
    /// Returns the selected claim rollout stage, using the product's default
    /// when a memory-decision suite does not declare an override.
    pub(crate) fn effective_memory_decision_claim_rollout_stage(&self) -> &str {
        self.claim_rollout_stage.as_deref().unwrap_or("default")
    }
}

#[cfg(test)]
mod claim_stage_tests {
    use super::ProfileManifest;

    #[test]
    fn memory_decision_execution_options_are_rejected_for_another_suite() {
        assert!(ProfileManifest::parse(r#"{
            "schema_version":"memory-mcp-eval-profile/v1", "profile":"nightly", "time_budget_seconds":60,
            "suites":[{"id":"retrieval-quality","case_ids":["ordinary"],"diagnostics":false}],"gates":[]
        }"#).is_err());
    }

    #[test]
    fn omitted_memory_decision_stage_means_the_product_default() {
        let manifest = ProfileManifest::parse(
            r#"{
                "schema_version":"memory-mcp-eval-profile/v1",
                "profile":"nightly",
                "time_budget_seconds":60,
                "suites":[{"id":"memory-decisions"}],
                "gates":[]
            }"#,
        )
        .expect("valid profile");

        assert_eq!(
            manifest.suites[0].effective_memory_decision_claim_rollout_stage(),
            "default"
        );
    }

    #[test]
    fn explicit_shadow_stage_remains_available_as_a_control() {
        let manifest = ProfileManifest::parse(
            r#"{
                "schema_version":"memory-mcp-eval-profile/v1",
                "profile":"nightly",
                "time_budget_seconds":60,
                "suites":[{"id":"memory-decisions","claim_rollout_stage":"shadow"}],
                "gates":[]
            }"#,
        )
        .expect("valid profile");

        assert_eq!(
            manifest.suites[0].effective_memory_decision_claim_rollout_stage(),
            "shadow"
        );
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExpectedCoverage {
    pub exact_cases: usize,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GateDecl {
    pub target: GateTarget,
    pub hard_floor: Option<f64>,
    pub regression_budget: Option<f64>,
    #[serde(default)]
    pub baseline_required: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GateTarget {
    pub suite_id: String,
    pub metric: String,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub split: Option<String>,
    #[serde(default)]
    pub label_trust: Option<Vec<String>>,
}

impl ProfileManifest {
    pub fn parse(raw: &str) -> Result<Self, EvalError> {
        let manifest: ProfileManifest =
            serde_json::from_str(raw).map_err(|e| EvalError::InvalidConfig(e.to_string()))?;
        manifest.validate()?;
        Ok(manifest)
    }

    pub fn load(path: &Path) -> Result<Self, EvalError> {
        let raw = std::fs::read_to_string(path).map_err(|source| EvalError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        Self::parse(&raw)
    }

    fn validate(&self) -> Result<(), EvalError> {
        if self.schema_version != "memory-mcp-eval-profile/v1" {
            return Err(EvalError::InvalidConfig(format!(
                "unsupported profile schema version: {}",
                self.schema_version
            )));
        }
        if self.suites.is_empty() {
            return Err(EvalError::InvalidConfig(
                "profile must declare at least one suite".into(),
            ));
        }
        if self.time_budget_seconds == 0 {
            return Err(EvalError::InvalidConfig(
                "time budget must be positive".into(),
            ));
        }

        let mut seen_ids = std::collections::HashSet::new();
        for suite in &self.suites {
            if suite.id != "memory-decisions"
                && (!suite.case_ids.is_empty() || suite.diagnostics.is_some())
            {
                return Err(EvalError::InvalidConfig(
                    "case_ids and diagnostics are supported only by memory-decisions".into(),
                ));
            }
            if !seen_ids.insert(suite.id.as_str()) {
                return Err(EvalError::InvalidConfig(format!(
                    "duplicate suite ID: {}",
                    suite.id
                )));
            }
            if suite.expected_coverage.is_none() && self.profile != EvalProfile::Nightly {
                return Err(EvalError::InvalidConfig(format!(
                    "suite {} must declare expected_coverage for non-nightly profiles",
                    suite.id
                )));
            }
            if let Some(stage) = &suite.claim_rollout_stage
                && (suite.id != "memory-decisions"
                    || !matches!(stage.as_str(), "default" | "shadow"))
            {
                return Err(EvalError::InvalidConfig(format!(
                    "unsupported claim_rollout_stage `{stage}` for suite {}",
                    suite.id
                )));
            }
        }

        for gate in &self.gates {
            if gate.target.metric.is_empty() {
                return Err(EvalError::InvalidConfig(
                    "gate metric must not be empty".into(),
                ));
            }
            if gate.target.suite_id.is_empty() {
                return Err(EvalError::InvalidConfig(
                    "gate suite_id must not be empty".into(),
                ));
            }
            if !seen_ids.contains(gate.target.suite_id.as_str()) {
                return Err(EvalError::InvalidConfig(format!(
                    "gate references undeclared suite: {}",
                    gate.target.suite_id
                )));
            }
            if gate.target.mode.is_some()
                || gate.target.split.is_some()
                || gate.target.label_trust.is_some()
            {
                return Err(EvalError::InvalidConfig(format!(
                    "gate target selectors are unsupported for suite {}",
                    gate.target.suite_id
                )));
            }
            if gate.hard_floor.is_none() && gate.regression_budget.is_none() {
                return Err(EvalError::InvalidConfig(format!(
                    "gate for {} must declare at least one of hard_floor or regression_budget",
                    gate.target.metric
                )));
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_pr_profile_json() -> &'static str {
        r#"{
            "schema_version": "memory-mcp-eval-profile/v1",
            "profile": "pr",
            "time_budget_seconds": 600,
            "suites": [
                {
                    "id": "local-retrieval",
                    "expected_coverage": { "exact_cases": 50 }
                }
            ],
            "gates": [
                { "target": { "suite_id": "local-retrieval", "metric": "recall_at_5" }, "hard_floor": 0.90 }
            ]
        }"#
    }

    #[test]
    fn pr_profile_rejects_missing_expected_coverage() {
        let raw = r#"{"schema_version":"memory-mcp-eval-profile/v1","profile":"pr",
            "time_budget_seconds":600,"suites":[{"id":"s1"}],"gates":[]}"#;
        assert!(ProfileManifest::parse(raw).is_err());
    }

    #[test]
    fn pr_profile_rejects_empty_suites() {
        let raw = r#"{"schema_version":"memory-mcp-eval-profile/v1","profile":"pr",
            "time_budget_seconds":600,"suites":[],"gates":[]}"#;
        assert!(ProfileManifest::parse(raw).is_err());
    }

    #[test]
    fn pr_profile_rejects_zero_budget() {
        let raw = r#"{"schema_version":"memory-mcp-eval-profile/v1","profile":"pr",
            "time_budget_seconds":0,"suites":[{"id":"s1","expected_coverage":{"exact_cases":1}}],"gates":[]}"#;
        assert!(ProfileManifest::parse(raw).is_err());
    }

    #[test]
    fn pr_profile_rejects_duplicate_suite_ids() {
        let raw = r#"{"schema_version":"memory-mcp-eval-profile/v1","profile":"pr",
            "time_budget_seconds":600,"suites":[
                {"id":"s1","expected_coverage":{"exact_cases":1}},
                {"id":"s1","expected_coverage":{"exact_cases":1}}
            ],"gates":[]}"#;
        assert!(ProfileManifest::parse(raw).is_err());
    }

    #[test]
    fn pr_profile_rejects_unknown_fields() {
        let raw = r#"{"schema_version":"memory-mcp-eval-profile/v1","profile":"pr",
            "time_budget_seconds":600,"suites":[{"id":"s1","expected_coverage":{"exact_cases":1}}],
            "gates":[],"unexpected":1}"#;
        assert!(ProfileManifest::parse(raw).is_err());
    }

    #[test]
    fn pr_profile_rejects_wrong_schema_version() {
        let raw = r#"{"schema_version":"wrong","profile":"pr",
            "time_budget_seconds":600,"suites":[{"id":"s1","expected_coverage":{"exact_cases":1}}],"gates":[]}"#;
        assert!(ProfileManifest::parse(raw).is_err());
    }

    #[test]
    fn gate_requires_floor_or_budget() {
        let raw = r#"{"schema_version":"memory-mcp-eval-profile/v1","profile":"pr",
            "time_budget_seconds":600,
            "suites":[{"id":"s1","expected_coverage":{"exact_cases":1}}],
            "gates":[{"target":{"suite_id":"s1","metric":"recall"}}]}"#;
        assert!(ProfileManifest::parse(raw).is_err());
    }

    #[test]
    fn external_profiles_pin_distinct_corpus_roots_and_coverage() {
        let profiles = [
            (
                include_str!("../../../evals/profiles/external_longmemeval.json"),
                500,
            ),
            (
                include_str!("../../../evals/profiles/external_locomo.json"),
                1986,
            ),
            (
                include_str!("../../../evals/profiles/external_personamem.json"),
                589,
            ),
            (
                include_str!("../../../evals/profiles/external_prefeval.json"),
                52,
            ),
        ];
        for (raw, expected_cases) in profiles {
            let manifest = ProfileManifest::parse(raw).unwrap();
            assert_eq!(manifest.suites.len(), 1);
            assert_eq!(manifest.suites[0].id, "external-retrieval");
            assert_eq!(
                manifest.suites[0]
                    .expected_coverage
                    .as_ref()
                    .unwrap()
                    .exact_cases,
                expected_cases
            );
            assert!(manifest.suites[0].corpus_root.is_some());
        }
    }

    #[test]
    fn gate_rejects_undeclared_suite() {
        let raw = r#"{"schema_version":"memory-mcp-eval-profile/v1","profile":"pr",
            "time_budget_seconds":600,
            "suites":[{"id":"s1","expected_coverage":{"exact_cases":1}}],
            "gates":[{"target":{"suite_id":"missing","metric":"recall"},"hard_floor":0.9}]}"#;
        assert!(ProfileManifest::parse(raw).is_err());
    }

    #[test]
    fn gate_rejects_unsupported_target_selectors() {
        let raw = r#"{"schema_version":"memory-mcp-eval-profile/v1","profile":"pr",
            "time_budget_seconds":600,
            "suites":[{"id":"s1","expected_coverage":{"exact_cases":1}}],
            "gates":[{"target":{"suite_id":"s1","metric":"recall","mode":"test"},"hard_floor":0.9}]}"#;
        assert!(ProfileManifest::parse(raw).is_err());
    }

    #[test]
    fn baseline_required_gate_is_explicitly_supported() {
        let raw = r#"{"schema_version":"memory-mcp-eval-profile/v1","profile":"pr",
            "time_budget_seconds":600,
            "suites":[{"id":"s1","expected_coverage":{"exact_cases":1}}],
            "gates":[{"target":{"suite_id":"s1","metric":"recall"},"hard_floor":0.9,"baseline_required":true}]}"#;
        let manifest = ProfileManifest::parse(raw).expect("valid baseline policy");
        assert!(manifest.gates[0].baseline_required);
    }

    #[test]
    fn valid_profile_parses() {
        let manifest = ProfileManifest::parse(valid_pr_profile_json()).unwrap();
        assert_eq!(manifest.time_budget_seconds, 600);
        assert_eq!(manifest.suites.len(), 1);
        assert_eq!(manifest.gates.len(), 1);
    }

    #[test]
    fn nightly_profile_allows_missing_coverage() {
        let raw = r#"{"schema_version":"memory-mcp-eval-profile/v1","profile":"nightly",
            "time_budget_seconds":3600,"suites":[{"id":"e2e"}],"gates":[]}"#;
        assert!(ProfileManifest::parse(raw).is_ok());
    }

    #[test]
    fn memory_decisions_profile_can_select_the_product_default_rollout() {
        let raw = r#"{"schema_version":"memory-mcp-eval-profile/v1","profile":"nightly",
            "time_budget_seconds":600,"suites":[{"id":"memory-decisions",
            "claim_rollout_stage":"default","expected_coverage":{"exact_cases":8}}],"gates":[]}"#;

        let manifest = ProfileManifest::parse(raw).expect("registered default rollout profile");

        assert_eq!(
            manifest.suites[0].claim_rollout_stage.as_deref(),
            Some("default")
        );
    }

    #[test]
    fn frozen_v4_candidate_profile_pins_its_historical_shadow_stage() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../evals/profiles/memory_decisions_v4.json");
        let manifest = ProfileManifest::load(&path).expect("frozen v4 profile must load");

        assert_eq!(
            manifest.suites[0].effective_memory_decision_claim_rollout_stage(),
            "shadow"
        );
    }

    #[test]
    fn unsupported_memory_decision_primary_stages_are_rejected() {
        let raw = r#"{"schema_version":"memory-mcp-eval-profile/v1","profile":"nightly",
            "time_budget_seconds":600,"suites":[{"id":"memory-decisions",
            "claim_rollout_stage":"evidence","expected_coverage":{"exact_cases":8}}],"gates":[]}"#;

        assert!(ProfileManifest::parse(raw).is_err());
    }

    #[test]
    fn loads_real_pr_profile() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../evals/profiles/pr.json");
        if path.exists() {
            let manifest = ProfileManifest::load(&path).unwrap();
            assert_eq!(manifest.time_budget_seconds, 600);
            assert!(!manifest.suites.is_empty());
        }
    }

    #[test]
    fn ner_quality_profile_loads_with_expected_suites() {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../evals/profiles/ner_quality.json");
        let manifest = ProfileManifest::load(&path).expect("ner_quality profile must load");
        assert_eq!(manifest.profile, EvalProfile::NerQuality);
        assert_eq!(manifest.time_budget_seconds, 1800);
        assert_eq!(manifest.suites.len(), 5);
        let ids: Vec<_> = manifest.suites.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "ner-quality-anno",
                "ner-quality-regex",
                "ner-quality-anno-onnx",
                "ner-quality-gliner",
                "ner-quality-vago",
            ]
        );
    }

    #[test]
    fn retrieval_quality_is_a_hard_gate_in_pr_release_and_nightly() {
        let pr = ProfileManifest::parse(include_str!("../../../evals/profiles/pr.json"))
            .expect("PR profile must load");
        let release = ProfileManifest::parse(include_str!("../../../evals/profiles/release.json"))
            .expect("release profile must load");
        let nightly = ProfileManifest::parse(include_str!("../../../evals/profiles/nightly.json"))
            .expect("nightly profile must load");
        let retrieval_quality = ProfileManifest::parse(include_str!(
            "../../../evals/profiles/retrieval_quality.json"
        ))
        .expect("retrieval-quality profile must load");

        assert_retrieval_quality_hard_gate_contract(&pr);
        assert_retrieval_quality_hard_gate_contract(&release);
        assert_retrieval_quality_hard_gate_contract(&nightly);
        assert_eq!(retrieval_quality.profile, EvalProfile::Nightly);
        assert_eq!(retrieval_quality.time_budget_seconds, 3600);
        assert_eq!(retrieval_quality.suites.len(), 1);
        assert_eq!(retrieval_quality.suites[0].id, "retrieval-quality");
        assert_eq!(retrieval_quality.gates.len(), 6);
    }

    fn assert_retrieval_quality_hard_gate_contract(profile: &ProfileManifest) {
        let suite = profile
            .suites
            .iter()
            .find(|suite| suite.id == "retrieval-quality")
            .expect("profile must run the native retrieval-quality suite");
        assert_eq!(
            suite
                .expected_coverage
                .as_ref()
                .expect("retrieval-quality coverage must be exact")
                .exact_cases,
            37
        );
        assert_eq!(
            profile
                .gates
                .iter()
                .filter(|gate| gate.target.suite_id == "retrieval-quality")
                .count(),
            6
        );
        assert_retrieval_quality_gate(profile, "precision_macro");
        assert_retrieval_quality_gate(profile, "required_group_recall");
        assert_retrieval_quality_gate(profile, "unknown_abstention_rate");
        assert_retrieval_quality_gate(profile, "answerable_non_abstention_rate");
        assert_retrieval_quality_gate(profile, "duplicate_free_rate");
        assert_retrieval_quality_gate(profile, "prohibited_free_rate");
    }

    fn assert_retrieval_quality_gate(profile: &ProfileManifest, metric: &str) {
        let gate = profile
            .gates
            .iter()
            .find(|gate| {
                gate.target.suite_id == "retrieval-quality" && gate.target.metric == metric
            })
            .unwrap_or_else(|| panic!("retrieval-quality gate is missing {metric}"));
        assert_eq!(gate.hard_floor, Some(1.0), "wrong floor for {metric}");
    }
}
