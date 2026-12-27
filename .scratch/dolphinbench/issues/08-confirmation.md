# Does the leading change improve completed actions on independent histories?
Type: task
Label: wayfinder:task
Status: resolved
Assignee: like-a-freedom
Blocked by: 04, 05, 06, 07, 09

## Question

Predeclare one contrast, sample size, uncertainty, costs, p95 and safety gates before confirmation. Report gains, losses and unresolved pairs.

The [fixed continuation](05-retrieval.md), [delivery](06-action.md) and [attribution](07-attribution.md) comparisons do not support advancing those instructions. The [paired quote fix](09-quoted-prose.md) passed isolated retrieval checks. A retrieval fix alone cannot establish a task gain.

Before spending on confirmation, estimate how often the changed path occurs in ordinary reads. Use frozen requests only to assess exposure, without consulting task answers or changing grades. Count distinct histories and tasks, split by field and quote style, and bound how many tasks could be affected. Include any change to relaxed searches. If the plausible benefit is too small to justify a trial, retain the correctness fix and defer paid confirmation until another candidate is ready.

Use new independent histories for the primary comparison. Keep the natural wording mix, client instructions, models and tools fixed. No instruction should steer the actor toward quoted searches. Report any deliberately quote-heavy cases separately as stress tests.

## Answer

Task improvement remains unknown. **Retain the correction and defer a
paid trial of this change alone.** Across three histories, 13 of 600
tasks used quotes. Counting every interruption adds three distinct
tasks. Even 16 additional passes fall below the five-point target of
30 net gains. On the 120 repeated tasks with history, two used quotes
only in the original run and nine only on repeat. The ceiling applies
only to the frozen requests. No independent pairs were run or graded.

- `ac7b8e32` fixed the decision rule before counting.
- `25d083e7` added the offline diagnostic and synthetic cases.
  `f679b2dd` rejects over-budget journals even when the ledger agrees.
- `c3fed5a0` recorded the [counts and reproduction commands](../../../docs/evals/DOLPHINBENCH_QUOTE_EXPOSURE.md).
  Both archives reproduced with pinned request streams. Nine tests,
  Ruff checks and formatting passed. Review clarified the completion
  metadata check, potential fallback and the net gain threshold.

Revisit confirmation when another candidate passes independent controls
and plausibly affects enough ordinary tasks. Before any new trial, fix
the contrast, history-level design, cost, p95 and safety limits and
obtain a fresh budget. Keep the original grades frozen.
