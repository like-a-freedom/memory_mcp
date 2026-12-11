# Source-grounded memory outcome gate

Status: implemented for the bounded development profile; broader memory-quality plan remains open.

## Decision

Following the user's explicit correction, grade agent-visible memory behavior rather than treating one NER label inventory as the product goal. Preserve component observations and frozen gold as diagnostics. Do not introduce a heavier default to satisfy a component label when usable memory evidence already exists.

## Contract

Exercise public ingest, extract, recall and resolve. Competing episodes share one fresh database per source profile. The independently supplied registration maps questions to required original source sentences. A successful recall returns the required evidence from its actual source episode, with no invented/foreign quote. Labels, entity counts, internal identifiers and permitted retrieval paths do not define success. Resolve must preserve one canonical identity across type changes and distinguish different numeric identity components unless an explicit alias authorizes a match.

All scheduled reads remain in the denominator. Missing/failed/malformed calls are invalid, not successes. Quality failures and execution faults are separate. Bound public calls and the outer capture; retain failed attempts. Record valid time and the read boundary. Transaction time is server-owned: never backdate it through the legacy ignored input. Frozen-journal replay is deterministic; a timeless native fixture requires a separately qualified clock boundary. Registration and journal are separate inputs; reject schedule mismatch and duplicate/rebound observations.

## Implementation boundaries

Production changes belong to retrieval admission/candidate budgeting and entity resolution, not transport, NER weights or a shared new service. Recognize bounded grammatical verification/measurement forms without target-name or predicate lists. Keep temporal, subject, reference and budget constraints. Existing explicit aliases remain authoritative. No migration or silent rewrite of stored identities.

The private harness has thirteen active public integration regressions, one explicit ignored observation fixture, and a stdlib-only replay grader. Do not introduce model-host dependencies or another general-purpose framework. The observer is development instrumentation; the required source sentence oracle is deliberately restricted to these short literal tasks.

## Acceptance and non-goals

Require captured RED→GREEN behavior, unchanged registrations, distractor and counterexample coverage, original invalid denominator, scoped harness tests, required workspace clippy and fmt. Preserve original failed full-suite logs and distinguish environment failures from successful isolated checks.

Evidence availability is a partial product outcome. It does not prove final reader semantic accuracy, autonomous completion, general language coverage, latency superiority or independent memory benefit. Exposed query variants and source profiles are correlated conditions, not independent samples. See [measured results and outstanding gates](../../evals/MEMORY_SOURCE_OUTCOMES_2026-11-29.md).

## Entity-linked extension

Public extraction membership is usable source evidence even when extraction yields no canonical fact. An explicitly resolved bare/profile entity query may retrieve the latest visible membership projection and its original episode. It must not promote that membership into a current-state or arbitrary attribute answer. Keep access, time, source provenance and response limits. Multiple sources remain distinct; graph traversal must reach actual independently extracted neighbor evidence. See [qualification and limits](../../evals/MEMORY_ENTITY_LINKS_2026-11-29.md).
