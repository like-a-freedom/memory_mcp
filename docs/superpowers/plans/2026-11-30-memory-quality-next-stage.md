# Memory quality next stage Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Preserve the user's local Apple Silicon and TDD constraints. This is a follow-up decision plan; do not execute new memory changes merely because they appear below.

**Goal:** Finish the bounded evaluation stage and choose memory changes from observed decision failures, without another open-ended model/prompt search.

**Architecture:** Keep the existing public memory capabilities, native MCP/CLI adapters, deterministic source grader and optional agent workflow. Formation, delivered evidence, agent consumption and final decision are separate observations. A successful downstream reader cannot certify missing upstream evidence.

**Tech Stack:** Existing Rust memory/eval-harness crates, Python standard-library replay, optional local OpenAI-compatible inference profile.

**Spec:** [Source-grounded memory outcomes](../specs/2026-11-29-source-grounded-memory-outcomes-design.md); [current evidence and limitations](../../evals/MEMORY_READINESS_2026-11-30.md).

**Execution update — 9 December 2026:** [current record](../../evals/MEMORY_QUALITY_STAGE_CLOSURE_2026-12-09.md). The user explicitly superseded the no-LM-Studio constraint: use `qwen4-35b-a3b-splash` at localhost:1234, and approved its observed MLX1.16 engine. New registrations change only model and endpoint; earlier attempts remain separate.

**Terminal update:** both newly registered autonomous blocks completed with current0/6 and previous0/6, all24 conditions retained (FAIL). The intended source profile passed24/24. Subsequent user-requested reconfiguration and `qwen4-35b-a3b-oq4e-mtp` checks failed the action-format preflight, two requests each; these diagnostics do not replace the registered capture. Task3 exits with a documented reader failure and no memory-code change. Task4 exits explicitly unmeasured; C2 remains NO_GO.

## Global constraints

- Evals only locally on native Apple Silicon; no parallel builds during scored inference.
- No LM Studio service dependency, remote inference, new dependencies, migration, MCP tool or heavy default extractor.
- Keep 20-second calls, 60-second cases, nine turns, 384 output tokens, temperature zero, retries zero and all source/value/status/time criteria.
- Preserve failed/invalid/missing observations and scheduled denominators; no best-trial selection or unchanged retry-to-pass.
- Score memory outcomes, not exact NER labels. Never adjust frozen gold to match extraction.
- No optimization in this stage. Future memory code changes require a public RED→GREEN failure and unchanged regression acceptance.

## Review focus

1. Canonical fact, episode fallback and source-only inspection must not be conflated — Task 1 final-answer review, Task 3 regression if currently failing.
2. Two attributes in separate episodes must both survive; a distractor person's attribute must not substitute — Tasks 1–2.
3. A temporal snapshot may be partial; correct values do not justify a completeness claim — Tasks 1–2.
4. A declared environment or mutable returned registration must not change the actual experiment silently — Task 1 public freeze/verify controls.
5. Preventing a new numeric merge does not repair persisted collisions — Task 4 attested inventory.

---

### Task 1: Close this evaluation stage with one terminal verdict

**Files:** existing `evals/paired/skill_workflow.py`, `build_admission.py`, their public tests, `evals/paired/compact-explain-workflow-2026-11-29/final-registration-2026-11-30/`, and the current readiness report.

**Interfaces:** public `freeze(...)`, `verify_plan(plan)`, `grade_observed(case, trial, trace)`, actual MCP/CLI calls and versioned raw journals. Never replace agent actions with evaluator-selected actions.

- [x] RED→GREEN: known non-build cargo queries admitted, real/unknown compiler work blocked; safe command category retained.
- [x] RED→GREEN: mutating a returned `product_env` cannot mutate a subsequent freeze; mismatched declared launch configuration rejected. Two additional controls pass; workflow/admission total is 101, source grader 11.
- [x] Wait for the T3 Code workload to end; after 180 seconds without real builds run the two blocks once under the user-authorized new participant registration. Do not enlarge budgets or run project tests during inference.
- [x] Account for exactly 24 scheduled conditions. For each final answer independently check required value/unit, exact source/episode binding, every required source, canonical/fallback/quote status, and actual historical snapshot/coverage. Record non-blinded primary review with trial hashes and reasons. Operations alone never count as final success.
- [x] Replay automatic grades from raw traces, reconcile all inference begin/terminal records, verify runtime/process-group cleanup and file hashes. Missing usage remains unknown, not zero. Keep all earlier interrupted attempts separate.
- [x] After model cleanup run `python3 -B -m unittest evals.paired.test_skill_workflow evals.paired.test_skill_source_actions evals.paired.test_skill_disclosure evals.paired.test_workflow_inference evals.paired.test_build_admission evals.paired.test_registration_environment`, the 11 source-grader tests, `cargo test -p eval-harness --locked`, required workspace clippy, fmt and diff checks sequentially.
- [x] Update the report and old plan's authoritative status. Each block passes only at current 6/6 with no matched previous pass lost. A valid negative result closes evaluation execution and opens a named repair; it does not authorize an optimization loop.

