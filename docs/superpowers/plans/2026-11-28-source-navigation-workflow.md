# Source Navigation Workflow Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement inline. Keep the full memory-quality goal active beyond this slice.

**Latest29-Nov2026:** V21 qualifies unchanged68/68/no49loss and seven histories7/7 extended/value/source/proof/presentation; original exact4/7 remains separate. Compact JSON meets registered15% binder-token reduction with19.26% actual saving. Outer latency worsens; broader extraction/agent/D2/benefit tasks remain open. See [current report](../../evals/SOURCE_BINDING_QUALIFICATION_2026-11-29.md). Older dated results below remain historical.

**Goal:** Replace unreliable implicit structural reasoning with an auditable model-selected query executed on delivered sources, without changing old truth or claiming general memory benefit.

**Architecture:** `source_navigation.navigate(delivered_items, query)` is a read-only source capability. `navigation_workflow` owns query prompts, actual application execution and receipt verification. Existing reader freeze/capture/classify own registration, model calls and separate outcome grading; archives replay without live code or weights.

**Tech Stack:** Python stdlib; optional existing MLX native local profile only for inference. No dependencies, migrations, public MCP tools or defaults change.

**Spec:** ../specs/2026-11-28-source-navigation-workflow-design.md

## Global constraints

- Evals only on local native Apple Silicon. No LM Studio service or remote inference.
- Preserve old56 sources/questions/gold and every prior score; new traversal12/ordered2 remain conjunctive.
- Strict68/68, no lost previous49, source/proof68/68, complete fault-free accounting; zero retries,256 completion tokens,60s/request,1800s outer process bound.
- Product execution cannot read truth, question IDs or natural-language questions. The workflow adapter uses the question ID only to bind source handles; the capability receives only sources and query.
- A green component is not model-workflow qualification. A failed native candidate is retained and rejected, with no repetition until green.

## Review focus

1. A different matching scope can hide an unobserved conflicting anchor; partial must dominate local agreement.
2. Attribute-looking accessible names are data; only parsed attributes can establish virtualization.
3. Same-level, recursive and list-item traversals must stay distinct, including nested opacity and row completeness.
4. A correct-looking answer without a retained action must fail; grading must not complete omitted work.
5. New transitive modules and executor identity must be frozen and replayed from archives; live module fallback is forbidden.

## Task 1: source-only navigation capability

Files: `evals/longmemeval_v2/source_navigation.py`, `test_source_navigation.py`.

- [x] Public closed-end literal RED→GREEN; implement known/absent/unknown without corpus imports.
- [x] One vertical cycle each: reject unregistered operations; virtualized scope; ordered enumeration with multiplicity; node count; recursive traversal; recursive virtualization; immediate node versus matching role; list rows; count without names; unresolved second scope; quoted attribute-like name; virtualized row.
- [x] Add independent controls for consistent/conflicting anchors, clipping, scope/role separation, Unicode and immutable input.
- [x] Run `python3 -B -m unittest evals.longmemeval_v2.test_source_navigation`.
- [x] Apply one final critical-review fix pass through public RED→GREEN controls; do not claim semantic completeness from this finite suite.

## Task 2: executable workflow and archived replay

Files: `navigation_workflow.py`, new NAVIGATION_VARIANT branches in `reader_protocol.py`, optional archived modules in `reader_replay.py`, and `test_navigation_workflow.py`.

- [x] Prompt contract RED→GREEN through `protocol_messages`, preserving old variant prompts.
- [x] `freeze` RED→GREEN pins executor/workflow and question-scoped source catalog; validates existing support oracle before inference.
- [x] Controlled `capture` RED→GREEN: model emits query/sources, application executes before report, retains raw model reply and execution receipt. Execution uses ALL delivered items; selective evidence cannot hide conflicting scopes.
- [x] Identity tamper RED→GREEN before model invocation. Correct answer without action is rejected.
- [x] Optimized-Python CLI archived preflight RED→GREEN without weights or live module fallback.
- [x] Apply review findings: exact grader-only task intent, between/prose coverage, request-bound actual reply and finish reason, source completeness and type-sensitive receipt controls. Affected portable suite: 184 passing tests.
- [x] Register reviewed task intent for every one of the unchanged 68 cases before model inference; original-label-preservation.json verifies all original answer/proof fields. Oracle-assisted feasibility controls68/68 are explicitly separate from participant results.

## Task 3: single prospective native qualification

Existing source cohorts: source-tree-qualification/shared40 and fresh16, plus reader-traversal-v2. Reuse exact sources/questions/gold and fixed previous reports; copy artifacts into a NEW capture root. No old capture is overwritten.

