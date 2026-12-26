# Does access to the history change which actions succeed?

## Registered before execution on 27 December 2026

This local comparison isolates access to a stored history. It measures
the whole client and server on exposed assignments. It cannot establish
an advantage over lexical search, generalization to fresh histories or
an improvement since 3.4.0.

Use the [frozen inputs](dolphinbench-calibration-2026-12-27.json) and
[120 pairs](dolphinbench-calibration-2026-12-27.csv). Reproduce the
[preview](DOLPHINBENCH_LOCAL.md#paired-calibration-without-model-calls)
before dispatch. The first 40 release-hash keys in each history enter
without exclusions. Attach source layout only after selection. Single
means one listed fact, shared means multiple facts with a common listed
source, distributed means no common source. All 600 assignments were
previously attempted. No earlier outcome supplies either arm.

* Each assignment starts twice on the 25 December executable. Restore a
  private copy of the full store or start an empty one. Use identical
  read-only grants, application state, tools and dated prompt. Alternate
  order within each history. Keep one attempt per arm.
* Use Codex CLI 0.180.0-alpha.5.1, GPT-6 Luna at low effort, seven tool
  calls and eight responses per attempt. After reconciliation, retain
  deterministic checks and use GPT-6.1 Terra alone for semantic judgments.
  Keep the released grader, including exact request reuse, and replay
  sealed grades offline. Do not retry an uncertain request.
* Account for at most 2,400 responses across both phases. Each incomplete
  actor reserves eight slots. Each distinct judge request reserves one.
  A slot without observed usage has unknown cost. No Azure or submission.

## Analysis

Report history-only wins, empty-only wins, both pass, both fail and
unresolved by history. One ungraded side makes the pair unresolved.
Report each arm's passes over all assigned tasks. For complete pairs
give the net difference in percentage points and show the range over
all assignments if every unresolved pair were a loss or a win. These are
conservative bounds. Tasks share sources and only three histories.
No independent-task significance test, power claim or score projection.

Describe the source layouts separately. Check whether the actor used
recall before the requested action, including in the losses. Treat reads
as observations. Only history access was assigned. Do not select product
rules, thresholds or prompts on these traces.

Keep the recorded actor and judge token totals separate. Cached input
and reasoning output are subsets. Count a reused judge receipt once at
its first scheduled use. Report median and nearest-rank p95, separating
completed, failed, timed-out and incomplete attempts. Time interaction
at the upstream adapter boundary and grading around the local checks.
Skip replay time. The 25 December imports have no timer. Leave them
unknown. New imports time population and readback separately from the
study. No price estimate without billing evidence.

## Offline reconciliation

After the actor schedule is closed, use the same pinned environment.
`OUT` is the private study directory, `D` the 25 December input root.

```sh
"$PY" -I -B "$P/study_grade.py" --output "$OUT" --paired-costs "$D/stores"
```

With sealed grades this replays the full verification. If grading was
interrupted, this command accounts for reservations and observed usage
without assigning any verdict or initiating a new judgment. Treat all
pairs as unresolved until the grade is sealed.

## Separate lexical control

The [offline ranker](../../crates/eval-harness/participants/dolphinbench/lexical_control.py)
accepts one bounded batch of distinct raw source IDs. Addressed reads
apply the caller's grants, snapshot, clocks, window and current withdrawals.
Only returned text contributes. Rank by distinct case-folded Unicode
word overlap, breaking ties in input order. No task annotations, inferred
facts, search ranking or historical outcomes enter this control.

Disposable tests cover a read-only window, a recording cutoff, a snapshot,
an unavailable ID, a long Unicode continuation and withdrawal. This
establishes eligibility on the checked cases. A separate task comparison
still requires fresh histories and an actor-facing adapter with the same
schema, response budget, pagination and call accounting. No paid lexical
comparison is included.
