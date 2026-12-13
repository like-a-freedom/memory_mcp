//! Knowledge read policy. Inputs are already authorized, snapshot-visible,
//! non-withdrawn assertions. Neither trust nor acquisition is a wire field.

use crate::models::{
    ClaimId, TrustClass,
    claim::{Claim, ClaimCardinality, ClaimValiditySource, ClaimValue},
};
use chrono::{DateTime, Utc};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Support {
    Disputed,
    Corroborated,
    Supported,
    Unverified,
}

/// Only trusted acquisition adapters may attest the actual measurement and
/// its upstream origin. A source's self-description always maps to Unknown.
#[derive(Clone, Copy)]
pub enum Acquisition<'a> {
    Unknown,
    Measurement { event: &'a str, basis: &'a str },
    Preference { actor: &'a str },
    Derived(&'a [ClaimId]),
}

pub struct Witness<'a> {
    pub claim: &'a Claim,
    pub trust: TrustClass,
    pub acquisition: Acquisition<'a>,
}

pub struct SupportAssessment {
    pub support: Support,
    pub grounds: Vec<ClaimId>,
    pub alternatives: Vec<ClaimId>,
    pub partial: bool,
}

fn applicable(target: &Claim, claim: &Claim, at: DateTime<Utc>) -> bool {
    target.namespace == claim.namespace
        && target.scope == claim.scope
        && target.project_identity == claim.project_identity
        && target.subject_key == claim.subject_key
        && target.comparison_key == claim.comparison_key
        && target.qualifiers == claim.qualifiers
        && claim.validity_source != ClaimValiditySource::Unknown
        && claim.valid_from.is_some_and(|start| start <= at)
        && claim.valid_to.is_none_or(|end| at < end)
        && match (&target.value, &claim.value) {
            (ClaimValue::Quantity { unit: a, .. }, ClaimValue::Quantity { unit: b, .. }) => a == b,
            (a, b) => std::mem::discriminant(a) == std::mem::discriminant(b),
        }
}

// Follow only the admitted graph. Missing parents, cycles and overflow all
// have the same externally safe consequence. Never fetch an undisclosed ID.
fn complete_basis(
    witness: &Witness<'_>,
    at: DateTime<Utc>,
    graph: &HashMap<&ClaimId, &Witness<'_>>,
) -> bool {
    let Acquisition::Derived(parents) = witness.acquisition else {
        return true;
    };
    if parents.len() > 64 {
        return false;
    }
    let mut frontier = parents.to_vec();
    for _ in 0..7 {
        if frontier.is_empty() || frontier.len() > 64 {
            return false;
        }
        let mut next = HashSet::new();
        for id in &frontier {
            let Some(parent) = graph.get(id) else {
                return false;
            };
            // A summary is attributable only to roots that say the same
            // thing. A changed value is an interpretation, not a witness.
            if !applicable(witness.claim, parent.claim, at)
                || parent.claim.value != witness.claim.value
            {
                return false;
            }
            match parent.acquisition {
                Acquisition::Derived(ids) if !ids.is_empty() && ids.len() <= 64 => {
                    next.extend(ids.iter().cloned());
                    if next.len() > 64 {
                        return false;
                    }
                }
                Acquisition::Derived(_) | Acquisition::Unknown => return false,
                _ => {}
            }
        }
        if next.is_empty() {
            return true;
        }
        frontier = next.into_iter().collect();
    }
    false
}

/// Preserve all attributable grounds. Repetition and derived statements
/// never add a measurement. A conflict takes precedence over any majority.
pub fn assess_support(
    target: &Claim,
    at: DateTime<Utc>,
    visible: &[Witness<'_>],
) -> SupportAssessment {
    let graph: HashMap<_, _> = visible.iter().map(|w| (&w.claim.claim_id, w)).collect();
    let mut report = SupportAssessment {
        support: Support::Unverified,
        grounds: vec![],
        alternatives: vec![],
        partial: false,
    };
    let personal = target
        .comparison_key
        .components
        .get("dimension")
        .is_some_and(|d| d == "preference");
    let mut measurements = HashSet::new();
    let mut preference = false;
    for w in visible {
        let c = w.claim;
        if !applicable(target, c, at) {
            continue;
        }
        if !complete_basis(w, at, &graph) {
            report.partial = true;
            continue;
        }
        if c.value != target.value {
            if target.cardinality == ClaimCardinality::SingleValued
                && c.cardinality == ClaimCardinality::SingleValued
            {
                report.alternatives.push(c.claim_id.clone());
            }
            continue;
        }
        report.grounds.push(c.claim_id.clone());
        if !matches!(
            w.trust,
            TrustClass::LifecycleEvidence | TrustClass::OperatorApproved
        ) {
            continue;
        }
        match w.acquisition {
            Acquisition::Measurement { event, basis }
                if !personal && !event.trim().is_empty() && !basis.trim().is_empty() =>
            {
                measurements.insert((event.trim(), basis.trim(), &c.source_episode_id));
            }
            Acquisition::Preference { actor }
                if personal && !actor.trim().is_empty() && actor == c.subject_key =>
            {
                preference = true
            }
            _ => {}
        }
    }
    for ids in [&mut report.grounds, &mut report.alternatives] {
        ids.sort();
        ids.dedup();
    }
    report.support = if !report.alternatives.is_empty() && !report.grounds.is_empty() {
        Support::Disputed
    } else if measurements.iter().any(|(event, basis, episode)| {
        measurements
            .iter()
            .any(|(e, b, s)| event != e && basis != b && episode != s)
    }) {
        Support::Corroborated
    } else if preference || !measurements.is_empty() {
        Support::Supported
    } else {
        Support::Unverified
    };
    report
}