**Exit:** complete evidence and an honest PASS/FAIL verdict, or an explicit external execution block. Never label a blocked execution production ready.

### Task 2: Qualify evidence delivery in the actual intended product configuration

**Why:** the autonomous fixture explicitly disables embeddings and selects regex extraction. It does not establish quality of the shipped Anno plus optional semantic provider path. This is the next coverage gap, not evidence that those components are broken.

**Files:** reuse `crates/eval-harness/tests/memory_identity_outcome_observation.rs`, `evals/memory_outcomes/grading.py`, the existing source registration under `evals/results/memory-identity-outcomes-2026-11-29/`, and native `MCP`/`launch_env` support in `evals/paired/memory_quality_diagnostic.py`. Capture in a new immutable result directory. Do not create a second evaluation framework.

**Interfaces:** public ingest → extract → assemble_context → explain; existing source-outcome journal and grader. Record the actual extractor/embedding identities, claim stage, binary hash and visibility/time settings. No inference reader is needed for this evidence-availability check.

- [x] Pin one intended real local configuration and available local model assets from actual initialization; no silent fallback or arbitrary default model replacement. If assets/configuration are missing, report profile ineligibility before scoring.
- [x] Reuse the unchanged 24 source conditions and their distractors, plus existing temporal/authority regressions. Preserve registrations and thresholds; do not generate expected values from returned predictions.
- [x] Check delivered source/quote, identity isolation and temporal status independently of NER type; retain formation receipts to distinguish extraction/admission/resolve from retrieval.
- [x] Grade through the existing public grader. Required evidence must all be present, wrong/foreign sources zero, invalid/missing zero; preserve all previous passing controls. Report task families separately from repeated conditions.
- [x] If the profile passes, stop: no memory algorithm change is justified by this gap. If it fails, send only those named cases to Task 3.

**Executed:** unchanged source conditions24/24, foreign0, invalid0; all selected items episode fallback with semantic provider initialized. Existing temporal8/8 and source-authority4/4 pass in their original regex/disabled profiles. First coordinator protocol-invalid capture retained separately.

**Exit:** a bounded result for the intended configuration; no claim of global accuracy or independent benefit.

### Task 3: Repair only the stage proven responsible for a memory-task failure

**Why:** source recall failures, final reader failures and label mismatches require different remedies. Applying a NER change to an already-delivered source is unlikely to fix the decision and can introduce identity regressions.

**Files:** public regressions in `crates/eval-harness/tests/memory_source_recall.rs`; only the proven owner among `crates/memory-mcp/src/knowledge/entity_extraction/anno.rs`, `knowledge/entity_resolution.rs`, `memory/episode_context_store.rs`, `memory/retrieval/pipeline.rs`, `memory/retrieval/budget.rs`, or shipped skill instructions. Existing owner APIs and narrow ports remain the seams.

**Interfaces and acceptance:** ingested episode/observed extraction → actual candidate → selected evidence → packaged response → final source-bound decision. Original source text is the oracle. One failure, one owning boundary, one RED→GREEN cycle.

