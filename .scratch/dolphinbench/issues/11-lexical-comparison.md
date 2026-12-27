# Does ranked recall beat word overlap under the same evidence budget?
Type: task
Label: wayfinder:task
Status: resolved
Assignee: like-a-freedom
Blocked by: 04

## Question

On independent histories, compare ranked recall with the [word-overlap control](../../../docs/evals/DOLPHINBENCH_CALIBRATION.md#separate-lexical-control) over the same raw messages. Freeze expected actions and abstentions before comparing results. Include updates, withdrawals, distractors, multiple sources and no-answer cases.

Match permissions, snapshots, effective and recording times, windows, schema, descriptions, pagination, visible bytes, calls and interaction limits. Keep scoring labels out of the adapters. Stop on unequal visibility or scope leakage. Measure both search work and actor-visible cost. Do not equate complete source links with correct action.

Confirm these controls offline before freezing the live comparison. Require a new response limit for Luna and Terra. Report both directions of disagreement, ties, unresolved pairs, incorrect effects, latency and token usage.

## Answer

The [24-pair study](../../../docs/evals/WORD_OVERLAP.md#field-changes) found two wins for ranked recall, none for overlap, 11 shared successes and 11 shared failures. With one search and three visible records, the client made 13 correct decisions with ranked recall and 11 with word overlap. All six no-answer requests passed on both sides. Both failed all six linked requests. The two differences do not establish superiority. Keep product behavior and historical grades unchanged.

Four ranked and five overlap writes used superseded values. Among the four ranked errors, two corrections were below the cutoff and two were absent from the reply. [Test when to read on](12-read-choice.md) separately from [changing the first search](14-first-search.md). Keep direct action checks even when the visible evidence supports the explanation.

- `eceafcd1` registered the histories and key before retrieval. The controller through `6e610067` passed the offline controls before the paid run. The [retrieval report](../../../docs/evals/WORD_OVERLAP.md#what-reached-the-actor) includes import and search costs.
- `400885c8` preserved all 96 primary slots, including 15 HTTP 429 errors. The reviewed recovery controller at `e7119ef8` used 15 of 40 authorized extra Terra attempts. Each succeeded once. The [combined results](../../../docs/evals/WORD_OVERLAP.md#recovery-results) in `c1e8baeb` resolve every pair. At least 29,506 tokens were recorded. Both budgets are closed.
- The standards and specification reviews led to checks for drift, time and spend accounting, scope, prompt isolation and exact recovery order. All 45 comparison tests, Ruff and offline replays passed. The six result CSVs matched the local artifacts byte for byte. An independent recount verified the actions, prompts, judgments and token totals.
