# Memory evaluation readiness — 30 November 2026

On 10 December, the [Codex CLI recovery capture](ALIAS_BINDING_FOLLOWUP_2026-12-09.md#codex-cli-after-the-source-binding-repair)
with `gpt-6-luna` delivered 24/24 answers. The current skill versions passed
6/6 regression and 2/6 fresh conditions. The registered workflow gate failed.
The [bounded stage closure](MEMORY_QUALITY_STAGE_CLOSURE_2026-12-09.md)
records the earlier LM Studio qualification. The November 30 details below
describe the original evaluation.

On the subsequent product build, 12/12 CLI queries passed across single-person
and shared notes. The CLI also recovered a [previously persisted source](../../evals/results/alias-attribute-attribution-2026-12-10/final/historical-store.json)
through the alias after upgrading the binary. The same four MCP queries from
the Codex capture returned the same sources on this build.
The [final checks](../../evals/results/alias-attribute-attribution-2026-12-10/final/verification.json)
passed 24/24 source-delivery, 8/8 temporal and 4/4 source-authority cases.
The autonomous Codex result above was measured before the subsequent product
repairs. The replay checked source IDs and statuses without another model run.

Status: execution incomplete; no production-readiness or complete autonomous-qualification claim. This report distinguishes current executed checks, historical bounded measurements, and unknowns. It supersedes the execution-status paragraphs in the older cost report; it does not overwrite their evidence.

## Current checks and execution

The native binary changed externally overnight from 2.1.3 to 2.1.4. New frozen registrations differ only in `binary_sha256` after JSON normalization; cases, skills, model, budgets and acceptance criteria are unchanged. The earlier registration correctly rejects the new binary. No memory algorithm, weights, dependency, migration or MCP surface was changed in this stage.

Current model-free verification: 99 workflow/transport/admission tests and 11 source-outcome grader tests passed. Ten admission tests have retained RED→GREEN evidence: known cargo metadata/version queries are not builds; cargo test/build/check/clippy, actual compilers and unknown cargo aliases still block inference. Native sampling retains only PID, executable and fixed command category, never process arguments. Sampling does not prove absence of activity wholly between samples.

A previous guard checked only executable names. Earlier cargo-only stops cannot retrospectively be classified as actual compilation or harmless queries; their invalid status is preserved. The corrected guard recorded actual `cargo:check`. A separate process-owner observation recorded `cargo:test` from T3 Code in `kaspersky-osmp-mcp`, proving an external workload remains active. No foreign process was stopped.

Execution attempts are retained under `evals/paired/compact-explain-workflow-2026-11-29/`:

| Attempt | Binary | Complete regression records | Fresh records | Disposition |
|---|---|---:|---:|---|
| Initial admission | 2.1.3 | 0 | 0 | No scored calls; external activity |
| Root capture | 2.1.3 | 9/12 | 0/12 | Invalid environment; 24-condition denominator retained |
| `qualified-run` | 2.1.3 | 2/12 | 0/12 | Invalid environment |
| `native-2026-11-30` | old registration | 0 | 0 | Binary identity rejected before inference |
| `current-native-2026-11-30` | 2.1.4 | 11/12 | 0/12 | Invalid environment; never reported as 11/12 accuracy |
| `admission-corrected-2026-11-30` | 2.1.4 | 0/12 | 0/12 | Actual cargo check appeared; owned runtime cleaned |
| `terminal-native-2026-11-30` | 2.1.4 | pending | pending | Waiting for 180 seconds without real builds |

There is no best-trial selection across these attempts. An interrupted or absent final answer cannot become success. Native captures use local offline MLX, not LM Studio service or remote inference. The generic harness and deterministic replays do not depend on MLX. Limits remain 20 seconds/call, 60 seconds/case, 9 turns, 384 output tokens, temperature zero and zero retries. Each complete block requires current 6/6 with no matched previous pass lost. Correct operations alone do not satisfy final source/value/status/time requirements.

## What is established about memory

| Evidence | Supported conclusion | Limit |
|---|---|---|
| Historical public source slice 24/24, previously 14/24 | The repaired pipeline delivers the registered source evidence, including numeric-identity controls | Exposed conditions share four source families; no independent population estimate |
| Historical public source regressions, now 16 tests including minimal explain | Alias-linked episodes, source boundaries, missing attributes, source/fact distinction and false supplied quotes have executable contracts | Last full native harness 999 passed/28 ignored predates this stage's final check; not claimed as a fresh 2.1.4 run |
| Historical temporal/authority slice 8/8 | The registered deterministic correction/authority behaviors are protected | Does not establish arbitrary conflict handling or deployed-profile quality |
| Historical structured reader 68/68; extended full-history 7/7 | The bounded reader protocol can preserve values, sources and proof on its exposed tasks | Original exact-query full-history score remains 4/7; do not merge these denominators |
| Minimal selections on six manually prepared reads: 79–90% fewer serialized bytes | Whole-object regeneration is unnecessary for those explain calls | Neither generated-token savings nor end-to-end speedup follows from static bytes |

The memory design's practical strengths are recoverable source evidence when canonical extraction is absent, explicit provenance, preserved identity boundaries and time-aware reads with declared partial coverage. These are useful capabilities, not a guarantee that an autonomous agent will make the correct final decision.

## Problems and unknowns

1. **End-to-end qualification is still missing.** Complete operation receipts can coexist with an incorrect final evidence-status statement. One previous-skill answer in an interrupted attempt described a returned canonical fact as fallback. This diagnostic does not establish an error rate or prove the current skill fails.
2. **Profile coverage is narrow.** The registered workflow uses `NER_EXTRACTOR=regex`, embeddings disabled and evidence rollout. Success cannot be generalized to the default contextual extractor, semantic retrieval, production volumes or all source types.
3. **Historical evaluation protocols answer different questions.** Original exact-query 4/7 and structured-reader 7/7 remain separate. A stronger downstream reader does not prove upstream completeness, and source availability does not prove independent memory benefit.
4. **Existing erroneous numeric merges are not repaired by preventing new fuzzy collisions.** Their prevalence is unknown until a real, attested old-data snapshot is audited. Synthetic fixture recovery cannot establish production prevalence or D2 deployment comparison.
5. **There is little deadline headroom in some observed workflows.** Invalid-attempt CLI capture conditions took roughly 51–52 seconds within a 60-second budget. This is a diagnostic reliability warning, not an admitted latency estimate or a reason to increase limits.
6. **NER inventory mismatches are component diagnostics.** Historical names 18/20 and types 16/20 are not memory-answer accuracy. Replacing the default model or adding brand/verb exceptions without a failed memory outcome is not justified.

## Next decision

Finish one complete clean two-block execution, review every final answer against its own public receipts, replay grades and verify accounting/hashes, then run the scoped native checks after model cleanup. If the candidate fails, report the failure and localize it; do not start optimization or an unchanged retry-to-pass loop. The next memory changes must follow the measured boundary, as specified in the follow-up plan. D2 attested deployment evidence and independent benefit remain unmeasured; C2 stays NO_GO.
