# Paired server comparison · 15 December 2026

[Verified result](#verified-result) ·
[Per-attempt counts](dolphinbench-servers-2026-12-15.csv) ·
[Historical replay](DOLPHINBENCH_DIAGNOSIS.md#replay-on-the-frozen-candidate--15-december-2026)

The [next comparison](DOLPHINBENCH_RECALL_TRIAL.md) uses the candidate
from this trial as its baseline on 30 different tasks. The [retrieval
study](RECALL_SEARCH_TRANSFER.md#results) keeps the searches from these
nine pairs separate from the new actor trajectories.

Registered in `e130c1e5` before running either arm or inspecting the new
task messages. The design below is unchanged.
The question is whether changing the Memory MCP server, including its
published tool guidance, helps one fixed agent complete requests. This
local development sample cannot support a leaderboard or release claim.

## Fixed design

* Start from the [closed paired study](DOLPHINBENCH_RESULTS.md). Keep
  the three frozen raw histories, pinned upstream release and original
  dated native participant. Compare the archived `bbcb3314` binary used
  in memory-4 and memory-5 with one final candidate. The baseline SHA-256
  is `c6ccc56f52de67f28b75d7eefde5e010de1b85c9168a21cf80eecd983219e9e0`.
  Freeze both executable hashes, their recall interfaces, code, prompt,
  CLI and store identities before the first turn.
* Exclude all 76 prior tasks in the cumulative memory-5 schedule. Take
  the next three per persona by the [existing hash rule](DOLPHINBENCH_LOCAL.md).
  The assigned tasks, in order, are Alex 118, Morgan 096, Riley 009,
  Alex 155, Morgan 158, Riley 174, Alex 141, Morgan 091 and Riley 010.
  Alternate the first server within each persona. Start Alex and Riley
  with baseline and Morgan with candidate. Keep every attempted task and
  never replace failures or rerun exposed cells.
* Use GPT-6 Luna at low effort through the same isolated Codex CLI for
  both arms and in separate tool-free judge sessions. Each trial starts
  with a new conversation, application workspace and read-only history
  clone. The application catalogs must agree. Only recall can differ.
  Never inject reference facts, condition names, scripted reads or
  task-specific instructions. Use the same eight-response limit and
  seven tool calls. No additional skills are loaded by the native runner.
* Stop at nine pairs or 180 additional responses including reservations
  and judging. Reserve up to 144 for the actor, charging interrupted
  cells in full. Grade with the remaining allowance. Reuse an identical
  judge request only by exact recorded digest. No external submissions.
* Primary outcome is confirmed all-check passes out of nine per arm.
  Show incomplete attempts separately. Compare discordant pairs only
  where both grades exist. Secondary diagnostics cover individual checks,
  use of memory, source visibility and actions. Count a fact once per
  task when any listed source was shown. Report complete text separately.
  Use an exact two-sided paired sign test on discordant pairs as a
  descriptive check. The sample is too small to establish equivalence.
* Keep development replays and new paired outcomes separate. Freeze the
  candidate before viewing new outcomes. Any subsequent implementation
  changes need a new independent test for an end-to-end claim.

## Execution record

The candidate was frozen at `02d311b1`. Its production changes include
whole numeric literals through alias resolution, handling of punctuation
and word compounds, query-centred source previews with scalar offsets,
partial-match and selection-limit signals, and read guidance. The
[embedded skills](../../skills/README.md) were updated with the server.
The native participant receives the live tool definition and results.
This experiment cannot measure the effect of loading the skills.

| Item | Recorded identity |
| --- | --- |
| Participant files | All 42 Python modules at `d00466c5` |
| Codex CLI | `0.179.0-alpha.3` |
| CLI SHA-256 | `c8eba1e4adf1d85cbce1284669bc4b21f06391d6a0ae9d041c6e3d8c0391d310` |
| Candidate SHA-256 | `274d5fc178a8ad8e6f3dbe7382626ce7d19f89a316db70568e5cf6911d446d7d` |
| Baseline recall digest | `c0991b49afc07baa26c4dafe6b5997dcf70c01b8341f75ce3bbaf8776836cb1d` |
| Candidate recall digest | `f30de6121517d4a1ecb8b1616a857e4c974f0d71b70eacc72351d271a42475db` |
| Schedule SHA-256 | `8edabf74378e0380b40b505802a0d816093e0bc6e8a943f29e7f60f2ba8ba4b2` |

Both arms used the memory-5 system prompt, the same authorized
`gpt-6-luna` configuration and identical frozen histories. The
[history inventory](DOLPHINBENCH_RESULTS.md#history-integrity) contains
13,537 accepted messages across three personas. All 76 previous task IDs
were excluded. See the [runbook](DOLPHINBENCH_LOCAL.md#comparing-two-server-builds)
for the preview and replay commands. Exact private ledgers are required
to reverify the original model and tool traffic.

## Verified result

**Both builds passed six of nine scheduled tasks (66.7%).** There is no
observed increase in confirmed task completion. Eight pairs could be
graded on both sides. One baseline run exhausted the tool allowance.
The [earlier result](DOLPHINBENCH_RESULTS.md) of 13 out of 30
measured a different set of tasks with history versus empty memory.
Comparing 43.3% to 66.7% across those samples would overstate the evidence.

| Persona | Baseline passes | Candidate passes | Complete pairs |
| --- | ---: | ---: | ---: |
| Alex | 2 / 3 | 3 / 3 | 3 / 3 |
| Morgan | 3 / 3 | 2 / 3 | 3 / 3 |
| Riley | 1 / 3 | 1 / 3 | 2 / 3 |
| Total | 6 / 9 | 6 / 9 | 8 / 9 |

The baseline had eight graded runs and the candidate had nine. Their
individual check counts across all graded runs were 17/21 and 17/24.
Use the same eight complete pairs to compare secondary measures.

| Complete pairs only | Baseline | Candidate |
| --- | ---: | ---: |
| Tasks passed | 6 / 8 | 6 / 8 |
| Individual checks passed | 17 / 21 | 17 / 21 |
| Required actions passing every check | 7 / 9 | 7 / 9 |
| Tasks with the listed message fully visible | 6 / 8 | 5 / 8 |
| Tasks with that message before the first checked tool | 5 / 8 | 4 / 8 |
| Fact references with full source text | 11 / 14 | 9 / 14 |
| Recall attempts, including refusals | 17 | 21 |
| Successful searches returning nothing | 5 / 17 | 4 / 19 |
| Actor responses | 36 | 40 |
| Reported input tokens, including cached input | 190,126 | 150,506 |
| Reported cached input tokens | 120,802 | 91,084 |
| Reported output tokens | 2,237 | 2,372 |

Five tasks passed on both versions. One failed on both. The remaining
two complete pairs split one win each. The two-sided exact sign test on
those two discordant pairs gives *p* = 1.0. Two discordances cannot show
equivalence or rule out a meaningful difference. The two builds share
the same histories, and each trajectory was sampled once. The actor and
judge use the same model family. This is a local development result.

### What changed within the pairs

* **Alex 118** passed only on the candidate. Both actors received the
  full listed message. Both requested the same sequence of tool types
  (application, memory, application). The baseline missed a semantic
  action check. The change in the verdict cannot be attributed to
  the presence of that source.
* **Morgan 158** passed only on the baseline. Its third search used
  `include_partial` and surfaced the one message supporting both required
  facts. Both actors started with the same search words. The candidate
  issued four searches and missed the message. Following all cursors
  and supplementing the candidate's actual queries did not recover it.
* **Riley 010** failed on both. The candidate's five searches each led
  with a word absent even as a substring from the one listed message.
  One date range lacked a clear axis and was explicitly reported as
  unapplied. No tested paging or expansion path found that message.
* **Riley 174** is the incomplete pair. The baseline spent six of seven
  tool calls on recall. Its next tool request exceeded the limit. The
  candidate completed the request but failed the semantic action check.
  One listed message supported four facts. The first broad query hit the
  selection limit. Partitioning the history by observation time found
  that message offline with 36 extra page requests, beyond the trial budget.
* **Alex 141** passed in both arms without the listed message. Other
  records can contain related evidence. The retrieval diagnostic counts
  listed sources. The grader checks actions.

Each of the nine tasks links all its required facts to a single accepted
message within that task. The two lost references in the eight complete
pairs therefore represent one missed message. No partially shown listed
message was counted as complete. In the nine graded candidate runs, all
three failed actions had eligible application calls that failed semantic
checks. None of those three runs displayed the listed source.

### Same searches on both servers

Replay the successful openings from each arm on both binaries with the
original query, detail, window, valid time and knowledge time. Do not send
a snapshot handle to another process. Keep model and judge decisions fixed.
The table covers the eight complete pairs. Count a task once if any
opening shows its annotated source.

| Requests fixed to the actor's choices | Baseline server | Candidate server |
| --- | ---: | ---: |
| 17 searches from baseline runs | 6 / 8 tasks · 11 / 14 facts | 6 / 8 tasks · 11 / 14 facts |
| 19 searches from candidate runs | 5 / 8 tasks · 9 / 14 facts | 5 / 8 tasks · 9 / 14 facts |

Every complete pair retained its per-task first-page coverage when
switching servers under fixed queries. This isolates the observed
Morgan 158 loss to the search path in these transcripts. The evidence
cannot separate an effect of changed tool descriptions and intermediate
results on subsequent searches from ordinary model variation.

The candidate reused a snapshot successfully three times. Two attempts
combined `snapshot` with `valid_at`. Both immediately retried the same
query successfully with the prior snapshot and omitted the cutoff.
One also corrected a mistyped handle. Both tasks passed. On complete
pairs the number of successful searches with `include_partial` went
from six to one. Neither actor used `overview`, a cursor or an ID read.
The fixed prompt mentions full detail for long records. The new guide
and optional overview have no direct adoption evidence in this trial.

### First-page cost and coverage

The [query-level data](dolphinbench-server-queries-2026-12-15.jsonl)
cover all 40 successful searches from graded runs. Restrict comparisons
to the 36 searches from complete pairs. These include requests generated
on both builds. A row is a request in a recorded trajectory, so the same
words can occur more than once. Keep the two refused calls out of this
replay. At most one listed message per task contributes to coverage.

| Replay of 36 searches | Empty | Listed message | Full listed message | Total bytes |
| --- | ---: | ---: | ---: | ---: |
| Baseline, original settings | 10 | 11 | 11 | 250,939 |
| Candidate, original settings | 8 | 12 | 12 | 246,249 |
| Candidate, overview | 8 | 13 | 5 | 180,074 |
| Candidate, include partial | 8 | 14 | 14 | 274,820 |
| Candidate, both options | 8 | 17 | 5 | 243,095 |

The three newly nonempty searches account for the three largest median
slowdowns, about 47–53 ms each. One search became empty. Its sole prior
result had only two of three requested numeric literals in the complete
message and was not a listed source. One additional
first-page hit on the candidate duplicated evidence found elsewhere in
the same task. The total number of tasks with the source stayed the same
under the original settings. Supplementing and previewing together added
two task-level hits across the 16 trajectories, both on Alex 141, which
both actors had already passed. None of the three missed candidate tasks
gained its listed source from either option or the combination.

For each persona, warm both binaries with the same first request. Repeat
each original opening eight times per build on read-only copies. The
first two and later six rounds use fresh processes. Alternate which
build goes first and reverse query order in rounds five and six. Measure
elapsed time from the local stdio call through receipt and clock
validation, excluding startup, history cloning and grading. Count compact
UTF-8 JSON bytes in the structured response, excluding transport framing.
Recheck item counts, cursor presence and annotated hits on every repeat.

| Local development binaries | Timings | Median | Nearest-rank p95 |
| --- | ---: | ---: | ---: |
| Baseline | 288 | 74.7 ms | 326.4 ms |
| Candidate | 288 | 86.3 ms | 328.2 ms |

The median of the 36 per-query differences in medians is +0.5 ms.
The pooled quantile and this paired difference answer different questions.
The timings describe this local workload. They are unsuitable for
predicting production latency or price.

Each JSON line records a task, originating arm, zero-based tool position,
pair eligibility, number of fact references and five first-page variants.
`size` counts bytes, `count` counts returned items, `cursor` marks more
pages, `target` marks a listed ID and `full` requires the entire exact
source text. The original modes also record eight timings in milliseconds.
The three variants override only detail, partial matching, or both. These
are post-grade probes. They cannot change any score. To recount the table
from the repository root, use the Python standard library.

```python
import math, json, statistics as stats
with open("docs/evals/dolphinbench-server-queries-2026-12-15.jsonl") as stream:
    rows = [r for r in map(json.loads, stream) if r["paired"]]
for mode in ("baseline", "candidate", "overview", "supplement", "both"):
    items = [r[mode] for r in rows]
    ms = sorted(t for x in items for t in x.get("ms", []))
    print(mode, sum(x["size"] for x in items), sum(x["count"] == 0 for x in items),
          sum(x["target"] for x in items), sum(x["full"] for x in items))
    if ms:
        print(len(ms), stats.median(ms), ms[math.ceil(0.95 * len(ms)) - 1])
```

### Accounting and verification

| Component | Responses charged |
| --- | ---: |
| Baseline, eight complete actors | 36 |
| Baseline, one interrupted actor, full reservation | 8 |
| Candidate, nine complete actors | 47 |
| Isolated judge sessions | 17 |
| **Total** | **108 / 180** |

The earlier allowance stays at 459/500. The nine-pair stopping rule leaves
72 of the additional 180 unused. No other model was invoked to grade these
tasks. All 17 judge requests were distinct. The cost in currency is unknown.
The official Azure judge was not used and nothing was submitted.

The [attempt data](dolphinbench-servers-2026-12-15.csv) include all 18
scheduled attempts, in order. Blank fields on the interrupted row mean
ungraded. `paired` marks rows for comparisons restricted to fully graded
pairs. The other-server and candidate fields describe offline replay.
Every new task had at least one stored source for every required fact.
Every displayed fragment in graded runs was checked against the history. The user
message and application tool digests matched within all nine pairs,
including the interrupted one. The tool-free judge used the same CLI
digest as the actor. Replaying all recorded judge replies offline produced
identical verdicts and byte-identical summary output. The private grade
file SHA-256 is `2219d59eccdcb0ec892ecd8399a34467830c442a1b08d2227c4afd189e8da5da`.

### Engineering assessment

Retain the literal and visibility safeguards, qualified partial evidence
and optional previews. The historical replay found more listed facts and
the matched trial caught no loss of per-task coverage on identical searches.
There is insufficient evidence of an end-to-end gain. The observations
suggest three general priorities for any subsequent independent experiment.

1. **Help the agent refine an incomplete search.** Measure whether it
   can identify a missing condition and issue a more useful second query.
   Keep mandatory literals intact. Verify on unrelated cases with close
   identifiers, distractors, corrections and unsupported requests.
2. **Reduce the cost of very broad searches.** Test ways to locate a
   useful time interval within a fixed call and byte budget. Evaluate
   on dated and undated records with observation and recording time
   separated. Exhaustive partitioning is too expensive for these actors.
3. **Test evidence use after retrieval.** Measure source verification and
   the correctness of the resulting action separately. Keep the cost of
   invalid argument recovery visible. Compare the same general guidance
   on unseen tasks before making any improvement claim.

No task names, source labels, expected actions, query rewrites or
ranking weights from the evaluation were added to the server.
