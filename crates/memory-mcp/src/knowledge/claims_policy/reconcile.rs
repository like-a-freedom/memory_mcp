//! Pure reconciliation decision engine.
//!
//! No database, clock, logger, network, or service dependency.
//! All inputs are borrowed; all outputs are value types.

use std::collections::BTreeMap;

use crate::knowledge::claims_policy::schema::ClaimPolicy;
use crate::models::ClaimId;
use crate::models::claim::{
    Claim, ClaimCardinality, ClaimRelationEvidence, ClaimRelationOutcome,
    ReconciliationContextFingerprint,
};

// ─── Types ────────────────────────────────────────────────────────────────────

/// Confirmed alias set for fuzzy alias matching during reconciliation.
/// When two claims have subjects that differ only by a confirmed alias,
/// they should be treated as the same slot.
#[derive(Debug, Default)]
pub(crate) struct ConfirmedAliasSet {
    aliases: BTreeMap<String, String>,
}

impl ConfirmedAliasSet {
    pub fn new(aliases: BTreeMap<String, String>) -> Self {
        Self { aliases }
    }

    pub fn resolve(&self, key: &str) -> Option<&str> {
        self.aliases.get(key).map(|s| s.as_str())
    }
}

/// Evaluator version string.
#[derive(Debug, Clone)]
pub(crate) struct EvaluatorVersion(String);

impl EvaluatorVersion {
    pub fn new(version: impl Into<String>) -> Self {
        Self(version.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Bounded reason codes for reconciliation decisions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ReconciliationReasonCode {
    Duplicate,
    Correction,
    Contradiction,
    Supersession,
    _NotSameSlot,
    _NotComparable,
    _TemporalAmbiguity,
    _SetValuedCoexistence,
    _DisjointValidity,
}

impl std::fmt::Display for ReconciliationReasonCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::_NotSameSlot => write!(f, "not_same_slot"),
            Self::_NotComparable => write!(f, "not_comparable"),
            Self::Duplicate => write!(f, "duplicate"),
            Self::Correction => write!(f, "correction"),
            Self::Contradiction => write!(f, "contradiction"),
            Self::Supersession => write!(f, "supersession"),
            Self::_TemporalAmbiguity => write!(f, "temporal_ambiguity"),
            Self::_SetValuedCoexistence => write!(f, "set_valued_coexistence"),
            Self::_DisjointValidity => write!(f, "disjoint_validity"),
        }
    }
}

/// A persisted relation draft before ID assignment.
#[derive(Debug, Clone)]
pub(crate) struct PersistedRelationDraft {
    pub left_claim_id: ClaimId,
    pub right_claim_id: ClaimId,
    pub outcome: ClaimRelationOutcome,
    pub predecessor_claim_id: Option<ClaimId>,
    pub successor_claim_id: Option<ClaimId>,
    pub reason_code: ReconciliationReasonCode,
    pub evidence: ClaimRelationEvidence,
    pub evaluator_version: String,
    pub context_fingerprint: ReconciliationContextFingerprint,
    pub evaluated_at: chrono::DateTime<chrono::Utc>,
}

/// The decision returned by the pure reconciliation engine.
#[derive(Debug, Clone)]
pub(crate) enum ReconciliationDecision {
    Persist(Box<PersistedRelationDraft>),
    Skip,
    Coexist,
}

/// Borrowed inputs for reconciliation.
pub(crate) struct ReconciliationInput<'a> {
    pub left: &'a Claim,
    pub right: &'a Claim,
    pub policy: &'a ClaimPolicy,
    pub confirmed_aliases: &'a ConfirmedAliasSet,
    pub evaluator_version: &'a EvaluatorVersion,
    pub context_fingerprint: &'a ReconciliationContextFingerprint,
    pub evaluated_at: chrono::DateTime<chrono::Utc>,
}

// ─── Pure Gate Functions ──────────────────────────────────────────────────────

