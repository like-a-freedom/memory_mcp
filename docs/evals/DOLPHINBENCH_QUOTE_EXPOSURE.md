# How often could quoted recall change an action?

## Decision rule fixed before counting

27 December 2026. Decide whether to spend on a task trial of the
[quoted recall correction](DOLPHINBENCH_QUOTE_CONTROLS.md#revised-server)
alone. The intended contrast changes only server search behavior between
the original local 3.5.0 build and `37973292`. Keep the same agent,
tools and instructions, with no advice to use quotes. Use the existing
[five percentage point target](DOLPHINBENCH_STUDIES.md#p2--qualify-the-leading-intervention).

* **Primary screen.** All 600 assignments across the three histories
  in the [25 December run](dolphinbench-2026-12-25/README.md). Every
  assignment counts once, including interruptions and tasks with no
  search. A five-point change requires at least 30 different tasks.
* **Sensitivity check.** Count each arm of the [27 December calibration](DOLPHINBENCH_CALIBRATION.md)
  separately. Each uses 120 previously attempted assignments. The
  empty-store arm can show how the agent phrases requests. It has no
  stored evidence to recover. Never pool arms or add them to the 600.
* **Allowed inputs.** Check the pinned schedules and attempt ledgers.
  From the private native journals use tool request events only. Include
  requests that could have been refused. Ignore assistant answers, tool
  results, source lists, references, grades and application effects.
  Never publish request text or identifiers for individual tasks.
* **Conservative count.** Flag a task on any straight double quote,
  curly double quote or guillemet in `query` or `hints`, including
  unmatched and embedded marks. Include compatibility forms after
  Unicode NFKC. Count fields and styles separately, then take the
  union of tasks. Count every marked query without hints as a possible
  change to descriptive fallback, even when `include_partial` is absent
  or false. Record explicit expansion separately. A marked field can
  also affect strict search with both fields present.
* **Coverage.** A cursor inherits the originating selection within
  its task. An ID read cannot introduce search terms. Keep incomplete
  journals in the count and show the sensitivity to treating *all*
  incomplete assignments as exposed. Reject incomplete file inventories,
  inconsistent tool sequences or mismatched pins. Treat an uncertain
  dispatch as unknown even when the persisted calls look ordinary.
* **Decision.** If the primary union including all interruptions is
  below 30 tasks, retain the correctness fix and defer paid confirmation
  of this change alone. Otherwise assess feasibility on new histories
  before requesting funds. A stress test rich in quotes cannot supply
  the primary estimate.

The ceiling assumes the same requests until the first affected read,
no cross-task effects and no other behavior changes. It counts even a
single possible change as capable of changing the whole task in either
direction. This is a screen for a mechanism on recorded traffic. It
cannot estimate a causal effect on new histories. The three histories
provide descriptive counts only.

## Decision on 27 December 2026

**Keep the correction. Defer a paid trial of this change alone.**
The agent used quotes in 13 of 600 tasks (2.17%). Four tasks stopped at
the tool limit, one of them already counted. Including all four gives
16 distinct tasks. Even if each added one confirmed pass, that would
amount to 2.67 percentage points on these requests. A five-point gain
requires 30 more gains than losses across the 600 assignments.

The [rule](#decision-rule-fixed-before-counting) was committed in
`ac7b8e32` before the count. No model ran, no task was regraded and no
independent pairs were attempted. Gains, losses, cost per completion,
latency and safety under the revised server remain unmeasured.
The [full result](DOLPHINBENCH_FULL_RESULTS.md) still describes 3.4.0.

### Counts by history

Each task counts at most once in the last column. A task enters that
column if any recorded search contained a quote or the attempt stopped
early. Tasks without a search stay in the denominator.

| Run and store | History | Tasks | Recall requests | Quoted requests | Tasks with quotes | Incomplete tasks | Union |
|---|---|---:|---:|---:|---:|---:|---:|
| Full | Alex | 200 | 339 | 6 | 5 | 3 | 7 |
| Full | Morgan | 200 | 379 | 3 | 3 | 0 | 3 |
| Full | Riley | 200 | 397 | 6 | 5 | 1 | 6 |
| **Full** | **All** | **600** | **1,115** | **15** | **13** | **4** | **16** |
| Calibration with history | Alex | 40 | 100 | 2 | 2 | 2 | 3 |
| Calibration with history | Morgan | 40 | 104 | 1 | 1 | 3 | 4 |
| Calibration with history | Riley | 40 | 104 | 6 | 6 | 2 | 8 |
| **Calibration with history** | **All** | **120** | **308** | **9** | **9** | **7** | **15** |
| Calibration with empty store | Alex | 40 | 98 | 1 | 1 | 1 | 2 |
| Calibration with empty store | Morgan | 40 | 98 | 0 | 0 | 0 | 0 |
| Calibration with empty store | Riley | 40 | 119 | 0 | 0 | 1 | 1 |
| **Calibration with empty store** | **All** | **120** | **315** | **1** | **1** | **2** | **3** |

The full run had 552 tasks with at least one recall request. Completed
attempts accounted for 1,102 requests. The four interrupted journals
added 13 requests. The calibration with history includes one uncertain
dispatch among its seven interruptions.

**Wording varied across runs.** In a supplementary check we matched the
120 calibration tasks to the original run by history and task. With
history, two tasks had quotes only in the original run, nine only in the
calibration and 109 in neither. None had quotes in both. The calibration
rate of 9/120 (7.5%) shows why the primary ceiling cannot be applied to
fresh runs. The empty store shows wording only. None of these tasks
provides independent confirmation.

### Search paths

The five selector columns partition the recall requests. The final two
columns count requests that overlap those selectors.

| Run and store | Query only | Hints only | Both | IDs | Cursor | Quoted fallback candidates | Explicit expansion |
|---|---:|---:|---:|---:|---:|---:|---:|
| Full | 691 | 378 | 22 | 15 | 9 | 14 | 7 |
| Calibration with history | 166 | 110 | 12 | 18 | 2 | 9 | 2 |
| Calibration with empty store | 147 | 165 | 3 | 0 | 0 | 1 | 4 |

All observed marks were straight double quotes. Curly quotes,
guillemets and additional marks after NFKC each counted zero. The
14 marked queries in the full run spanned all three histories and
13 tasks. One hints-only request in Riley's history used quotes in a
task already counted. The calibration had marks only in queries, in
all three histories with the store and only Alex with the empty store.

No marked request explicitly enabled `include_partial`. A strict miss
can still trigger a descriptive search without hints. We count every
marked query on that path as a candidate. Request data alone cannot
show that fallback ran, that a source changed or that an action improved.
The [history loader](../../crates/eval-harness/participants/dolphinbench/raw_history.py)
stored messages without declaring identities. These results do not
cover quote marks introduced by alias resolution in other stores.

### Reproduce offline

Set `FULL` and `PAIRED` to the private study directories containing
`schedule.json`, `attempts.json` and the native journals. From the
repository root run the [diagnostic](../../crates/eval-harness/participants/dolphinbench/diagnostics/quote_exposure.py)
with Python 3 and the standard library.

```sh
PY=python3
SCREEN=crates/eval-harness/participants/dolphinbench/diagnostics/quote_exposure.py
"$PY" -I -B "$SCREEN" "$FULL" \
  --schedule-sha256 30c6ed8ced1cabe2ab91c1a88de76b4edb8656ebe4993fff29890d0f7f819297 \
  --attempts-sha256 a9a84e478ac9a446025b111eeeb187c5e9585f645cda86d6bbbb31a222378e3e \
  --requests-sha256 ccf3637c51499f01ef3ee9d4f96df0948c3a3915c0134bcf9be4010395dfa961
"$PY" -I -B "$SCREEN" "$PAIRED" \
  --schedule-sha256 7257728d5d9c238af1d54655bfdd5dfb66f0a580e9fd9eb2712829d0a47b5086 \
  --attempts-sha256 ef25cd9619d16e06ead86d5623380029b0c0227ab1d8143cc2ee2ed66f01eb2a \
  --requests-sha256 17a291206cb619dd2cc747d90ce980b1bbb17108c1a6c13e3bdbae3e4b0df4f9
```

Only request events contribute to the search counts. As an integrity
check the reader also compares journal completion metadata (`completed`)
with the ledger. It checks the tool sequence for finished attempts
and enforces the scheduled call budget on every journal. The historical
pins cover the schedule and ledger. We recorded the request digests
during this audit. They cover assignment order, tool names and recall
arguments. Rechecking both digests reproduced the counts. Absent
counters mean zero. The report omits task identifiers and request text.