- [x] Complete one fresh review before inference; fix Important/Critical once through TDD, then run the full affected portable suite (184 passing).
- [x] Freeze all transitive archives, registration/catalog/prompt hashes, model bundle, ordered controls and complete68 schedule. Optimized-Python archived preflight validates68/ordered2. Pre-inference portable suite187 passing.
- [x] Launch `native_reader_capture` through `process_deadline --seconds 1800`, with the expected acceptance SHA; preserve starts/terminals, cleanup and failures. Initial sandbox startup failed before requests; identical frozen candidate running with local Metal GPU access under native-capture/.
- [x] Replay and grade: FAIL31/68, values43/68, source/proof64/68, ordered2/2; old56=25/56 versus49/56,24 lost. Native675.474s, complete transport accounting,4 reader envelope faults. Full-history NOT_ACTIVATED. Candidate rejected, no repeats. Detailed failure-analysis.json separates32 source-handle/node-name confusions and1 correct-value/exact-intent mismatch.

## Task 4: complete original scope

- [x] Only after qualification activate the seven frozen full histories under their existing gate. Compare evidence, exact answers and measured cost without attributing workflow/runtime changes to memory quality. Completed by separately registered v20/v21 qualification; historical failed arms remain FAIL, original exact4/7 is not relabeled.
- [ ] Resume full-goal C1/C2/C3/D2 and approved historical inventory audit. Do not infer these from a green navigation component.
- [ ] Appropriate regression checks and final whole-goal critical review before shipping. Existing user instruction keeps plans until implementation, testing and acceptance; do not delete this plan prematurely.

## Measured failure boundary; next reader repair

The completed candidate is FAIL31/68, not awaiting another attempt. Failure-analysis records32 source-provenance-handle / node-accessible-name confusions,4 malformed query envelopes and1 query-intent mismatch. The next change must separate these namespaces in the public action contract; a provenance handle identifies a delivered item, while a node label identifies an element inside it. A missing node label must remain expressible, so enumerating only observed node handles is insufficient. A strict schema must retain the query/sources envelope and reject, rather than silently repair, malformed replies. Keep all-occurrence agreement, empty/clipped-scope distinctions and independent source coverage.

Before native inference: public negative controls for item handles used as node labels, missing anchors, repeated labels across items, malformed envelopes and unchanged historical replay; freeze the new version, labels and acceptable whole queries prospectively. Do not retroactively replace the failed capture's exact-intent score: one case had the right answer/proof with a different traversal, so legitimate semantic alternatives require prospective review rather than an after-the-fact pass. No new candidate has been qualified yet; full7 and C2 remain gated.


V2 terminal result: sole registered68-call native capture complete; strict51/68 FAIL, value61/68, source/proof66/68, ordered2/2. Previous49 successes:8 lost/4 gained, old56=45. Runtime/accounting68/68 complete, process555.032s, no inference faults; worker reaped. Model-free archived replay confirms outcomes. No source/node-handle confusion observed; remaining2 fenced replies,1 traversal,5 relation,9 target-role-only intent mismatches (correct value/proof). Preserve current scores; prospectively audit intent semantics and qualify structured-generation/reasoning before another full capture, without rerunning v2 until green or weakening acceptance. Full7 NOT_ACTIVATED, C2 NO_GO. Evidence: evals/longmemeval_v2/results/2026-11-28-navigation-labels-workflow.

## Target-role semantic audit completed

- [x] Add grader-only per-observation diagnosis and public model-free CLI, preserving frozen grades and default navigator results.
- [x] Verify runtime and every journal before diagnosis; public missing-terminal RED→GREEN and altered-reply negative control.
- [x] Replay actual68:45 exact,6 direct,7 source-equivalent,2 indeterminate,6 different intent,2 not executed; original strict51/68 FAIL unchanged. See results/2026-11-28-navigation-intent-audit.
- [x] Register and qualify the next reader repair for6 operation/traversal/relation errors and2 invalid JSON outputs. Neither7 proved alternatives nor2 indeterminate outcomes authorize retroactive score changes or gate relaxation. Completed by separately registered v20/v21 qualification; historical failed arms remain FAIL, original exact4/7 is not relabeled.

## V3 bounded repair of contradictory relation instructions

- [x] Diagnose all6 operation/relation mistakes against actual question, executed query and frozen intended query. Five use role-filtered order; v2 instruction incorrectly requires explicit skip wording.
- [x] Public `freeze`/`capture` RED→GREEN registers source-query-relations-v3 and executes next_matching without answer repair. Keep historical variants unchanged.
- [x] Run public negative relation control and historical prompt/replay compatibility; fresh scoped review findings fixed through public RED→GREEN,136 historical prompts/grades unchanged.
- [x] Sole12-case pilot terminal11/12 FAIL; independently verified8 overspecified target-role annotations corrected in a separate truth revision. Existing-reply replay12/12 is post-hoc measurement calibration only. Documented prospective full68 admission ruling replaces defective pilot measurement, without declaring the failed pilot passed.

## V3 full qualification and applicability follow-up

