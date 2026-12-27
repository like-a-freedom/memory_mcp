# Does ranked recall beat word overlap under the same evidence budget?
Type: task
Label: wayfinder:task
Status: claimed
Assignee: like-a-freedom
Blocked by: 04

## Question

On independent histories, compare ranked recall with the [word-overlap control](../../../docs/evals/DOLPHINBENCH_CALIBRATION.md#separate-lexical-control) over the same raw messages. Freeze expected actions and abstentions before comparing results. Include updates, withdrawals, distractors, multiple sources and no-answer cases.

Match permissions, snapshots, effective and recording times, windows, schema, descriptions, pagination, visible bytes, calls and interaction limits. Keep scoring labels out of the adapters. Stop on unequal visibility or scope leakage. Measure both search work and actor-visible cost. Do not equate complete source links with correct action.

Confirm these controls offline before freezing the live comparison. Require a new response limit for Luna and Terra. Report both directions of disagreement, ties, unresolved pairs, incorrect effects, latency and token usage.
