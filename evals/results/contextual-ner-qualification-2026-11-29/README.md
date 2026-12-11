# Contextual extraction default qualification — 29 November 2026

Decision: **REJECT DEFAULT PROMOTION for every observed participant**. Keep the
current explicit, download-free Anno default. The user's architecture delegation
resolves the earlier product-choice question; no further approval of that choice
is required. It does not establish an eligible replacement model.

All inference was offline, directly on native Apple Silicon. MLX loaded existing
local weights; LM Studio's service, Codex inference, remote inference and model
output repair were not used. Weight paths happen to reside in an LM Studio cache;
that application is not a runtime dependency of capture or deterministic replay.
The Python inference environment was temporary, not a Cargo/project dependency.

## Frozen inputs and results

The unchanged 39 historical cases, six exposed declaration controls and 24 new
primary-authored controls were frozen before candidate calls. These are exposed
development data, not independent population accuracy or causal benefit evidence.
Registrations pin sources, model bundles and capture code. The small/large pair
was registered together before inference; the large diagnostic was conditional on
small failing. The subsequent finite-format diagnostic has a separate registration.
It is not an independent holdout or a retry of the original protocol. The finite
experiment also changes output cardinality to iterative selection; it is not a
causal ablation isolating syntax alone. Its prompt appends a protocol override
to the original extraction instructions, so protocol sensitivity remains a
possible cause; these results do not prove that the model cannot perform NER.

| Participant | Exact name sets /69 | Invalid cases /69 | Losses of 33 previously correct name sets /39 | Process wall time |
|---|---:|---:|---:|---:|
| Classic multilingual GLiNER, standard labels, threshold .5 | 37 | 0 | 15 | 27.864s |
| LFM2.5-1.2B, unrestricted strict JSON | 0 | 69 | 33 | 14.175s |
| Qwen3.8-27B, unrestricted strict JSON | 58 | 2 | 6 | 124.154s |
| LFM2.5-1.2B, all-source-span finite grammar | 0 | 69 | 33 | 26.724s |

These are **component name-set** scores, not typed extraction, persistence,
resolve, source-link, production latency, or reader scores. A completed process
is not a passed case. Invalid responses fail the entire case even if an empty
partial output would coincide with empty gold. Duplicate entities are not
collapsed into correct sets. The historical Anno comparison covers only its
recorded 39 cases (33 exact); no invented Anno denominator of 69 is used.

The finite grammar keeps every contiguous source word interval and every one of
five entity types selectable, including quantities, common words and incorrect
partial names. `null` is always available. It excludes only output syntax and
out-of-source strings, not semantically incorrect source strings. Repeating an
identity or exhausting 16 turns invalidates the case; it does not silently drop
an entity or repair an answer. In this actual capture all 69 cases failed on
repetition, so syntax constraints alone did not qualify the compact model.

The 27B participant recovers several targeted names but introduces false metric
concepts, mistakes `3M units` for the company, loses `Das Gupta`'s prefix, omits a
leading-space German declaration and emits prose outside JSON in two negatives.
Its aggregate 58/69 therefore cannot authorize replacing the 33/39 historical
successes: six of those successes are lost. Mandatory 27B weights would also be
an unjustified new deployment requirement; CPU/RAM and end-to-end operation
budgets have not been qualified. No claim that a larger model universally fixes
these cases is supported.

The preserved `Project Cedar` / `Cedar` annotation inconsistency remains a scored
failure. No old gold was revised, no location→company remapping, union of
providers, brand/verb whitelist, threshold reduction or semantic output repair
was introduced. Author-defined venue/company conventions are finite annotation
policy, not universal facts inferred from the text.

## Reproduction and TDD receipts

From the repository root, no model or server required:

```sh
python3 -m unittest discover -s evals/results/contextual-ner-qualification-2026-11-29 -p 'test_*.py'
python3 evals/results/contextual-ner-qualification-2026-11-29/qualification.py
python3 -O evals/results/contextual-ner-qualification-2026-11-29/qualification.py
```

15 diagnostic protocol/replay tests pass after recorded RED import failures;
normal and optimized replays agree byte-for-byte. They check observable grammar
and capture contracts, not model quality. Corpus gold remains only in the
external grader; requests contain source and generic taxonomy/protocol rules.
`replayed-comparison.json` lists every failure and every historical loss.

The actual public `3M` contract reproduced a RED (empty candidates instead of
`3M`), recorded in `known-red-contract.rs.source` and `known-red-capture.log`.
It has **no GREEN**. The scratch RED source is retained as evidence rather than
added as an unconditional, permanently failing software-suite target. This is
not counted as repaired regression coverage or a passed quality gate. The same
original `legacy16:name-digits` remains failing in baseline replay.

Observer integration remains explicitly ignored/opt-in for local model capture;
it is not counted as a production passing test. This slice does not change any
production backend/default, Cargo dependency, model download, migration or gold.
Prior production-suite/clippy receipts are not a fresh verification of these
new diagnostics; no release/whole-goal completion is claimed.

## Architecture and remaining work

1. Preserve source text and exact explicit declarations as the authoritative
   deterministic path. Keep manual resolve for genuinely ambiguous identities.
   Do not silently infer a deployment requirement for heavy local weights.
2. Do not promote any current contextual candidate. A replacement needs an
   identified, portable local adapter, fail-closed readiness/resource bounds,
   source-bound results, successful component no-loss gates **and** public
   ingest→extract→resolve/source-link qualification. A model name or syntax-valid
   answer is insufficient. Existing `LlmEntityExtractor` is a callback seam, not
   a pre-qualified runtime backend.
3. Before spending on another model run, resolve the actual implementation gap
   in the existing compact LFM2-GLiNER: published weights contain the unaccounted
   `log_score_temperature`; authoritative head semantics/reference parity remain
   unavailable. Do not guess a tensor transform or claim it explains the errors.
   Separately determine whether the failed generative format/repetition contract
   warrants a different protocol; repeated prompt tuning on these exposed cases
   cannot establish independent quality.
4. Once one candidate passes, freeze genuinely new source-reviewed adversarial
   controls, qualify the full public persistence path and compare resource cost.
   Only then propose promotion or an explicitly opt-in quality profile.
5. Ordinary-prose `3M`, `Studio 54`, `Arcade 62` and German common-noun failures
   are **OPEN** in the current default. Fresh autonomous qualification, D2
   attestation/matched production denominators and independent benefit also stay
   OPEN; historical C2 remains NO_GO. These diagnostics close the architecture
   choice, not those implementation debts.
