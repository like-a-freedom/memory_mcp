//! Embedding technical capability — public interface.
//!
//! The embedding capability owns model/version/dimension
//! consistency and job state. It does not own facts, claims
//! or episodes.
//!
//! Canonical vector updates flow one way: a caller that
//! already holds a generated vector presents it to
//! [`update_canonical_vector`], which validates it against the
//! resolved target identity and applies it through a narrow
//! owner-approved [`CanonicalVectorPort`]. The vector
//! endpoint never calls embedding generation again, so the
//! job -> port direction cannot form a cycle.

use chrono::{DateTime, Utc};

pub(crate) use super::reembed::ReembedJob;
pub use super::{
    reembed::ReembedSummary,
    reembed_options::{ReembedOptions, ReembedOutcome},
};
use crate::error::MemoryError;

/// Resolved identity of the embedding target that produced a
/// vector. The signature folds provider, model and dimension
/// so a stale vector is detectable by comparison alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VectorIdentity {
    pub provider: String,
    pub model: Option<String>,
    pub dimension: usize,
    pub signature: String,
}

/// A vector that passed the target-dimension check and is
/// ready to be applied to a canonical record.
#[derive(Debug, Clone, PartialEq)]
pub struct PreparedVector {
    pub vector: Vec<f64>,
    pub identity: VectorIdentity,
    pub at: DateTime<Utc>,
}

/// Why a generation produced no vector.
///
/// A bounded enum, not a string: the reason ends up as a metric label, and an
/// unbounded one would let a caller invent a new time series. The set is
/// closed on purpose — a reason nobody can enumerate is a reason nobody will
/// ever add an alert for.
///
/// There is one variant and not three. "The record is already current" and "a
/// backfill pass is not allowed to replace this vector" are both
/// [`VectorApplication::AlreadyCurrent`], and splitting them here would mean
/// two outcomes for one fact, which is what this module exists to prevent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipReason {
    /// The provider is configured but disabled, so no vector could exist.
    ProviderDisabled,
}

/// What generation produced, or why it produced nothing.
#[derive(Debug, Clone, PartialEq)]
pub enum GenerationOutcome {
    Generated(Vec<f64>),
    Skipped(SkipReason),
}

/// Generation, behind a port the capability itself declares.
///
/// `EmbeddingService` is the production adapter; a test's recording generator
/// is the second. The trait exists so `generate_and_update` can be observed
/// from outside the crate — `EmbeddingService::generate_embedding` is
/// `pub(crate)`, and a seam that cannot be reached from a test is not a seam.
///
/// Implementations carry the input limit and the disabled check, so a caller
/// cannot skip either by holding a provider directly. That was the whole
/// defect: `service/embedding_recovery.rs` called `provider.embed()` and
/// therefore skipped truncation, the enabled check, and every log line.
#[async_trait::async_trait]
pub trait EmbeddingGeneration: Send + Sync {
    /// Generate a vector for `input`, or say why none was produced.
    async fn generate(&self, input: &str) -> Result<GenerationOutcome, MemoryError>;
}

/// Outcome of an attempted canonical vector update.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VectorApplication {
    /// The owner record was updated.
    Applied,
    /// The write predicate refused: the record already carried the target
    /// signature, or the policy does not permit replacing what it carries.
    /// No write was issued.
    AlreadyCurrent,
    /// Nothing was generated, or the policy refused the write. The
    /// reason travels with the outcome so a caller can label a
    /// metric without string-matching an error.
    ///
    /// This is a *generation* result. Persistence never returns it: a storage
    /// adapter that cannot write says `AlreadyCurrent` (a predicate that
    /// refused) or an error, so `Applied` can no longer be manufactured from a
    /// successful round-trip that changed nothing.
    Skipped(SkipReason),
}

/// What the owner record currently carries for its vector.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoredVector {
    /// No vector has ever been written.
    Absent,
    /// A vector exists, produced under this signature.
    Present { signature: String },
}

/// Which workflow is authorising a write.
///
/// Recovery and re-embedding have deliberately different
/// policies, so the rule is named rather than implied by
/// whichever caller happens to run first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VectorWritePolicy {
    /// Backfill: fill gaps only. A fact that already carries
    /// any vector is left untouched, even when its signature is
    /// stale, because recovery must not discard a usable
    /// vector.
    FillMissing,
    /// Re-embedding: rewrite when the stored signature differs
    /// from the target, and skip when it already matches.
    ReplaceStale,
}