- [x] Sole frozen full68 completed locally: strict46/68, value66/68, source/proof67/68, ordered2/2, old56=37/56,15 prior successes lost. Candidate rejected, all68 transport terminals complete, native worker reaped, outer612.142s. Archive and replay retained under navigation-relations-qualification; no full7/C2 activation.
- [x] Inventory exact full7 sources without inference: relevant anonymous scopes and unclosed customer main areas expose a capability gap. Record this before another expensive run.
- [x] First anonymous-scope opt-in through public RED→GREEN;5 durable controls plus71 affected tests pass. Fresh scoped review0 Critical/Important/Minor, plus7 supplemental controls. Default/existing variants unchanged; clipping/conflict handling retained.
- [x] Design and qualify unambiguous anonymous-scope/bounded-region selection against actual7 plus independent counterfactuals, before participant activation. Merely permitting empty labels does not close this. Completed by separately registered v20/v21 qualification; historical failed arms remain FAIL, original exact4/7 is not relabeled.
- [x] Resolve model query-intent selection errors under an applicable, reviewed interface; register a materially changed candidate only after deterministic feasibility and cost justification. Do not repeat failed v3 or relax68/no-loss gates. Completed by separately registered v20/v21 qualification; historical failed arms remain FAIL, original exact4/7 is not relabeled.

## Explicit observed-region capability

- [x] Public RED→GREEN for closed anonymous list selected by an observed member.
- [x] Public RED→GREEN for a unique inclusive bounded interval inside a clipped main; original whole-scope mode stays UNKNOWN.
- [x] Counterfactual source controls: mixed roles, conflicting regions across items, matching clipped region, missing/reversed/duplicate bounds, opacity, indentation, unparsed gaps, and empty/invalid selectors.20 durable region cases;96 affected portable controls pass.
- [x] Model-free actual7 feasibility with literal queries/expected outputs independently reviewed against sources;7/7 component applicability,0 participant calls.
- [x] One fresh scoped review0 Critical/1 Important/0 Minor; malformed-row discriminator-loss regression RED→GREEN,96 affected tests pass;179 actual old query results unchanged. No re-review. A registered model workflow addressing actual intent-selection failures at justified cost remains pending.

## Atomic operator workflow slice

Uses the approved public protocol/capture/grade seams and the source-only executor. No commit or model run in this slice; current dirty master is retained.

- [x] Public capture test RED: next_button skips a sibling link and retains canonical next_matching query.
- [x] Add focused navigation_operators.py syntax adapter; wire opt-in source-query-operators-v4 through prompt, capture, classify and freeze pins. Preserve old variants.
- [x] Public tests: adjacency differs, wrong-intent equal answer fails, malformed/conflicting fields fail, region bounds/contains survive, direct route stays graded, receipt mutation fails.
- [x] Verify old registered prompt bytes unchanged; run affected portable tests and actual179-query compatibility.
- [x] One fresh review of this slice; one RED→GREEN fix pass as needed. Record evidence before any participant capture.
- [x] Separately register a justified-cost semantic-selection diagnostic; do not infer full68/full7/C1/C2 qualification from component tests.

Atomic diagnostic terminal7/12 FAIL: see 2026-11-28-atomic-operator-pilot-native. All4 prior successes retained but5 semantic mismatches remain; no full68/full7 activation. Prior sandbox startup0-request fault and separately registered unchanged direct-native recovery retained. Repeated syntax/prompt edits alone are not an established fix.

## Question-only diagnostic after rejected atomic arm

- [x] Public message/classification RED→GREEN: right value cannot substitute for the reviewed operator; source-dependent traversal excluded after review. Model input is only question plus public contract.
- [x] Freeze the same12 original questions with independently reviewed question-only operator labels; pin exact prompts/driver/modules/model,600s outer bound and5s cleanup grace before inference. Original source-aware gold unchanged.
- [x] One fresh review of the diagnostic/preflight and separate question-only annotation review, then one actual local12-request capture with all actual replies/faults/cleanup retained. No retries or automatic full68 activation.
- [x] Publish FAIL10/12 (faults0,33.905s) and retained actual evidence; require12/12 before specifying an end-to-end two-stage workflow. A failure stops this hypothesis and leaves full goal open.

## Question-only review correction (supersedes earlier pair diagnostic)

The initial source-free operator+traversal design is rejected before inference: tree representation cannot be inferred from the question. The replacement measures operator only, with separate reviewed question-only labels (generic item remains node) and a public global immediate-follows convention. Original source-aware gold/strict68 remain unchanged. Eighteen public TDD controls pass. Worker deliberate SIGTERM, exact watchdog limits, terminal mirrors and actual token accounting are checked. Registration and the sole local capture live under `evals/longmemeval_v2/results/2026-11-28-question-operator-diagnostic/`. A component result cannot close full workflow/whole goal.

Full portable reader suite:350 discovered,339 passed,11 skipped,12.425s. Standard unittest discovery cannot import the namespace start directory; explicit module-name loading runs the same test files. No skipped case is counted as passed. `git diff --check` passes. No new Rust edits in this diagnostic slice; previous Rust clippy result is not a fresh qualification of unrelated concurrent edits.
