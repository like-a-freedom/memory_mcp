# Agent memory interface transition

Design-stage plan. Stage order and scope agreed on 2026-12-13. Implementation
and production cutover pending. Keep the modular monolith and existing
context boundaries wherever they support the target.

Follow the [engineering tasks and verification commands](2026-12-13-agent-memory-implementation.md).
The numbered implementation tasks expand the phases below. The strategy
owns the release decision and the specification owns public semantics.

Phase letters describe work streams. The [execution map](2026-12-13-agent-memory-implementation.md#execution-map)
specifies dependencies. Develop the prototype on isolated stores. Include
integrity checks as each behavior lands. Complete the offline rehearsal
before final qualification. Reserve production switching for task 16.
The letters A, B and C used for experimental arms in the engineering plan
identify comparison builds independently of these phases.


> Scope update, 2026-12-13: the existing `eval-harness` is tied to legacy contracts. Its
> redesign and comparative experiments are deferred to a separate work package; product
> implementation and product-owned tests continue. The qualification criteria below remain
> release gates and cannot be claimed satisfied by the legacy evaluator. See the
> [implementation plan](2026-12-13-agent-memory-implementation.md#evaluation-scope-change-2026-12-13).

## 0. Align project documentation

Inventory the entire project documentation, including architecture, glossary,
ADRs, specs, historical plans, README, contributor instructions, built-in
skills, examples, compatibility, operations, release and evaluation material.
Distinguish deployed behavior, accepted target and historical evidence.
Reconcile conflicts, mark superseded clauses and link to their successors.
Preserve historical decisions, signed or pinned artifacts and measured results.
Track every affected document to a disposition. Derive skill changes from
the specification and verify against code before publishing.

For each design decision, record the scenario, chosen behavior, trade-off,
primary research link with table or section where relevant, limits of
transfer, and a local check. Cross-link the owning ADR, specification and
evaluation record. Identify user requirements and engineering invariants
directly when no paper establishes them. Preserve the distinction between
a published result, an accepted design and a verified implementation.

Start with the frozen surface in CONTEXT.md and ADR-0016, withdrawal in
ADR-0015 and ADR-0039, trust in ADR-0075, snapshots in ADR-0083 and
citations in ADR-0084. The target is defined in
[ADR-0085](../../adr/0085-agent-memory-responsibilities.md),
[ADR-0086](../../adr/0086-agent-memory-write-and-read-semantics.md),
[ADR-0087](../../adr/0087-minimal-agent-memory-interface.md) and
[ADR-0088](../../adr/0088-agent-reasoning-and-evidence-boundaries.md).

## A. Prototype and evaluate the contract

Use the [target specification](../specs/2026-12-13-agent-memory-interface-design.md).
[AMemGym (ICLR, Table 2)](https://proceedings.iclr.cc/paper_files/paper/2026/file/0856bc553d3e3b9827e5140d0ad3bf8d-Paper-Conference.pdf)
reports ranking changes under replay. Run both fixed histories and real
agent-managed sequences and report the two separately.

Specify and prototype remember, recall and retract with a shared write path,
addressed evidence and separate operator capabilities. Compare with the
existing interface on [paired cases from the research review](../../evals/AGENT_MEMORY_RESEARCH_2026-12-13.md#local-validation).
Exercise the [contract walkthrough](../../evals/AGENT_MEMORY_RESEARCH_2026-12-13.md#contract-walkthrough)
on both transports. Include nested arguments, partial item errors, omitted
optional fields and server-issued continuations in client compatibility checks.
Record task success and evidence quality
separately from schema size, calls, latency and cost.

### Decision rule before the sealed run

Follow the [outcome evaluation design](../specs/2026-11-09-agent-memory-outcome-evaluation-design.md)
and [source-grounded gate](../specs/2026-11-29-source-grounded-memory-outcomes-design.md).
Freeze fixtures, acceptable alternative evidence sets, withheld cases,
agent and provider versions, timeouts, resource ceilings and scoring after
a disjoint pilot. Keep the existing inline extract path available to the
baseline. Count actual calls. Do not force a redundant ingest. Compare the
candidate to both deployed and optimized controls. Report capabilities missing
from a control separately from shared tasks. Preserve remote operator and UI
workflows outside the ordinary agent catalog before retiring old endpoints.

1. Require all deterministic protected scenarios to pass on both transports.
   Any isolation, authorization, temporal, provenance, retry, withdrawal or
   data-loss failure blocks release. Include fresh sessions and interrupted
   requests with and without optional services.
2. On shared tasks grade sufficient evidence, correct final action, appropriate
   abstention and reliability separately. Pair by independent history and
   cluster repeated trials within history. Freeze power, strata and simultaneous
   one-sided 95% confidence bounds before holdout. Use a zero loss margin
   for quality against both controls. Require each critical lower bound
   (candidate minus control, higher is better) to reach zero. Report all
   discordant pairs. Use a method valid for sparse or all-tied outcomes.
   A finite sample of ties alone cannot prove population equivalence.
   Pilot the sample size under a plausible gain. If the required precision
   is infeasible, retain the deployed profile and report uncertainty.
3. Require a positive lower bound on the prespecified interaction gain
   (default reduction in repair turns, failed tasks charged the turn limit)
   and compliance with resource ceilings. Report schema and response tokens,
   calls, time to searchable evidence, end-to-end latency and cost separately.
   No improvement claim follows from three advertised names alone.

If inspection via recall fails, first isolate response truncation, missing
evidence and argument errors. Trial a fourth read-only inspection tool only
if the interface itself remains the cause. Repeat the same comparisons.
Keep withdrawal separately approvable in every arm. No automatic relaxation
of quality margins or promotion on inconclusive results.

## B. Establish integrity guarantees

Verify stable identities, batch recovery, idempotency, immediate search
visibility, durable withdrawal, authorization, temporal replay and failure
recovery. Design migration and rollback here if storage changes. Exercise
upgrades on isolated historical fixtures before touching deployed stores.

## C. Improve evidence quality iteratively

Require controlled comparisons for every optional enhancement (Q50).
The [lifecycle ablation (EMNLP, Table 4)](https://aclanthology.org/2026.emnlp-main.260.pdf)
and [consensus ablation (AACL-IJCNLP, Table 8)](https://aclanthology.org/2026.aacl-long.85.pdf)
show why an extra component can fail to improve the overall result.
Pre-register the intended benefit, cost ceiling and non-regression limits.
Withhold a component when evidence is inconclusive. Keep all integrity
and access guarantees enabled.

Measure extraction, conflict handling, evidence selection, derived support
and retrieval cost within the model boundary. Stages A and B and all quality
gates are mandatory for cutover. Further C improvements can ship separately.

## D. Preserve production data and cut over

Compare the deployed and target formats. If persistent data needs conversion,
provide a one-time upgrade with safe restart and a verified no-op on rerun.
Prefer built-in Rust maintenance for substantial conversions. Detect the
old format automatically before any incompatible writer starts. Automate
preflight, dry run, conversion, verification and the readiness decision.
Use ordinary startup migrations for compatible additive changes.
Respect [migration history](../../adr/0011-use-append-only-automatic-database-migrations.md)
and [derived-data backfill](../../adr/0012-backfill-claims-outside-startup-migrations.md).

Adapt the [upgrade procedure](../../operations/FACT_ACCESS_UPGRADE.md)
and [restore drill](../../operations/RESTORE_DRILL.md) to the actual storage
profile. Account for all writers, including hooks and background workers.
Migration coordination alone cannot stop an older writer. Never accept
an empty default namespace as a successful upgrade of an existing store.

Require a consistent backup and demonstrated restore. Rehearse on an isolated
copy. Verify the selected store, namespace and database, original content,
identity mappings, provenance, aliases, relations, withdrawals, history,
revision state and access boundaries. Compare representative current and
historical answers. Block cutover on unexplained differences or missing
records. Preserve a recovery path covering all acknowledged writes, including
those after the backup. If formats remain compatible, document the evidence
and skip conversion.

### Offline conversion and acceptance

The owner permits downtime in a scheduled maintenance window. No live dual
write or replication bridge is required. Quiesce every writer and prevent
automatic restart before taking the final backup. Verify locks and store
identity. Restore a separate copy and migrate it while keeping the original
and verified backup intact. Keep ingress closed through verification.

Preserve original sources, facts, claims, procedures, known dependencies,
aliases, edges, citations, revision history and withdrawals. Carry legacy
unknowns explicitly. Never infer old authority, independence or dates from
migration time. Keep legacy evidence searchable under existing access
rules. Rebuild derived indexes and caches separately. Re-extraction is a
separate comparative operation and cannot replace the original record.

Automate reconciliation of every original durable object and relationship
through its identity mapping. Require complete mapping, matching source
content hashes, zero unexplained changes, zero missing records or links,
zero reactivated withdrawals and zero access regressions against the
[approved credential mapping](../../adr/0087-minimal-agent-memory-interface.md#credential-upgrade).
Explicitly report keys that need reissuance for withdrawal. Never silently
restore legacy invalidation authority.
Verify history,
representative answers, interrupted recovery and a second no-op run.
Retain a verification report without raw memory content.

On failure before reopening, keep the converted copy for diagnosis and
return to the untouched original with its compatible binary. After reopening,
a stale backup alone cannot preserve newly acknowledged writes. Fence
writers again and require recovery of those writes before any rollback.

### Storage inventory and release decision

For stdio record the configured store, Active Namespace and database for
each installation. For HTTP reconcile the control registry with the storage
inventory in both directions. Preserve every tenant's SurrealDB namespace
and database binding, lifecycle state and access policy. Include cold and
suspended tenants. Resolve any in-flight provisioning or deletion under
its existing lifecycle rules before conversion. Never reactivate a deleted
tenant. Block on unknown, duplicate, missing or mismatched bindings. Check
the control catalog separately from each tenant catalog under
[ADR-0053](../../adr/0053-explicit-http-storage-and-migration-composition.md).
Run maintenance outside request processing.

Reconcile each binding independently, including legitimately empty stores.
An aggregate count cannot detect swapped tenants. Verify secret-free
per-binding manifests against the restored copy before conversion and the
mapped copy after conversion. Exercise identical identifiers in different
namespaces, binding changes and interrupted conversion on fixtures. Drain
or durably account for queued jobs before switching binaries. Reopen only
after registry and data stores agree, old writers are fenced and the
post-reopen recovery path has passed rehearsal. If lossless downgrade is
unavailable, preserve the new store and recover forward after the first
new write. Never silently fall back to the old store.