- [ ] If source membership never forms, assert the independently expected source/identity outcome through public ingest/extract/recall; record raw candidate, admission and resolve. Repair only the proven phase; retain quantities, legitimate numeric names, aliases and explicit manual resolve.
- [x] If the source forms but is not retrieved, assert that exact source survives the registered query with foreign-source, access and time negatives. Repair candidate generation or ranking only after observing where it disappears. See the [public retrieval checks](../../evals/ALIAS_BINDING_FOLLOWUP_2026-12-09.md#alias-and-attribute-retrieval-through-the-public-cli) added on 10 December.
- [ ] If selected evidence is clipped/lost, assert all required items under the same budget, plus one-item/partial/continuation boundaries. Repair packaging; never raise limits to turn a failure green.
- [ ] If sufficient sources are delivered but final status/value is wrong, keep the memory pipeline unchanged. Add wrong-value/unit/source/status/snapshot controls to the evaluator, then correct only the demonstrated reader/skill contract. An additive typed evidence field requires a concrete ambiguity and public contract tests; do not add duplicate status fields speculatively.
- [x] Run the smallest public regression, unchanged source/temporal gates and required checks. A new native model qualification is warranted only by a real participant/contract change, once with frozen acceptance; no unrelated full benchmark expansion.

**Exit:** original public failure fixed with no registered losses, or a documented reader failure that does not justify a memory-code change. Historical raw NER types 16/20 are not a standalone repair gate.

**Initial LM Studio result:** the reader failed the JSON action contract before any reader-initiated memory operation; native fixture preparation did invoke memory and is not reader completion evidence. Intended-profile source24/24, temporal8/8 and authority4/4 passed. The conditional memory repairs above were not triggered. Reader/action-format compatibility is the named follow-up; no parser relaxation, model optimization or speculative production change was made.

### Task 4: Separate production-data repair and independent benefit from synthetic qualification

**Why:** the numeric resolver prevents new fuzzy collisions; it does not prove old data is clean. Likewise, development source/reader passes do not prove memory helps on independent tasks.

**Files:** existing operational backup/restore evidence, D2 section of the original plan, source-outcome reports and the existing paired-benefit design. No migration/data rewrite is authorized by this task.

- [x] Locate an attested old-data snapshot and exact deployed versions/configurations with comparable windows. Validate source and acquisition history before using it. If absent, list the missing inputs; never manufacture a production comparison from fixtures.
- [ ] Audit numeric canonical names and explicit aliases read-only on a consistent clone. Classify intentional aliases separately from accidental fuzzy merges. No automatic split, deletion or relabeling.
- [ ] Only if real collisions exist, design a reversible source-preserving correction and obtain required migration approval before implementation. Acceptance preserves facts, provenance, audit history and authorized aliases.
- [x] Consider independent paired benefit only after Task 1 and intended-profile qualification, eligible D2 evidence and independent task-family review. Reuse existing power/registration rules; development conditions are not independent samples. C2 remains NO_GO until admission is actually supported.

**Executed:** local evidence admission is UNMEASURED; required snapshot/artifact/configuration/windows/sample inputs are listed in the current record. The clone inventory and conditional repair are not eligible and remain unmeasured. C2 NO_GO; no production writes.

**Exit:** attested production findings or explicitly unmeasured obligations. This task cannot retroactively change the scores or verdict of Task 1.

**Subsequent execution update — 9 December 2026:** The user-authorized native
reader diagnostic exposed a missing alias-to-canonical evidence binding. A
public RED→GREEN repair addressed that specific packaging ambiguity and the
unchanged source/temporal/authority gates passed. The one post-repair native
reader diagnostic failed both acceptance thresholds and is not equivalent to
the fixed-JSON participant qualification. The complete evidence and limitations
are in the [follow-up report](../../evals/ALIAS_BINDING_FOLLOWUP_2026-12-09.md).
The original Task 1 result, D2 UNMEASURED and C2 NO_GO remain unchanged.

**10 December follow-up.** The [reader and host repair record](../../evals/ALIAS_BINDING_FOLLOWUP_2026-12-09.md#reader-and-host-repairs--10-december-2026)
documents the final product checks (24/24 source, 8/8 temporal, 4/4 authority)
and the native reader verdict (5/6 regression, 0/6 fresh). Five of the six
current fresh conditions reached the deadline after provider transport errors.

**Latest execution, 10 December.** The [Codex CLI verification](../../evals/ALIAS_BINDING_FOLLOWUP_2026-12-09.md#codex-cli-verification-of-alias-retrieval)
ran all 24 conditions after correcting the source-episode explanation. The
current skill passed 3/6 regression and 1/6 fresh, against 6/6 required
in each block. Five current conditions timed out with connection errors.
Two further failures exposed an omitted CLI flag in the recall instructions.
The corrected example passed a direct CLI check after capture. Source,
temporal and authority checks passed 24/24, 8/8 and 4/4 on the reader's
binary. The native diagnostic closes with FAIL. D2 remains unmeasured and
C2 remains NO_GO.

**Method and product follow-up, 10 December.** The [LongMemEval-V2 adapter](../../../evals/longmemeval_v2/README.md)
now verifies the imported upstream revision and validates successful operations
and cohort scores. A [native scorer replay](../../../evals/results/longmemeval-protocol-and-provenance-2026-12-10/scorer-replay.json)
reproduced four deterministic judgments from archived reader output. Separately,
a public `explain` regression showed that a mismatched fact and episode could
return another source's metadata and update the wrong fact's access count.
The fix binds both operations to the selected source episode.
On the corrected binary, the frozen public checks passed 24/24 for source delivery,
8/8 for temporal recall and 4/4 for source authority. The [verification record](../../../evals/results/longmemeval-protocol-and-provenance-2026-12-10/verification.json)
links all three captures and records the Rust, adapter and upstream test results.

**Codex recovery, 10 December.** After a recorded service outage, the same
Codex CLI and model completed a live host-tool preflight. The registered
recovery run delivered all 24 answers. The current skills passed 6/6 regression
and 2/6 fresh conditions. Two fresh CLI conditions lost a previous pass.
The [blinded review and receipt audit](../../evals/ALIAS_BINDING_FOLLOWUP_2026-12-09.md#codex-cli-after-the-source-binding-repair)
close the diagnostic with FAIL. A separate public CLI check on two new
sources reproduced missed evidence for a named alias and wrong-person
evidence for the canonical name. This triggered Task 3's retrieval repair.

**Final product verification, 11 December.** Literal alias and attribute
queries, shared-source attribution, retained historical extractions and
conversation-neighborhood retrieval have public regression coverage. The
[verification record](../../../evals/results/alias-attribute-attribution-2026-12-10/final/verification.json)
records 24/24 source-delivery, 8/8 temporal and 4/4 authority cases on the
final binary, plus the required Rust and adapter checks. Four observed Codex
queries were replayed with identical source IDs and statuses. The original
Codex verdict remains FAIL, and the official LongMemEval-V2 score remains
unmeasured.
