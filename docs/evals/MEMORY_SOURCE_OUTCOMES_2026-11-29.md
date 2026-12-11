# Source-backed memory outcomes — 29 November 2026

Later entity-linked work: [new public read regressions, rejected autonomous capture and remaining actions](MEMORY_ENTITY_LINKS_2026-11-29.md). The measurements below retain their original capture scope.


## Finding and acceptance boundary

The task is agent memory, not a fixed NER inventory. A missing entity or different type is diagnostic unless it causes an observable loss of source evidence, an incorrect identity merge, or a wrong memory answer. No new NER backend, weights, dependency, type override or target-name whitelist was introduced by this repair. Frozen extraction gold and its historical failures remain unchanged.

The new gate exercises public ingest → extract → assemble_context with competing sources in the same fresh database. A deterministic, separately supplied oracle checks that the returned context contains the required original evidence from its actual ingestion episode; every returned quote must occur in its own source. Empty contexts, foreign episodes and modified names fail. Different NER types, retrieval routes and content paraphrases can pass when source evidence is preserved. This gate measures evidence availability, **not** semantic correctness of every generated content field, final reader answers, refusal accuracy, or independent agent benefit.

## Observed results

All captures ran locally on Apple Silicon, without LM Studio, remote inference or API keys. The service profile uses shipped Anno, disabled embeddings and evidence claims. No direct database seeding.

| Frozen development protocol | Before | After | Interpretation |
|---|---:|---:|---|
| Exact-name queries, budget 500 | 8/8 | not repeated as a separate experiment | Required episodes were already accessible despite NER inventory failures |
| Natural/verification/name queries, budget 1 | 14/24 | 24/24 | Ten evidence-availability failures repaired; zero invalid calls |
| New authored controls: other names, verbs and SI units | — | 8/8 | Local generalization controls, not independent population qualification |
| Public behavioral regressions | RED captured | 6/6 | Source verification, false premise evidence, numeric isolation, measurement and resolve contracts |
| Portable grader adversarial controls | RED captured for missing/malformed paths | 11/11 | Original denominator, missing observations, source binding and permitted alternatives |

The 24 conditions are **four source families × three question forms × two source types** (`document`, `agent_note`), not 24 independent tasks. The eight additional conditions are four newly authored families × two source types. Both sets are exposed development evidence. There is no significance, statistical power, population-accuracy or independent-benefit claim.

For the original same-day v2 captures, recall median was 12.566 → 12.540 ms; maximum 25.180 → 25.998 ms. The final code recapture also passed 24/24 with zero invalid calls, but its median/max were 22.267/48.521 ms while the broad production suite ran concurrently. These single-run timings exclude compilation and are descriptive; differing host load prevents an acceleration or latency non-regression claim. Native capture v2 uses current read time. A separate attempted v3 snapshot yielded 0/24 because its read cutoff precedes actual server transaction time: the legacy `t_ingested` input is intentionally ignored. This is a rejected fixture design, not 24 newly demonstrated memory defects. Replay of frozen journals is deterministic; timeless native recapture has not been qualified.

## Verification

Native production suite: 2894 passed, 51 ignored, zero failures. Full eval-harness: 989 passed, 28 ignored, zero failures. Workspace clippy with the required feature set, fmt and diff checks passed. The first production attempt failed at three FSEvents sandbox startup checks; the separate 14/14 target and subsequent complete native suite passed. All original logs are retained. Seven archived capture grades reproduce identically with normal and optimized Python, including failed candidates and the rejected historical snapshot fixture.

## Root causes and repairs

1. **Predicate agreement was incorrectly required for evidence retrieval.** A named verification question could fail to retrieve the correct source when the questioned wording was absent or contradicted it. A bounded English polar-question path now permits exact-reference evidence while preserving temporal, reference, subject and preference restrictions. Retrieving a source does not establish the proposed predicate.
2. **A measured quantity was interpreted as part of an identity.** `Wiegt das Gerät 19 kg?` could constrain candidate fetch to 19 or bind a similarly worded distractor. SI symbols delimit measurements, and the bounded German verb-first measurement form fetches by its nominal subject, then checks source-subject continuity. Both the requested and source values remain intact. This is explicit grammar, not a device/name/verb blacklist.
3. **Fuzzy resolution erased numeric identity differences.** Public resolve merged `Arcade 62` and `Arcade 63`. Automatic fuzzy matching now requires identical numeric components. Exact canonical names and explicit aliases remain authoritative; label changes alone do not split one canonical identity.

The initial numeric-subject repairs failed: one selected the distractor, another returned empty context. Their journals/logs are retained. Acceptance uses the final source-candidate repair, not the best retry of unchanged code.

## Limits and remaining work

- Grammar qualification is bounded: English single-reference polar questions and German article + nominal subject + finite number + SI base/prefix symbol. Arbitrary multilingual phrasing, derived units and conversation `source_context` profiles are not qualified here. Extend only from an observed memory-task failure with public regression and distractor controls.
- Existing persisted erroneous merges/aliases are not rewritten. An audit and explicit remediation policy are required before claiming old databases repaired.
- Raw NER ordinary-prose metrics remain historical component diagnostics (typed 16/20, names 18/20 in the existing report). These repairs do not claim that all four raw labels/spans are fixed.
- Full production testing encountered three FSEvents startup failures inside the file sandbox. The isolated native rerun passed all 14 fs-watch cases. Inspect `checks.json` and native rerun logs; a failed full run is never reported as a green full suite.
- Fresh autonomous workflow qualification, D2 attested old-database/deployed-version comparison, and independent benefit remain open. C2 remains NO_GO. Older reader 68/68 and seven-history results are historical, not rerun by this experiment.

## Follow-up action plan

1. Keep these six public regressions in the normal harness and the portable grader controls in the local fast loop. Use immutable registrations and new output paths; score failures and invalid observations separately.
2. Run a small prospective memory-task set through the actual deployed configuration (embeddings, conversation sources, explicit temporal snapshots). Pre-register source/value/identity failures and costs, not NER type equality. Include entity-linked follow-up recall across multiple episodes, a later correction, a nearby numeric identity and an unavailable-source negative control. This checks whether missing NER candidates affect useful graph/fact retrieval even when episode fallback succeeds. Add only failures that affect decisions to the repair queue.
3. Audit persisted numeric-name collisions without changing data. Classify explicit aliases versus accidental fuzzy merges; specify a reversible, source-preserving repair only if real collisions exist.
4. On fresh autonomous tasks, measure evidence delivery, reader consumption, value/source correctness and completion separately, with resource deadlines and no best-attempt selection. Reuse the existing reader/workflow machinery rather than adding another model-specific runner.
5. Admit an independent paired-benefit study only after task qualification and D2 evidence are available. Preserve historical NO_GO and disclosed development results; do not turn exposed 24/24 into a claim of general memory improvement.

## Reproduction and research

Artifacts: [immutable registrations, journals, grades and checks](../../evals/results/memory-identity-outcomes-2026-11-29/). Usage: [portable outcome grader](../../evals/memory_outcomes/README.md).

The user-requested Keenable search and primary-page fetch informed outcome-based grading, deterministic graders, valid alternative paths, explicit missing trials, and the distinction between task families and repeated trials. These practices are described in [Anthropic: Demystifying evals for AI agents](https://www.anthropic.com/research/demystifying-evals-for-ai-agents). The research receipt records the fetched source hash and adopted methods. Guidance motivates the design; the local measurements above establish this project's bounded result.