/// Narrow, owner-approved persistence contract for canonical
/// vectors.
///
/// Implementations live in the owning module's infra and are
/// wired by bootstrap. The port exposes only the operations
/// the embedding capability needs: read the currently stored
/// vector state and apply a vector to a fact. It is deliberately
/// not a general record updater.
#[async_trait::async_trait]
pub trait CanonicalVectorPort: Send + Sync {
    /// Vector state currently stored on the fact.
    ///
    /// A fact that does not exist is [`MemoryError::NotFound`], not `Absent`:
    /// "no vector yet" and "no record at all" are different answers, and
    /// collapsing them is how a write for a deleted fact reports success.
    async fn stored_fact_vector(&self, fact_id: &str) -> Result<StoredVector, MemoryError>;

    /// Apply a validated vector to the fact record, and report what storage
    /// actually did.
    ///
    /// The implementation owns the write predicate, so the decision is made by
    /// the statement rather than by a read the caller did earlier. `policy` is
    /// carried through so the owner can keep the write atomic: a gap fill must
    /// still be a compare-and-set in storage, not a read-then-write that a
    /// concurrent pass could interleave with.
    async fn apply_fact_vector(
        &self,
        fact_id: &str,
        vector: Vec<f64>,
        identity: VectorIdentity,
        at: DateTime<Utc>,
        policy: VectorWritePolicy,
    ) -> Result<VectorApplication, MemoryError>;
}

/// Validate a generated vector against the target identity.
///
/// This is a pure function: it never generates a vector and
/// never touches storage, so the embedding job cannot recurse
/// back into generation through this path.
pub fn prepare_canonical_vector(
    vector: Vec<f64>,
    identity: &VectorIdentity,
    at: DateTime<Utc>,
) -> Result<PreparedVector, MemoryError> {
    if vector.is_empty() {
        return Err(MemoryError::Validation("embedding vector is empty".into()));
    }
    if vector.len() != identity.dimension {
        return Err(MemoryError::Validation(format!(
            "embedding dimension mismatch: provider returned {}, expected {}",
            vector.len(),
            identity.dimension
        )));
    }
    Ok(PreparedVector {
        vector,
        identity: identity.clone(),
        at,
    })
}

/// Apply a generated vector to a canonical fact through the
/// owner-approved port.
///
/// The read below is an advisory fast path only: it saves a write when the
/// caller already knows the answer, and it turns a missing record into
/// `NotFound` before any vector is built. It is *not* what makes the write
/// safe — the port's own predicate is, because a read here and a write there
/// are two statements and another writer can land between them.
///
/// The returned outcome is the port's, so a refused predicate is reported as
/// [`VectorApplication::AlreadyCurrent`] rather than as a successful write.
pub async fn update_canonical_vector(
    port: &(impl CanonicalVectorPort + ?Sized),
    fact_id: &str,
    vector: Vec<f64>,
    identity: &VectorIdentity,
    at: DateTime<Utc>,
    policy: VectorWritePolicy,
) -> Result<VectorApplication, MemoryError> {
    let prepared = prepare_canonical_vector(vector, identity, at)?;
    match port.stored_fact_vector(fact_id).await? {
        StoredVector::Present { signature } => {
            let is_current = signature == prepared.identity.signature;
            if is_current || policy == VectorWritePolicy::FillMissing {
                return Ok(VectorApplication::AlreadyCurrent);
            }
        }
        StoredVector::Absent => {}
    }
    port.apply_fact_vector(
        fact_id,
        prepared.vector,
        prepared.identity,
        prepared.at,
        policy,
    )
    .await
}

/// Whether a backfill may keep going after one outcome.
///
/// This is a policy question, so it is answered here rather than at the call
/// site. `service/embedding_recovery.rs` holds the loop; what a loop does with
/// an outcome is the embedding context's decision, and the loop is a transport
/// adapter that should not be making it.
///
/// The distinction matters for one case only. `Applied` and `AlreadyCurrent`
/// both mean the batch advanced. `Skipped` means it did not — and a skip
/// produced by a disabled provider will be produced again for every remaining
/// fact, so continuing would walk the whole table to learn nothing on each
/// row. Stopping is the honest response, and it is also the one a caller can
/// act on: the caller gets to decide whether to retry later or to record that
/// semantic retrieval is degraded, and it can only do that if the loop stops.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatchAdvance {
    /// The row was written, or was already current. Keep going.
    Continue,
    /// Nothing was produced. Stop, and tell the caller why.
    Halt(SkipReason),
}

/// What an embedding backfill does after an empty keyset page and a fresh
/// count of facts that still need a vector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackfillPageDecision {
    /// The second read found no remaining facts, so the backfill is complete.
    Complete,
    /// A fact appeared before the current cursor after the previous page was
    /// read. Restart from the beginning so that the new fact is not skipped.
    RestartFromBeginning,
}

