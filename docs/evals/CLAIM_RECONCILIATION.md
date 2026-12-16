# Claim Reconciliation Evaluation

> Historical evaluation. The profiles, gates and tool names below belong
> to the recorded builds. See [v3 status and results](README.md) for current checks.

## Rollout on 22 November 2026

The product default is `evidence` in both local and HTTP composition roots;
`shadow` is an explicit rollback/control setting. The earlier promotion gate
below records the proposal from before the default changed and is historical,
not a current release criterion. The current finite-cohort, same-binary
comparison and its limits are recorded in
[`claim-rollout-current-master-2026-11-22`](../../evals/paired/claim-rollout-current-master-2026-11-22/README.md).
That deterministic public-MCP comparison measures these eight registered
scenarios only. It does not claim population-level quality or model-mediated
agent productivity. The 41-case claim reconciliation run is a separate
deterministic regression check for persisted relation quality.

## Metrics

| Metric | Description | Success Criteria |
|--------|-------------|-----------------|
| Projection precision | Fraction of projected claims that participate in a relation | > 80% |
| Contradiction recall | Fraction of seeded contradictions detected by the claim reconciliation suite (gate metric `claim_recall`) | > 90% |
| Supersession recall | Fraction of seeded supersession pairs with correct outcome label | > 85% |
| Temporal ambiguity rate | Fraction of valid-time incomparable pairs that receive `TemporalAmbiguity` | < 5% false negatives |
| Projection latency (p50) | Time to extract claims from a fact payload | < 50 ms |
| Reconciliation latency (p99) | Time to evaluate one candidate page | < 500 ms |
| Invalidated relation count | Relations marked `t_invalid_ingested` after source-fact invalidation | = count of active relations before invalidation |

## Corpus

### Sources

| Split | Origin | Count | Description |
|-------|--------|-------|-------------|
| `development` | `anonymized_real` | 20 | Anonymized source samples from production |
| `development` | `synthetic_adversarial` | 15 | Edge cases: missing keys, set values, overlapping validity |
| `test` | `synthetic_adversarial` | 10 | Held-out adversarial cases |
| `test` | `external_public` | 5 | Public-domain knowledge-base snippets |

### Schema Coverage

Each case exercises at least one of the four built-in schemas:

- `AttributeV1` — `dimension=value` pairs (e.g. `Height=180`)
- `QuantityV1` — `measure=value unit` triples (e.g. `Weight=75 kg`)
- `RelationV1` — `subject predicate object` links
- `CommitmentV1` — promise/obligation statements

## Evaluation Runner

Claim reconciliation is evaluated as part of the `eval-harness` profile-driven
system. The harness implements a `ClaimReconciliationSuite` that runs all
fixture cases and reports per-split confusion counts and case outcomes.

```bash
# Run claim reconciliation as part of the PR profile
cargo run -p eval-harness --bin memory-eval -- run \
  --profile evals/profiles/pr.json --artifact target/evals/pr.json

# Run the claim reconciliation suite unit tests (parsing, schema, reducer)
cargo test -p eval-harness suites::claims

# Run the thin compatibility launcher
cargo test -p eval-harness --test eval_claim_reconciliation
```

## Persisted Evidence Metric Contract

The suite scores each case against what the claim worker **actually stored**,
not only the in-process extraction warnings. This section fixes the contract
so denominators and pass rules are reproducible.

### Corpus

- Corpus version: `claim-reconciliation/v1`
- Fixture: `crates/eval-harness/tests/fixtures/claim_reconciliation_cases.json`
- Splits: `development` (31 cases), `test` (10 cases) — 41 namespaced outcomes
- Cases carrying expected relations: 14 (8 cross-lineage, 6 self-lineage)

### Evidence seam

Persisted relations are read through the feature-gated, read-only seam
`memory_mcp::eval_support::ClaimEvidenceReader` (feature `eval-support`,
disabled by default). It performs a read-only query through the named Claim storage seam and exposes
immutable views over the `claim_relations` table — no mutation, never reachable
through MCP. The view carries the process-bound Active Namespace and the
canonical v2 policy fingerprint derived from persisted policy tags. Rows missing
either source fact ID (pre-migration rows) are skipped.

