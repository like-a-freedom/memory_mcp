# Declared identity boundary repair — 29 November 2026

Current product boundary: [source-backed memory outcomes](MEMORY_SOURCE_OUTCOMES_2026-11-29.md). The component metrics below remain unchanged diagnostics; a different NER label alone is not a memory-task failure.

The v12 Anno admission repair recovers full numeric names from explicit input-leading naming declarations, even when the raw backend returns a fragment or no detection. Ordinary prose inference is unchanged. No existing gold, threshold, backend weights or corpus source was edited.

| Check | Measured outcome |
|---|---|
| Quoted `Harbor 73` public regression | Before: `Harbor/person`; after: `Harbor 73/company` |
| Registered `7Q` public regression | Before: empty; after: `7Q/company` |
| Six exposed end-to-end declaration controls | Exact 6/6; TP7, FP0, FN0 |
| Archived detection/admission regression | 39/39 identical to v11 |
| Archived role20 | Before and after exact16/20; TP9, FP4, FN3 |
| Candidate → resolved identity and own source links | All45 final cases verified |
| Public targeted tests | 53 passed |
| Extraction end-to-end production target | 30 passed, 2 ignored |
| Workspace clippy and format | Passed |

All captures ran locally on arm64 Apple Silicon, using the explicit download-free RegexNER+HeuristicNER stack. New cases are authored, exposed development controls; they are not independent accuracy or benefit estimates. Their exact result cannot replace the failing historical denominator. Six-case capture outer4.449s, final39 outer29.571s include Cargo/build-lock overhead; neither is a performance comparison. Process deadlines180s; no retries. Normal and optimized Python replay agree.

A source review caught capitalization-based prefix admission and cross-paragraph names. The final unquoted registered grammar accepts one alphanumeric identifier and optionally one ASCII-digit component; it rejects additional words and CR/LF. Arbitrary source spellings remain available through quoted names. New tests reject embedded/negated/example/malformed declarations. The raw backend can still identify the isolated acronym NOT: the regression forbids creating `NOT 7Q` from a negating prefix, not all acronym detections. The final source review found no remaining important defects in this bounded grammar; it does not certify general NER accuracy.

Reproduce retained results without models or services:

```sh
python3 evals/results/entity-declared-boundaries-2026-11-29/replay.py
python3 -O evals/results/entity-declared-boundaries-2026-11-29/replay.py
```

The broader package run initially stopped at three FSEvents startup failures inside the sandbox (2412 passed, 3 failed, 9 ignored across completed targets). The same unchanged filesystem-watcher target passed14/14 when run directly on the authorized laptop. This is recorded as an environment-specific failure and native recovery, not silently counted as a clean first run. All126 remaining targets completed successfully within the600s external bound (229.840s elapsed), without repeating passed targets. Final distinct completed checks: 2900 passed and 50 ignored, including8 doctests; no unresolved failure. The original3 environment failures remain in the receipts.

## Remaining obligations

1. Ordinary-prose names (`3M`, `Studio 54`, `Arcade 62`) and the German common-noun false identity remain unresolved. The data localizes these to detection/boundary/type, not resolve. A contextual candidate/type decision needs independently frozen positive and negative controls before promotion; global number concatenation, lowering admission thresholds and noun/name blacklists are rejected as unsafe.
2. Fresh autonomous workflow qualification must pass source/status/time/citation/refusal and completion gates before activating any independent powered benefit study. Historical C2 remains NO_GO.
3. D2 still requires attested deployed artifacts/configuration, comparable windows with eligible denominators and an affected-row inventory. Synthetic and declaration controls cannot establish production improvement.

The overall plan remains OPEN. This report establishes a bounded functional repair and observed regression preservation, not a claim of complete extraction correctness.

## Contextual-default decision after delegated architecture review

The subsequent [frozen contextual qualification](../../evals/results/contextual-ner-qualification-2026-11-29/README.md) rejects all four observed participants. On 69 exposed development cases, Classic GLiNER returns 37 exact name sets and loses 15 of the 33 historical name-set successes; unrestricted local 1.2B returns 69 invalid responses; local 27B returns 58 exact sets, two invalid responses and loses six historical successes. A separate source-span-constrained 1.2B protocol returns 69 invalid repeated-identity cases. These are component results, not end-to-end quality or production-resource qualification. Fifteen portable diagnostic tests pass; deterministic replay preserves every invalid and historical loss.

The user delegated the architecture choice. The resulting decision is to retain the current explicit download-free Anno default, rather than make unqualified mandatory weights a deployment requirement. The earlier proposed contextual-default direction is withdrawn. This resolves the product-choice question but does not repair the four ordinary-prose failures or close the remaining plan. No dependency, production backend/default, gold or admission threshold changed in that qualification slice.
