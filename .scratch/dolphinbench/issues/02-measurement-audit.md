# Which failures can be attributed to the simulator or client?
Type: task
Label: wayfinder:task
Status: resolved
Assignee: like-a-freedom

## Question

Check tool availability, clock and snapshot handling, quote semantics and ambiguous readings with independent controls. Separate simulator defects from memory losses.

## Answer

Two required application tools were absent. Thirteen invalid recall proposals wasted one attempt each. Every next read succeeded, leaving the effect on task completion unknown. A separate quotation defect reproduced without an actor or simulator. The [measurement audit](../../../docs/evals/DOLPHINBENCH_MEASUREMENT_AUDIT.md) records the protocols, controls and limits.

- `54d8ec3a` validates proposals, preserves failed attempts and verifies client refusals. The client matched the server on 1,102 historical calls and 18 synthetic reads.
- `f82a4556` verified ordered application definitions for all 600 assignments with disposable simulators. No definitions changed.
- `411f8f95` reproduced the quotation difference in English and Russian. Two local builds agreed across all 84 cases.
- Two masked reviews agreed on 25 of 28 interpretation labels. Assess later effects separately before assigning responsibility for missing evidence.

On 27 December 2026, 257 targeted tests passed. Ruff checks and formatting passed. Independent specification and standards reviews confirmed the fixes after rechecking. Offline verification preserved the full-run grade file. No new actor or judge calls.