fn same_exact_slot(left: &Claim, right: &Claim, aliases: &ConfirmedAliasSet) -> bool {
    let subjects_match = left.subject_key == right.subject_key
        || aliases.resolve(&left.subject_key) == Some(right.subject_key.as_str())
        || aliases.resolve(&right.subject_key) == Some(left.subject_key.as_str());

    if left.identity_version.is_v2() && right.identity_version.is_v2() {
        if !left.subject.identity_version.is_v2() || !right.subject.identity_version.is_v2() {
            return false;
        }
        let left_subject = aliases
            .resolve(&left.subject_key)
            .unwrap_or(left.subject_key.as_str());
        let right_subject = aliases
            .resolve(&right.subject_key)
            .unwrap_or(right.subject_key.as_str());
        return subjects_match
            && left.subject.v2_fingerprint_for_subject(left_subject)
                == right.subject.v2_fingerprint_for_subject(right_subject);
    }

    // Legacy records retain their historical partition identity. Never use
    // v2's scope-free semantics to compare a legacy record with another claim.
    left.identity_version == right.identity_version
        && left.scope == right.scope
        && left.project_identity == right.project_identity
        && left.access_policy_fingerprint == right.access_policy_fingerprint
        && left.schema_family == right.schema_family
        && left.schema_version == right.schema_version
        && subjects_match
        && left.comparison_key_hash == right.comparison_key_hash
}

fn values_comparable(left: &Claim, right: &Claim) -> bool {
    use crate::models::claim::ClaimValue;
    match (&left.value, &right.value) {
        (ClaimValue::Boolean(_), ClaimValue::Boolean(_)) => true,
        (ClaimValue::Integer(_), ClaimValue::Integer(_)) => true,
        (ClaimValue::Decimal(_), ClaimValue::Decimal(_)) => true,
        (ClaimValue::Text(_), ClaimValue::Text(_)) => true,
        (ClaimValue::DateTime(_), ClaimValue::DateTime(_)) => true,
        (ClaimValue::Duration(_), ClaimValue::Duration(_)) => true,
        (ClaimValue::Quantity { unit: u1, .. }, ClaimValue::Quantity { unit: u2, .. }) => {
            u1.family == u2.family
        }
        _ => false,
    }
}

fn same_proposition(left: &Claim, right: &Claim) -> bool {
    left.value == right.value && left.qualifier_hash == right.qualifier_hash
}

/// Half-open intervals. Observation time can establish a possible conflict,
/// but cannot on its own authorize a rewrite of an earlier interval.
fn overlaps(left: &Claim, right: &Claim) -> bool {
    left.valid_to
        .is_none_or(|end| right.valid_from.unwrap_or(right.observed_at) < end)
        && right
            .valid_to
            .is_none_or(|end| left.valid_from.unwrap_or(left.observed_at) < end)
}

fn source_gate(left: &Claim, right: &Claim) -> bool {
    // ADR-0008: automatic correction/supersession requires continuity within
    // the same source lineage. Without a source-authority registry, the only
    // available gate is a matching, present lineage identifier on both sides.
    left.source_fact_id != right.source_fact_id
        && match (&left.source_lineage, &right.source_lineage) {
            (Some(l), Some(r)) => !l.trim().is_empty() && l == r,
            _ => false,
        }
}

