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
establishes eligibility on the checked cases. A [separate comparison
on 3.5.0](WORD_OVERLAP.md#field-changes) matched the client, page,
byte and call limits on 24 new synthetic histories. Two decisions
favored ranked recall and 22 tied. It used different histories and
cannot estimate a lexical baseline for the 120 pairs below.

## Results

On 27 December 2026 Luna passed **80/120 assignments with history**
(66.7%) and **2/120 with an empty store** (1.7%). The history arm had
more passes on each history. This comparison says nothing about which
retrieval method works best. Both arms used the same [Memory MCP 3.4.0
executable](dolphinbench-2026-12-25/README.md#boundaries-and-provenance)
(source commit `6e39ea58`, binary SHA-256 `0c973ebb8b44…`), regex
extraction and no embeddings.

| History | Pairs | History only | Empty only | Both passed | Both failed | Unresolved | History passes | Empty passes |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Alex | 40 | 25 | 1 | 0 | 11 | 3 | 26 | 1 |
| Morgan | 40 | 26 | 0 | 1 | 10 | 3 | 27 | 1 |
| Riley | 40 | 27 | 0 | 0 | 10 | 3 | 27 | 0 |
| **All** | **120** | **78** | **1** | **1** | **31** | **9** | **80** | **2** |

On **111 pairs with two grades**, the net difference was
(78 − 1) / 111 = **+69.4 percentage points**. Assigning all nine unresolved
pairs first as losses and then as wins gives the registered conservative
range of **+56.7 to +71.7 points** over 120 pairs. These scenarios ignore
the known side of each unresolved pair. They are not confidence limits.
One history pass and one history failure were opposite incomplete empty
attempts. Seven empty failures were opposite incomplete history attempts.
The last two columns include those known outcomes.

| Source layout | Pairs | History only | Empty only | Both passed | Both failed | Unresolved | History passes | Empty passes |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Single | 54 | 29 | 0 | 1 | 20 | 4 | 30 | 1 |
| Shared | 45 | 38 | 1 | 0 | 4 | 2 | 39 | 1 |
| Distributed | 21 | 11 | 0 | 0 | 7 | 3 | 11 | 0 |

These are different tasks. Layout was observed, never assigned. The
distributed group is small and three of its pairs remain unresolved.
Of 60 history-first pairs, two were unresolved and 40 of the remaining
58 passed only with history. Of 60 empty-first pairs, seven were
unresolved and 38 of the remaining 53 passed only with history.

**Why 66.7% does not replace the full result.** As a post-run check,
joining the frozen keys to the [25 December records](dolphinbench-2026-12-25/tasks.csv)
gives 72/120 passes on these same assignments in the original run.
This time 17 earlier failures passed, five passes failed and seven
attempts did not finish. The CLI and client also changed between dates.
The [full result](DOLPHINBENCH_FULL_RESULTS.md) remains 317/600.

### What the agent saw before acting

All 120 pairs had identical agent settings and dated requests within
each pair. All 315 recorded recall replies from empty stores returned
zero items, including 12 replies in incomplete attempts. Among graded
attempts, 109/113 with history and 112/118 without it called recall.
In 106/113 and 49/118 respectively the agent requested a tool checked
by the grader. A request can still fail to produce the required effect.

In **72 of 78 history-only wins**, the agent had already received
source text before its first request for a checked tool. In 56 of those
72, the returned sources linked to every listed fact. Six wins had no
such early read. In the single empty-only win neither arm read memory
before that request. A paired difference cannot tell us why an
individual execution succeeded or failed.

| History arm, mutually exclusive groups | Passed | Failed |
|---|---:|---:|
| No request for a checked tool | 0 | 7 |
| Request without a prior recall | 6 | 7 |
| Prior recall, no listed fact linked to returned text | 10 | 10 |
| Prior recall, some facts linked | 6 | 3 |
| Prior recall, all facts linked | 58 | 6 |
| **Graded attempts** | **80** | **33** |

The cutoff is the first checked **request**, even when a later action
uses additional evidence. Source overlap excludes previews. A listed
link does not establish that the excerpt contains the required passage,
or that the agent used it. Sixteen successes after an early read had
incomplete links. Do not optimize the product for link coverage.

The same 33 failures split by the grader's action checks into 12 missing
calls, two direct failures and 19 semantic failures. Separately, the
client rejected 14 of 271 reads in nine graded history attempts. Thirteen
combined a snapshot with an explicit clock. Six of those nine attempts
passed. The data do not establish that a rejected read caused a failure.

**Next test.** On independent histories compare a second search for an
unresolved condition with paraphrase and pagination under equal call and
byte limits. Record the decisive text available before each effect and
any wrong targets. Test delivery and use of evidence separately. The
14 failures without an early read or checked request and the six with
all links warrant different checks from the 13 with partial or missing
links after recall.

### Cost and time

| Arm and phase | Responses observed | Input | Cached input | Output | Reasoning output | Total |
|---|---:|---:|---:|---:|---:|---:|
| History · Luna | 589 | 2,083,214 | 1,340,159 | 49,855 | 937 | 2,133,069 |
| History · Terra | 100 | 88,690 | 0 | 6,945 | 338 | 95,635 |
| Empty · Luna | 535 | 807,938 | 494,799 | 36,008 | 3,031 | 843,946 |
| Empty · Terra | 38 | 32,166 | 0 | 2,189 | 0 | 34,355 |
| **Recorded** | **1,262** | **3,012,008** | **1,834,958** | **94,997** | **4,306** | **3,107,005** |

The two phases recorded at least **2,228,704 tokens with history**
and **878,301 without** (2.54× as many with history). Cached input and
reasoning are included once. The figures include 227,212 tokens from
unfinished interactions. Import time and dollar cost are unknown.

Luna settled 1,067 responses on 231 graded attempts. Eight attempts
reached the tool limit (six history, two empty). One history attempt
stopped after adjacent identical usage notifications without a final
receipt. We retained its 1,008 tokens once and resumed only untouched
assignments. All nine incomplete attempts kept eight slots each. Their
journals showed 57 responses, leaving 15 slots with unknown usage.
Terra answered 138 distinct requests without reuse. The total charge
against the response limit was **1,067 + 72 + 138 = 1,277 of 2,400**.

Values below are **median / nearest-rank p95**. Graded rows combine
passes and failures. Interaction excludes grading. Grading includes
local checks and any calls to Terra. On 80 of 118 graded empty attempts
the grader needed no model call. No phase timed out and no grade was
retried. Incomplete rows include only observed actor usage.

| Arm and outcome | n | Interaction, ms | Grading, ms | Tokens, both phases |
|---|---:|---:|---:|---:|
| History · graded | 113 | 13,258 / 25,315 | 4,648 / 6,357 | 16,320 / 38,955 |
| History · passed | 80 | 13,455 / 22,488 | 4,714 / 6,357 | 16,182 / 36,062 |
| History · failed | 33 | 12,376 / 25,324 | 4,193 / 6,343 | 16,320 / 38,955 |
| History · incomplete | 7 | 15,191 / 22,089 | — | 22,757 / 54,135 |
| Empty · graded | 118 | 17,115 / 25,572 | 0.06 / 5,236 | 6,230 / 12,200 |
| Empty · passed | 2 | 17,931 / 18,312 | 4,563 / 4,968 | 5,808 / 6,528 |
| Empty · failed | 116 | 17,103 / 25,572 | 0.06 / 5,236 | 6,230 / 12,200 |
| Empty · incomplete | 2 | 25,144 / 28,095 | — | 27,033.5 / 42,608 |

### Recount the comparison

Join the [240 observations](dolphinbench-calibration-2026-12-27-results.csv)
to the [assignments](dolphinbench-calibration-2026-12-27.csv) by
`persona,task`, preserving leading zeros. Each key has one row for each
arm. Count only `pass` as a confirmed success. If either outcome is
`incomplete`, set the pair aside before counting wins, losses and ties.
Add `actor_slots` and `judge_responses` for the budget. Add input and
output tokens for both roles for observed usage.

The `journal_reads` and `journal_reads_with_items` counters include
persisted replies even when the actor did not finish. Use `reads` for
graded attempts alone. Blank action fields indicate no grade. Blank
`prior_*` fields indicate no cutoff. An observed zero is distinct from
a blank. Action counts are
per required action, with `global_fail` separate. The export excludes
prompts, messages, answers, call arguments and memory identifiers.
Full replay needs the private receipts. The live client and grader ran
from `ccbf48d7`. The cost replay at `4c10c730` and the diagnostic replay
at `ccbf48d7` reproduced the sealed grade. An independent sum of final
cumulative counters matched the token totals.

| Private artifact | File SHA-256 |
|---|---|
| Schedule | `7257728d5d9c238af1d54655bfdd5dfb66f0a580e9fd9eb2712829d0a47b5086` |
| Attempts | `ef25cd9619d16e06ead86d5623380029b0c0227ab1d8143cc2ee2ed66f01eb2a` |
| Grades | `123715d0450394229f23d96cb9d1315ee7ac6309cb0830d82ff006798ac379a7` |