### Lineage mapping

Identity is exact source lineage, never source-ID substrings or warning
content. During setup and source ingestion the suite records
`source_id -> fact_ids` from `ExtractResult.facts[].fact_id`. An expected
relation matches a persisted relation only when the persisted
`left_fact_id`/`right_fact_id` pair maps onto the expected
`setup_source_id`/`source_id` fact sets (the reversed pair is accepted because
persisted relations are unordered) **and** the outcomes agree.

### Positive outcomes and the self-lineage rule

Expected relations split by persistability:

- **Cross-lineage** (`setup_source_id != source_id`): gate persisted quality.
  A case passes persisted quality only when every cross-lineage expected
  relation is matched and the persisted count equals the cross-lineage count.
- **Self-lineage** (`setup_source_id == source_id`): never persisted by
  design. Production's source gate (ADR-0008) refuses automatic
  correction/supersession within a single source lineage, so these relations
  cannot materialize. They are scored through the in-process warning path and
  reported in the diagnostic `self_lineage_relations` metric; they do not
  gate persisted quality.

### Negative boundaries (isolation)

A persisted relation matches only when both source fact IDs resolve to the same
Active Namespace and policy-tag boundary, and the relation's projected metadata
matches that boundary. Different fact IDs inside a valid same-boundary relation
are expected and are not violations. Missing or mismatched persisted boundary
metadata prevents persisted-quality matching.

### Confusion matrix and gate metrics

Gate metrics `claim_precision` and `claim_recall` are computed by the reducer
over the warning-based classification evidence aggregated across all cases
(per ADR-0025 they are not rendered per-case). Per-case warning counts
(`expected_contradictions`, `matched_warnings`, `predicted_warnings`) are
**diagnostic only**: they explain why a case failed and never share a formula
with a gate metric. The persisted gate (`persisted_quality`) is a separate
per-case pass condition layered on top of the warning gate.

Per-case diagnostic metrics: `persisted_relations`,
`matched_persisted_relations`, `self_lineage_relations`,
`isolation_violations`, `persisted_isolation_violations`,
`persisted_policy_mismatches`, `persisted_unresolved_lineage`, and
`unresolved_lineage`.

## Historical promotion proposal (superseded)

This proposal was written while the default rollout stage was `Shadow`
(projects claims but does not expose relations in `assemble_context`). The
default was subsequently changed after the current finite-cohort comparison
accepted. These original thresholds are retained as historical design context;
they are not represented as passing current performance limits:

1. All `development` split cases pass with precision ≥ 80 % and recall ≥ 85 %
2. All `test` split cases pass with precision ≥ 75 % and recall ≥ 80 %
3. Held-out adversarial cases produce zero silent false positives (contradictions where none exist)
4. Projection latency p50 < 50 ms over 100 repeated projections
5. Reconciliation latency p99 < 500 ms over 100 repeated pages

## Test Fixtures

Fixture files live in `crates/eval-harness/tests/fixtures/claim_reconciliation_cases.json` as a single JSON corpus; the case schema is defined by `ClaimCase` in `crates/eval-harness/tests/eval_claim_reconciliation.rs`. To add a new case:

1. Choose `origin` (`anonymized_real`, `external_public`, `synthetic_adversarial`)
2. Place it in the correct `split` (`development` or `test`)
3. Define `setup` (pre-existing facts), `source` (the fact being extracted), and `expected` (anticipated claims and relations)
4. List `coverage` tags matching schema families exercised

## Bi-temporal Assertions

The eval framework verifies that:

- Every expected relation has a matching `ClaimRelation` record with the correct `outcome`
- `t_invalid_ingested` is `NONE` for active relations
- After source-fact invalidation, the corresponding relation `t_invalid_ingested` is set
- Facts with disjoint validity ranges produce `TemporalAmbiguity` or `Coexist`, never `Contradiction`