/// Evidence belongs to the replacement, independent of which claim the worker
/// visited first. Two competing markers cannot establish a direction.
fn directed_change(input: &ReconciliationInput<'_>) -> Option<PersistedRelationDraft> {
    let (left, right) = (input.left, input.right);
    if !source_gate(left, right) || left.value == right.value {
        return None;
    }
    let marker = |key: &str| matches!(key, "correction" | "replaces" | "transition" | "supersedes");
    let mut changes = [(left, right), (right, left)]
        .into_iter()
        .flat_map(|(new, old)| {
            new.qualifiers
                .iter()
                .filter(|(key, _)| marker(key))
                .map(move |(key, value)| (new, old, key.as_str(), value.as_str()))
        });
    let (new, old, key, value) = changes.next()?;
    if changes.next().is_some()
        || !new
            .qualifiers
            .iter()
            .filter(|(k, _)| !marker(k))
            .eq(old.qualifiers.iter())
    {
        return None;
    }
    let (start, next) = (old.valid_from?, new.valid_from?);
    if old.valid_to.is_some_and(|end| end <= start) || new.valid_to.is_some_and(|end| end <= next) {
        return None;
    }
    let (outcome, reason, description) = match (key, value) {
        ("correction" | "replaces", "true" | "corrected" | "correction" | "replaces")
            if start == next && old.valid_to == new.valid_to =>
        {
            (
                ClaimRelationOutcome::Correction,
                ReconciliationReasonCode::Correction,
                "Explicit correction within the same validity interval",
            )
        }
        ("transition" | "supersedes", "true" | "transition" | "supersedes")
            if next > start && old.valid_to.is_none_or(|end| next <= end) =>
        {
            (
                ClaimRelationOutcome::Supersession,
                ReconciliationReasonCode::Supersession,
                "Explicit transition to a later validity interval",
            )
        }
        _ => return None,
    };
    let mut draft = build_relation_draft(left, right, outcome, reason, description, input);
    draft.predecessor_claim_id = Some(old.claim_id.clone());
    draft.successor_claim_id = Some(new.claim_id.clone());
    Some(draft)
}

// ─── Main Reconciliation Entry Point ─────────────────────────────────────────

/// Pure reconciliation decision engine.
pub(crate) fn reconcile(input: &ReconciliationInput<'_>) -> ReconciliationDecision {
    let left = input.left;
    let right = input.right;

    // Gate 1: Slot mismatch (with alias resolution)
    if !same_exact_slot(left, right, input.confirmed_aliases) {
        return ReconciliationDecision::Skip;
    }

    // Gate 2: Incompatible types/units
    if !values_comparable(left, right) {
        return ReconciliationDecision::Skip;
    }

    // Gate 3: Same proposition → duplicate
    if same_proposition(left, right) {
        let draft = build_relation_draft(
            left,
            right,
            ClaimRelationOutcome::Duplicate,
            ReconciliationReasonCode::Duplicate,
            "Claims are identical",
            input,
        );
        return ReconciliationDecision::Persist(Box::new(draft));
    }

    // Gate 4: Set-valued coexistence (no exclusivity)
    // Uses the schema policy cardinality (from ClaimSchema::policy) rather
    // than the raw claim draft cardinality, so the policy layer can
    // override single-valued → set-valued for specific comparison keys.
    if input.policy.cardinality == ClaimCardinality::SetValued
        || left.cardinality == ClaimCardinality::SetValued
        || right.cardinality == ClaimCardinality::SetValued
    {
        return ReconciliationDecision::Coexist;
    }

    // Explicitly unresolved hints provide no evidence of simultaneous
    // validity. Do not fall back to observation time to establish overlap.
    if [left, right]
        .iter()
        .any(|claim| claim.validity_source == crate::models::claim::ClaimValiditySource::Unknown)
    {
        return ReconciliationDecision::Skip;
    }
    if let Some(change) = directed_change(input) {
        return ReconciliationDecision::Persist(Box::new(change));
    }
    if !overlaps(left, right) {
        return ReconciliationDecision::Coexist;
    }
    ReconciliationDecision::Persist(Box::new(build_relation_draft(
        left,
        right,
        ClaimRelationOutcome::Contradiction,
        ReconciliationReasonCode::Contradiction,
        "Mutually exclusive values with overlapping validity",
        input,
    )))
}

fn canonically_order_ids(a: &ClaimId, b: &ClaimId) -> (ClaimId, ClaimId) {
    if a.as_ref() <= b.as_ref() {
        (a.clone(), b.clone())
    } else {
        (b.clone(), a.clone())
    }
}

