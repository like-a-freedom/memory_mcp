# Entity-linked memory qualification — 29 November 2026

Status: source-read repair qualified on public development regressions; autonomous candidate rejected. This is not independent memory-benefit confirmation.

## Defect and repair

A declared alias (`Navigator 73`) resolved to Alice Stone, and public extraction recorded Alice’s episode membership. Yet recall returned no evidence when extraction produced no canonical fact. The existing path joined entities through facts, while lexical fallback required words absent from the alias. The public regression failed with an empty reply before the repair; its diagnostic retained the successful resolution and extraction link.

Read-side episode fallback now also considers the latest visible extraction projections for an entirely resolved bare/profile subject. Returned evidence remains source-labeled episode fallback, not a canonical or reconciled current-state claim. The existing access, valid-time, window and response-budget boundaries still apply. Final wiring reuses the already-resolved subject IDs instead of performing another identical lookup. The autonomous run precedes this internal wiring cleanup; final public regressions and the unchanged 24-condition capture follow it. Attribute questions do not acquire answers merely from entity membership. No NER weights, label gold, dependencies, migration or public tool changed.

## Deterministic checks

Thirteen public ingest/extract/resolve/recall integration regressions pass. New checks exercise alias recall, both separately ingested Alice episodes without duplicate or foreign results, one-item response budget, a relationship to a fact extracted from Bob’s separate episode, missing salary evidence, protected-source isolation and future-valid-source isolation. The six previous identity/measurement regressions remain included. The graph test creates a relationship explicitly; this does not establish automatic relation extraction.

The unchanged 24-condition source recall registration again yields **24/24**, quality failures 0, invalid 0. The first capture measured median 62.93 ms, maximum 104.92 ms; after removing a duplicate subject-resolution call, a new unchanged-registration capture still passes 24/24 and measures median 30.82 ms, maximum 63.08 ms; these are descriptive timings, not evidence of speedup or latency equivalence. The 24 conditions share four source families and are not 24 independent samples.

## Autonomous gate

A prospectively registered 12-condition local native capture compares archived and current skills on MCP and CLI bindings, using fresh source values and the existing task templates. Local offline MLX weights are used directly; there is no LM Studio service or remote inference. Every condition has the unchanged 60-second case / 20-second call / nine-turn limit, zero retries, and a 900-second outer watchdog. Successful memory operations alone never count as successful final completion.

Final grounded completion is **4/12**: previous skills 2/6, current skills 2/6. Operation correctness alone is previous 4/6 and current 2/6. Four conditions answered, two exhausted the case deadline after successful operations, and six timed out on inference. All twelve trials and their denominators are retained; no retries. The capture process exited successfully in 595.65 seconds, and the owned runtime was stopped; capture success is not acceptance. The candidate is **REJECTED** under the unchanged gate. [Manual clause review linked to raw receipts](../../evals/paired/fresh-source-workflow-2026-11-29/adjudication.json).

Compilation/tests overlapped inference. That was a measurement-design mistake: the record does not support causal attribution of timeout rates or an intrinsic arm/product latency claim. It remains an unsuccessful acceptance attempt, not a clean performance experiment. Successful answers correctly preserve the recorded Tuesday decision and fallback/source distinction. The timed current MCP case returned the correct five-reviewer fact and temporal snapshot before its next inference timed out; this is distinct from failure to retrieve evidence. Renamed inputs within existing templates are development controls, not a genuinely independent new task-family study. D2 deployed-version attestation and independent-benefit admission remain separate obligations. Preserve C2 NO_GO.

## Scope and next decisions

- This repair qualifies current ordinary recall with embeddings disabled and shipped extraction. Independent valid/known-revision reads use a separate pipeline and are not qualified by these alias tests.
- The projection query is bounded in returned candidates; its correlated latest-visible selection still needs representative large-history cost measurement before any scalability claim.
- No stored aliases or historical identity collisions are rewritten.
- Before another expensive agent capture, diagnose the actual failed stage and terminal from retained traces. Do not enlarge deadlines or repeat a closed run until green.

Artifacts: [registration, RED/diagnostic, native capture and grading](../../evals/results/entity-linked-memory-2026-11-29/). [Autonomous registration and raw receipts](../../evals/paired/fresh-source-workflow-2026-11-29/).

## Concrete follow-up plan

1. **Make workflow cost observable before another native model capture.** [Failure locations](../../evals/paired/fresh-source-workflow-2026-11-29/failure-diagnosis.json) show five inference timeouts after actual recall delivery and one after reference loading; the two case deadlines follow completed required operations. A timed-out response has no observed next action, so oversized explain generation is only a hypothesis. Test compact source/fact selection versus whole-item forwarding through the public SkillHost seam before another model run; preserve claim/source binding and quote semantics.  Replay the twelve retained traces; separate reference loading, schema loading, public memory calls, inference wait and final completion. Report failed/missing generation usage as unknown, never zero. Use current attempt receipts for six inference timeouts and two case cancellations; keep source delivery and final correctness separate.
2. **Reduce avoidable prompt load without changing task truth.** Inspect the two loaded references and actual tool replies at timeout boundaries. Move operation-specific detail behind existing progressive disclosure and deliver only the requested operation schema when needed; preserve time, status, quote/source and recovery rules. Verify through existing SkillHost/public CLI/MCP tests with controlled responses, including wrong source/value, partial state and failures. Do not replace the task with a canned successful answer.
3. **Qualify new task families once, after a concrete cost repair.** Register alias-based evidence from two episodes, correction at independent valid/known boundaries, and unavailable-attribute refusal with distractors. The agent chooses queries and operations; the host only prepares the world through public capabilities. Grade every final claim against independently written sources and actual receipts. Freeze all tasks, budgets and costs before outputs; retain all failures. Reserve the machine from concurrent project builds during scored inference. Do not rerun this v3 capture until it passes.
4. **Keep regression execution cheap.** Run the thirteen public source regressions and eleven portable grader controls on code iteration; model-free workflow controls cover orchestration. Use expensive native inference only when a measured change warrants a new registered candidate.
5. **Close real-data obligations honestly.** Audit persisted numeric collisions read-only and obtain artifact/config attestation plus eligible matched deployment windows for D2. Synthetic database recovery cannot substitute for production comparison. Independent benefit requires its own admitted design and sample; current development scores cannot close it.

## Final verification

Full eval-harness: 996 passed, 28 ignored, zero failures. Required workspace clippy and fmt pass. Portable workflow controls: 79 passed; source grader: 11 passed under both normal and optimized Python. The first harness attempt encountered a 300 ms synthetic stdio timeout during concurrent load; its failed log is retained. This is an observed wall-clock-sensitive test limitation, not a repaired memory defect; no timeout threshold was enlarged. The later full run passed unchanged criteria. Native production suite: 2897 passed, 51 ignored, zero failures. [Verification receipt](../../evals/results/entity-linked-memory-2026-11-29/checks.json) includes retained failed attempts and the final checks.


Follow-up: [compact explain and bounded completion](MEMORY_WORKFLOW_COST_2026-11-29.md) adds minimal-selection guidance and streamed cancellation controls. Model-free checks pass; new autonomous capture is blocked at execution admission by external workspace tests, with zero scored calls. The rejected historical 4/12 result above is unchanged.