/// Decide whether an empty backfill page is complete or must restart its
/// keyset scan. The second count is supplied by the storage adapter so this
/// policy remains independent of SurrealDB.
pub fn backfill_page_decision(missing_facts: usize) -> BackfillPageDecision {
    if missing_facts == 0 {
        BackfillPageDecision::Complete
    } else {
        BackfillPageDecision::RestartFromBeginning
    }
}

/// Whether an outcome advances a backfill loop.
///
/// A pure function over the outcome, so the decision can be tested without an
/// embedded database and without a provider.
pub fn batch_advance(application: VectorApplication) -> BatchAdvance {
    match application {
        VectorApplication::Applied | VectorApplication::AlreadyCurrent => BatchAdvance::Continue,
        VectorApplication::Skipped(reason) => BatchAdvance::Halt(reason),
    }
}

/// Generate a vector for `fact_id` and write it under `policy`.
///
/// Every vector the system writes goes through this one function, so the
/// input limit, the disabled-provider check and the generation logging inside
/// an [`EmbeddingGeneration`] adapter cannot be skipped by a caller that
/// already holds a provider. That is the defect this closes:
/// `service/embedding_recovery.rs` called `provider.embed()` directly and so
/// bypassed all three, and `service/fact_orchestration.rs` inlined its own
/// payload build and never consulted the write policy.
///
/// A generation that yields nothing is a [`VectorApplication::Skipped`] with
/// its reason attached, not an error: a server started without an embedding
/// provider is a supported configuration, and it must ingest facts rather
/// than refuse to.
///
/// `clock_now` is invoked only after generation produces a vector, immediately
/// before the owner write. Production supplies the system clock; tests can
/// supply a fixed instant without changing the write policy.
pub async fn generate_and_update(
    generation: &(impl EmbeddingGeneration + ?Sized),
    port: &(impl CanonicalVectorPort + ?Sized),
    fact_id: &str,
    input: &str,
    identity: &VectorIdentity,
    clock_now: impl FnOnce() -> DateTime<Utc>,
    policy: VectorWritePolicy,
) -> Result<VectorApplication, MemoryError> {
    let vector = match generation.generate(input).await? {
        GenerationOutcome::Generated(vector) => vector,
        GenerationOutcome::Skipped(reason) => return Ok(VectorApplication::Skipped(reason)),
    };
    update_canonical_vector(port, fact_id, vector, identity, clock_now(), policy).await
}

/// Progress events emitted by the reembed loop.
///
/// The reporter implementation decides how to surface them (bar update,
/// log line, or silent capture).
pub trait ReembedProgressReporter: Send + Sync {
    /// Called once at the start, before any fact processing.
    ///
    /// `total_facts` is the count of facts needing reembed in the active namespace.
    /// `resumed` indicates whether this is a resume of a prior interrupted/failed run.
    /// `resumed_count` is the number of facts already processed in the prior run.
    fn on_job_started(&self, total_facts: usize, resumed: bool, resumed_count: usize);

    /// Called when entering a new namespace.
    fn on_namespace_started(&self, namespace: &str, namespace_total: usize);

    /// Called after each fact is processed (success or failure).
    fn on_fact_processed(
        &self,
        namespace: &str,
        summary: &ReembedSummary,
        elapsed: std::time::Duration,
    );

    /// Called when a namespace completes.
    fn on_namespace_completed(
        &self,
        namespace: &str,
        succeeded: usize,
        failed: usize,
        elapsed: std::time::Duration,
    );

    /// Called when the HNSW index recreation phase starts.
    fn on_index_recreating(&self, namespace: &str);

    /// Called when the HNSW index recreation completes.
    fn on_index_recreated(&self, namespace: &str);

    /// Called when the job is interrupted (Ctrl+C).
    fn on_interrupted(&self, summary: &ReembedSummary, elapsed: std::time::Duration);

    /// Called when the job completes with the given outcome.
    fn on_job_completed(
        &self,
        outcome: &ReembedOutcome,
        summary: &ReembedSummary,
        elapsed: std::time::Duration,
    );
}

#[cfg(test)]
mod tests {
    use super::{
        BackfillPageDecision, BatchAdvance, SkipReason, VectorApplication, backfill_page_decision,
        batch_advance,
    };

    #[test]
    fn an_empty_backfill_page_with_remaining_facts_restarts_the_scan() {
        assert_eq!(
            backfill_page_decision(1),
            BackfillPageDecision::RestartFromBeginning
        );
    }

    #[test]
    fn an_empty_backfill_page_without_remaining_facts_completes() {
        assert_eq!(backfill_page_decision(0), BackfillPageDecision::Complete);
    }

    #[test]
    fn disabled_provider_does_not_advance_backfill_checkpoint() {
        assert_eq!(
            batch_advance(VectorApplication::Skipped(SkipReason::ProviderDisabled)),
            BatchAdvance::Halt(SkipReason::ProviderDisabled)
        );
    }
}