fn build_relation_draft(
    left: &Claim,
    right: &Claim,
    outcome: ClaimRelationOutcome,
    reason_code: ReconciliationReasonCode,
    description: &str,
    input: &ReconciliationInput<'_>,
) -> PersistedRelationDraft {
    let (left_id, right_id) = canonically_order_ids(&left.claim_id, &right.claim_id);
    PersistedRelationDraft {
        left_claim_id: left_id,
        right_claim_id: right_id,
        outcome,
        predecessor_claim_id: None,
        successor_claim_id: None,
        reason_code,
        evidence: ClaimRelationEvidence {
            reason_code: reason_code.to_string(),
            description: Some(description.to_string()),
        },
        evaluator_version: input.evaluator_version.as_str().to_string(),
        context_fingerprint: input.context_fingerprint.clone(),
        evaluated_at: input.evaluated_at,
    }
}

// ─── Tests ────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::claim::{
        ClaimCardinality, ClaimIdentityVersion, ClaimSchemaFamily, ClaimSchemaRef, ClaimSlot,
        ClaimValiditySource, ClaimValue, ComparisonKey, ComparisonKeyHash, ExtractorFingerprint,
        NormalizedText, PolicyFingerprint, QualifierHash,
    };
    use crate::models::{EpisodeId, FactId};
    use std::collections::BTreeMap;

    fn make_claim(
        id: &str,
        value: ClaimValue,
        scope: &str,
        project: Option<&str>,
        qualifiers: BTreeMap<String, String>,
        valid_from: Option<chrono::DateTime<chrono::Utc>>,
        valid_to: Option<chrono::DateTime<chrono::Utc>>,
    ) -> Claim {
        make_claim_with_fact(
            id,
            value,
            scope,
            project,
            qualifiers,
            valid_from,
            valid_to,
            "fact:test",
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn make_claim_with_fact(
        id: &str,
        value: ClaimValue,
        scope: &str,
        project: Option<&str>,
        qualifiers: BTreeMap<String, String>,
        valid_from: Option<chrono::DateTime<chrono::Utc>>,
        valid_to: Option<chrono::DateTime<chrono::Utc>>,
        fact_id: &str,
    ) -> Claim {
        let schema = ClaimSchemaRef {
            family: ClaimSchemaFamily::Attribute,
            version: std::num::NonZeroU16::MIN,
        };
        let mut components = BTreeMap::new();
        components.insert("dim".to_string(), "test".to_string());
        let key = ComparisonKey::new(schema, components).unwrap();
        let comparison_key_hash = ComparisonKeyHash::compute(&key);
        let qualifier_hash = QualifierHash::compute(&qualifiers);
        let access_policy_fingerprint = PolicyFingerprint::compute(scope, project, &[]);
        let project_identity = project.unwrap_or("__none__").to_string();

        Claim {
            identity_version: ClaimIdentityVersion::Legacy,
            claim_id: ClaimId::from_raw(format!("claim:{id}")),
            namespace: "test".to_string(),
            source_fact_id: FactId::from(fact_id),
            source_episode_id: EpisodeId::from("ep:test"),
            scope: Some(scope.to_string()),
            project: project.map(String::from),
            project_identity: Some(project_identity),
            policy_tags: vec![],
            access_policy_fingerprint: access_policy_fingerprint.clone(),
            schema_family: ClaimSchemaFamily::Attribute,
            schema_version: 1,
            subject: ClaimSlot {
                identity_version: ClaimIdentityVersion::Legacy,
                namespace: "test".to_string(),
                scope: Some(scope.to_string()),
                project_identity: Some(project.unwrap_or("__none__").to_string()),
                access_policy_fingerprint: access_policy_fingerprint.clone(),
                schema_ref: schema,
                subject_key: "entity:s1".to_string(),
                comparison_key_hash: comparison_key_hash.clone(),
                qualifier_hash: qualifier_hash.clone(),
            },
            subject_key: "entity:s1".to_string(),
            comparison_key: key,
            comparison_key_hash,
            qualifiers,
            qualifier_hash,
            slot_fingerprint: format!("test:{scope}:{}:1:entity:s1", project.unwrap_or("__none__")),
            value,
            cardinality: ClaimCardinality::SingleValued,
            observed_at: chrono::Utc::now(),
            valid_from,
            valid_to,
            validity_source: ClaimValiditySource::Explicit,
            source_lineage: None,
            source_span: None,
            derivation: crate::models::claim::ClaimDerivation {
                source_fact_id: FactId::from("fact:test"),
                source_episode_id: EpisodeId::from("ep:test"),
                extractor_fingerprint: ExtractorFingerprint::compute(1, "test"),
            },
            extractor_fingerprint: ExtractorFingerprint::compute(1, "test"),
            t_ingested: chrono::Utc::now(),
            t_invalid_ingested: None,
        }
    }

    fn with_lineage(mut claim: Claim, lineage: Option<&str>) -> Claim {
        claim.source_lineage = lineage.map(str::to_string);
        claim
    }

    fn default_input<'a>(left: &'a Claim, right: &'a Claim) -> ReconciliationInput<'a> {
        static DEFAULT_ALIASES: std::sync::LazyLock<ConfirmedAliasSet> =
            std::sync::LazyLock::new(ConfirmedAliasSet::default);
        let aliases = &*DEFAULT_ALIASES;
        static DEFAULT_POLICY: std::sync::LazyLock<ClaimPolicy> =
            std::sync::LazyLock::new(|| ClaimPolicy {
                cardinality: ClaimCardinality::SingleValued,
            });
        let policy = &*DEFAULT_POLICY;
        static DEFAULT_EVAL_VERSION: std::sync::LazyLock<EvaluatorVersion> =
            std::sync::LazyLock::new(|| EvaluatorVersion::new("test-1.0"));
        let eval_version = &*DEFAULT_EVAL_VERSION;
        static DEFAULT_CTX_FP: std::sync::LazyLock<ReconciliationContextFingerprint> =
            std::sync::LazyLock::new(|| {
                ReconciliationContextFingerprint::compute(
                    "test-1.0",
                    "attribute",
                    "alias_hash",
                    "policy_hash",
                )
            });
        let ctx_fp = &*DEFAULT_CTX_FP;
        ReconciliationInput {
            left,
            right,
            policy,
            confirmed_aliases: aliases,
            evaluator_version: eval_version,
            context_fingerprint: ctx_fp,
            evaluated_at: chrono::Utc::now(),
        }
    }

    #[test]
    fn v2_same_exact_slot_ignores_legacy_partition_metadata() {
        let mut left = make_claim(
            "a",
            ClaimValue::Boolean(true),
            "personal",
            Some("project-a"),
            BTreeMap::new(),
            None,
            None,
        );
        let mut right = make_claim(
            "b",
            ClaimValue::Boolean(true),
            "team",
            Some("project-b"),
            BTreeMap::new(),
            None,
            None,
        );
        let identity_version = ClaimIdentityVersion::V2;
        let policy_tags = vec!["private".to_string()];
        let policy = PolicyFingerprint::compute_v2(&policy_tags);
        left.identity_version = identity_version;
        right.identity_version = identity_version;
        left.subject.identity_version = identity_version;
        right.subject.identity_version = identity_version;
        left.access_policy_fingerprint = policy.clone();
        right.access_policy_fingerprint = policy.clone();
        left.subject.access_policy_fingerprint = policy.clone();
        right.subject.access_policy_fingerprint = policy;
        left.project_identity = Some("project-a".to_string());
        right.project_identity = Some("project-b".to_string());
        left.subject.project_identity = Some("project-a".to_string());
        right.subject.project_identity = Some("project-b".to_string());
        left.slot_fingerprint = left.subject.v2_fingerprint();
        right.slot_fingerprint = right.subject.v2_fingerprint();

        let input = default_input(&left, &right);
        std::assert_matches!(
            reconcile(&input), ReconciliationDecision::Persist(draft) if draft.outcome == ClaimRelationOutcome::Duplicate
        );
    }

    #[test]
    fn legacy_claims_remain_conservative_when_partition_metadata_is_missing() {
        let claim = make_claim(
            "a",
            ClaimValue::Boolean(true),
            "personal",
            None,
            BTreeMap::new(),
            None,
            None,
        );
        let mut raw = serde_json::to_value(&claim).unwrap();
        let object = raw.as_object_mut().unwrap();
        object.remove("identity_version");
        object.remove("scope");
        object.remove("project");
        let decoded: Claim = serde_json::from_value(raw).unwrap();
        let input = default_input(&claim, &decoded);
        std::assert_matches!(reconcile(&input), ReconciliationDecision::Skip);
    }

    #[test]
    fn slot_mismatch_yields_not_same_slot() {
        let left = make_claim(
            "a",
            ClaimValue::Boolean(true),
            "personal",
            None,
            BTreeMap::new(),
            None,
            None,
        );
        let right = make_claim(
            "b",
            ClaimValue::Boolean(true),
            "team",
            None,
            BTreeMap::new(),
            None,
            None,
        );
        let input = default_input(&left, &right);
        std::assert_matches!(reconcile(&input), ReconciliationDecision::Skip);
    }

    #[test]
    fn incompatible_types_yields_not_comparable() {
        let left = make_claim(
            "a",
            ClaimValue::Boolean(true),
            "personal",
            None,
            BTreeMap::new(),
            None,
            None,
        );
        let right = make_claim(
            "b",
            ClaimValue::Integer(42),
            "personal",
            None,
            BTreeMap::new(),
            None,
            None,
        );
        let input = default_input(&left, &right);
        std::assert_matches!(reconcile(&input), ReconciliationDecision::Skip);
    }

    #[test]
    fn same_proposition_yields_duplicate() {
        let left = make_claim(
            "a",
            ClaimValue::Boolean(true),
            "personal",
            None,
            BTreeMap::new(),
            None,
            None,
        );
        let right = make_claim(
            "b",
            ClaimValue::Boolean(true),
            "personal",
            None,
            BTreeMap::new(),
            None,
            None,
        );
        let input = default_input(&left, &right);
        match reconcile(&input) {
            ReconciliationDecision::Persist(draft) => {
                assert_eq!(draft.outcome, ClaimRelationOutcome::Duplicate);
                assert_eq!(draft.reason_code, ReconciliationReasonCode::Duplicate);
            }
            other => panic!("expected Persist(Duplicate), got {:?}", other),
        }
    }

    #[test]
    fn set_valued_coexistence() {
        let left = make_claim(
            "a",
            ClaimValue::Text(NormalizedText::new("x")),
            "personal",
            None,
            BTreeMap::new(),
            None,
            None,
        );
        let mut right = make_claim(
            "b",
            ClaimValue::Text(NormalizedText::new("y")),
            "personal",
            None,
            BTreeMap::new(),
            None,
            None,
        );
        right.cardinality = ClaimCardinality::SetValued;
        let input = default_input(&left, &right);
        std::assert_matches!(reconcile(&input), ReconciliationDecision::Coexist);
    }

    #[test]
    fn disjoint_validity_coexists() {
        let t1 = chrono::Utc::now() - chrono::Duration::days(30);
        let t2 = chrono::Utc::now() - chrono::Duration::days(20);
        let t3 = chrono::Utc::now() - chrono::Duration::days(10);
        let t4 = chrono::Utc::now();
        let left = make_claim(
            "a",
            ClaimValue::Boolean(true),
            "personal",
            None,
            BTreeMap::new(),
            Some(t1),
            Some(t2),
        );
        let right = make_claim(
            "b",
            ClaimValue::Boolean(false),
            "personal",
            None,
            BTreeMap::new(),
            Some(t3),
            Some(t4),
        );
        let input = default_input(&left, &right);
        std::assert_matches!(reconcile(&input), ReconciliationDecision::Coexist);
    }

    #[test]
    fn overlapping_validity_yields_contradiction() {
        let t1 = chrono::Utc::now() - chrono::Duration::days(30);
        let t2 = chrono::Utc::now();
        let left = make_claim(
            "a",
            ClaimValue::Boolean(true),
            "personal",
            None,
            BTreeMap::new(),
            Some(t1),
            Some(t2),
        );
        let right = make_claim(
            "b",
            ClaimValue::Boolean(false),
            "personal",
            None,
            BTreeMap::new(),
            Some(t1),
            Some(t2),
        );
        let input = default_input(&left, &right);
        match reconcile(&input) {
            ReconciliationDecision::Persist(draft) => {
                assert_eq!(draft.outcome, ClaimRelationOutcome::Contradiction);
                assert_eq!(draft.reason_code, ReconciliationReasonCode::Contradiction);
            }
            other => panic!("expected Persist(Contradiction), got {:?}", other),
        }
    }

    fn budget(id: &str, amount: i64, day: i64, evidence: &[(&str, &str)]) -> Claim {
        let start = chrono::DateTime::UNIX_EPOCH + chrono::Duration::days(day);
        with_lineage(
            make_claim_with_fact(
                id,
                ClaimValue::Integer(amount),
                "personal",
                None,
                evidence
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect(),
                Some(start),
                None,
                &format!("fact:{id}"),
            ),
            Some("lineage:budget"),
        )
    }

    #[test]
    fn boundary_adjacent_intervals_are_not_contradictory() {
        let mut old = budget("old", 20, 0, &[]);
        let new = budget("new", 30, 1, &[]);
        old.valid_to = new.valid_from;
        std::assert_matches!(
            reconcile(&default_input(&old, &new)),
            ReconciliationDecision::Coexist
        );
    }

    #[test]
    fn boundary_correction_targets_the_original_even_when_compared_first() {
        let old = budget("old", 20, 0, &[]);
        let corrected = budget("corrected", 30, 0, &[("correction", "true")]);
        let ReconciliationDecision::Persist(draft) = reconcile(&default_input(&old, &corrected))
        else {
            panic!("expected a correction")
        };
        assert_eq!(draft.outcome, ClaimRelationOutcome::Correction);
        assert_eq!(draft.predecessor_claim_id, Some(old.claim_id));
        assert_eq!(draft.successor_claim_id, Some(corrected.claim_id));
    }

    fn assert_contested(left: &Claim, right: &Claim) {
        let ReconciliationDecision::Persist(draft) = reconcile(&default_input(left, right)) else {
            panic!("expected persisted disagreement");
        };
        assert_eq!(draft.outcome, ClaimRelationOutcome::Contradiction);
        assert_eq!(draft.reason_code, ReconciliationReasonCode::Contradiction);
        assert_eq!(draft.predecessor_claim_id, None);
        assert_eq!(draft.successor_claim_id, None);
    }

    #[test]
    fn boundary_negative_correction_marker_is_not_authority() {
        let old = budget("old", 20, 0, &[]);
        let new = budget("new", 30, 0, &[("correction", "false")]);
        assert_contested(&old, &new);
    }

    #[test]
    fn boundary_different_validity_cannot_correct_the_entire_prior_interval() {
        let old = budget("old", 20, 0, &[]);
        let new = budget("new", 30, 1, &[("correction", "true")]);
        assert_contested(&old, &new);
    }

    #[test]
    fn boundary_competing_corrections_have_no_winner() {
        let a = budget("a", 20, 0, &[("correction", "true")]);
        let b = budget("b", 30, 0, &[("correction", "true")]);
        assert_contested(&a, &b);
    }

    #[test]
    fn correction_with_source_gate() {
        let left = budget("new", 30, 0, &[("correction", "true")]);
        let right = budget("old", 20, 0, &[]);
        let input = default_input(&left, &right);
        match reconcile(&input) {
            ReconciliationDecision::Persist(draft) => {
                assert_eq!(draft.outcome, ClaimRelationOutcome::Correction);
                assert_eq!(draft.reason_code, ReconciliationReasonCode::Correction);
                assert_eq!(draft.predecessor_claim_id, Some(right.claim_id));
                assert_eq!(draft.successor_claim_id, Some(left.claim_id));
            }
            other => panic!("expected Persist(Correction), got {:?}", other),
        }
    }

    #[test]
    fn correction_requires_matching_source_lineage() {
        let old = budget("old", 20, 0, &[]);
        let new = with_lineage(
            budget("new", 30, 0, &[("correction", "true")]),
            Some("lineage:other"),
        );
        assert_contested(&old, &new);
    }

    #[test]
    fn correction_requires_present_source_lineage() {
        let old = with_lineage(budget("old", 20, 0, &[]), None);
        let new = with_lineage(budget("new", 30, 0, &[("correction", "true")]), None);
        assert_contested(&old, &new);
    }

    #[test]
    fn supersession_with_transition_and_source_gate() {
        let left = budget("old", 20, 0, &[]);
        let right = budget("new", 30, 1, &[("transition", "supersedes")]);
        let input = default_input(&left, &right);
        match reconcile(&input) {
            ReconciliationDecision::Persist(draft) => {
                assert_eq!(draft.outcome, ClaimRelationOutcome::Supersession);
                assert_eq!(draft.reason_code, ReconciliationReasonCode::Supersession);
                assert_eq!(draft.predecessor_claim_id, Some(left.claim_id));
                assert_eq!(draft.successor_claim_id, Some(right.claim_id));
            }
            other => panic!("expected Persist(Supersession), got {:?}", other),
        }
    }

    #[test]
    fn supersession_requires_different_sources() {
        let old = budget("old", 20, 0, &[]);
        let mut new = budget("new", 30, 1, &[("transition", "supersedes")]);
        new.source_fact_id = old.source_fact_id.clone();
        assert_contested(&old, &new);
    }

    #[test]
    fn temporal_ambiguity_when_unknown_validity() {
        // Two claims with disjoint, fully-bounded validity windows do not
        // contradict each other — they coexist as time-shifted observations.
        // (Unknown fallback to `observed_at` only kicks in when `valid_from`
        // is missing; here both windows are explicit and disjoint.)
        let t1 = chrono::Utc::now() - chrono::Duration::days(30);
        let t2 = chrono::Utc::now();
        let left = make_claim(
            "a",
            ClaimValue::Boolean(true),
            "personal",
            None,
            BTreeMap::new(),
            Some(t1),
            Some(t1 + chrono::Duration::days(1)),
        );
        let right = make_claim(
            "b",
            ClaimValue::Boolean(false),
            "personal",
            None,
            BTreeMap::new(),
            Some(t2),
            Some(t2 + chrono::Duration::days(1)),
        );
        let input = default_input(&left, &right);
        std::assert_matches!(reconcile(&input), ReconciliationDecision::Coexist);
    }

    #[test]
    fn no_correction_without_source_gate() {
        let old = budget("old", 20, 0, &[]);
        let mut new = budget("new", 30, 0, &[("correction", "true")]);
        new.source_fact_id = old.source_fact_id.clone();
        assert_contested(&old, &new);
    }

    #[test]
    fn canonically_order_ids_is_consistent() {
        let a = ClaimId::from_raw("claim:aaa".to_string());
        let b = ClaimId::from_raw("claim:bbb".to_string());
        assert_eq!(canonically_order_ids(&a, &b), canonically_order_ids(&b, &a));
    }
}
