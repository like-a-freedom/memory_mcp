# Does improved source retrieval change agent outcomes?

15 December 2026 · Local paired trial · Closed

**No demonstrated improvement in task completion.** The baseline passed
19 of 30 assignments and the candidate passed 18. Across the 29 pairs
with two grades, both agents saw complete sources for 32 of 61 required
facts before a checked action. The three losses all involved a change in
the queries or actions chosen by the agent. See [results](#results) and
[identical queries](#identical-queries).

## Design fixed before selection

Compare the archived candidate from the [nine-pair trial](DOLPHINBENCH_SERVER_COMPARISON.md)
(`02d311b1`, binary SHA-256
`274d5fc178a8ad8e6f3dbe7382626ce7d19f89a316db70568e5cf6911d446d7d`)
with one frozen server build. Use the same three full history stores, pinned
release, dated native participant, application tools, actor and judge. Only
the server and its published recall interface may differ. Freeze the build
before looking at the new tasks or either [transfer check](RECALL_SEARCH_TRANSFER.md).

Use the [local server comparison protocol](DOLPHINBENCH_LOCAL.md) with
`--contrast server --per-persona 10 --turn-limit 8 --max-responses 600`.
Start from the cumulative versions-1 schedule (SHA-256
`8edabf74378e0380b40b505802a0d816093e0bc6e8a943f29e7f60f2ba8ba4b2`).
Exclude its 76 earlier tasks and nine pairs. Select the next ten per history
by the existing hash rule, without any further exclusion. Alternate order
within each history, beginning with baseline for Alex and Riley and candidate
for Morgan. Keep all 30 pairs including any failures. Never replace a task or
retry an exposed cell.

Each cell gets a fresh conversation, application workspace and read-only
history copy. Give neither arm labels, forced searches, extra skills, hints
nor references. Run GPT-6 Luna at low effort through isolated Codex CLI for
the actor and separate tool-free Luna sessions for the semantic judge. Keep
the original checks, prompts, assignment and grading rules. No Azure service
or external submission. The new allowance is independent of previous trials.
Charge up to 480 responses for 60 actor attempts including full reservations
for interruptions. Spend only the balance of 600 on judging. Reuse an
identical judge request by recorded digest. Leave undecided grades visible.

## Outcomes

* Primary outcome is confirmed all-check passes out of 30 assigned tasks per
  arm. Show incomplete attempts and individual history results. On mutually
  graded pairs report both pass, both fail, gains and losses and the exact
  two-sided binomial test conditional on discordant pairs. Treat the test
  as descriptive given the three shared histories and model variability.
* Report checks, calls, source exposure and full source text separately.
  Count each task–fact pair once if any listed source appeared. A reference
  link is evidence of exposure, not proof of correct use or a unique path
  to success. Compare identical searches separately from live actor choices.
* Reconcile actor and judge response counts against the ceiling. Distinguish
  local retrieval latency and payload changes from model time. Keep private
  traces local. Do not extrapolate to all 600 tasks, a different model or a
  published leaderboard. A later change needs a fresh test for a new claim.

## Frozen build

Before selecting the tasks, the candidate was pinned to `8f95994c`.
The default debug binary built with the locked dependencies has SHA-256
`c2bb85b98985f25aa71885af2d58eb2af763e0b6975edb558f1c8b85695deae9`.
The participant files are unchanged since `d00466c5`. Both roles use
the same isolated CLI 0.179.0-alpha.3 as in the previous trial, SHA-256
`c8eba1e4adf1d85cbce1284669bc4b21f06391d6a0ae9d041c6e3d8c0391d310`.
Keep the first-page `items` measure comparable with the previous trial.
Report additional previews in `other_matches` separately. They do not
count as reading a complete source or advancing a cursor.

## Additional descriptive comparison

This secondary question was added after the local attempts began and
before inspecting grades for the new sample. How difficult was this
particular draw for the published configurations? Use every Hermes
GPT-5.6 Luna entry in the [official release records](https://github.com/mem0ai/dolphinbench/blob/81cb6f8405b40a9e76089cef650806a80af06ea2/results/README.md).
Read only the tables of outcomes, verify all 200 unique IDs per history
and reproduce each published total over 600 tasks before intersecting
with the 30 scheduled IDs. Use all 30, including incomplete local attempts.
Do not pass the tables, outcomes or reference data to the agent, server
or judge. The local protocol differs in agent, model, judge, ingestion
and limits. Only the two local arms form a controlled comparison.

## Results

The [attempt table](dolphinbench-trial-attempts-2026-12-15.csv) includes
all 60 assigned cells. The baseline reached its eight-response limit on
Riley 167. The candidate completed that assignment and failed its checks.
A blank grade is unknown. Its absence cannot increase the baseline pass
count in the primary analysis. No cell was replaced.

| History | Baseline | Candidate | Both pass | Both fail | Gained | Lost | Unpaired |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Alex | 7/10 | 8/10 | 7 | 2 | 1 | 0 | 0 |
| Morgan | 6/10 | 7/10 | 6 | 3 | 1 | 0 | 0 |
| Riley | 6/10 | 3/10 | 3 | 3 | 0 | 3 | 1 |
| Total | 19/30 | 18/30 | 16 | 8 | 2 | 3 | 1 |

The difference is −3.3 percentage points across assignments. Among five
discordant graded pairs the exact two-sided binomial p-value is 1.00.
This small comparison establishes neither a gain nor equivalence. There
was one trajectory per cell. Different agent choices, generated content
and judgment can all affect a grade. Earlier samples used different
assignments and cannot serve as the control for this comparison.

### What the agent saw

Restrict both arms below to the same 29 tasks and 84 checks. Count each
required task–fact pair once when a linked source occurs in the response.
All 61 had at least one stored source. A source may support multiple facts.
An agent can succeed through other evidence. The first checked action
excludes reads in the same model turn, which could not inform that action.
Two candidate trajectories did not request the checked action and receive
no prior exposure credit.

| Observed outcome | Baseline | Candidate |
| --- | ---: | ---: |
| Passed checks | 59/84 | 57/84 |
| Passed action groups | 20/30 | 19/30 |
| Failed direct / semantic / missing call | 1 / 9 / 0 | 0 / 9 / 2 |
| Application calls | 40 | 38 |
| Memory reads, including failures | 61 | 64 |
| Failed reads / successful empty reads | 7 / 15 | 3 / 22 |
| Successful query reads / addressed reads | 53 / 1 | 61 / 0 |
| Pages offering a cursor / cursor reads | 12 / 0 | 9 / 0 |
| Full sources before action | 32/61 | 32/61 |
| Full sources at any time | 34/61 | 34/61 |
| All facts covered before action / at any time | 12 / 13 | 12 / 13 |
| Passes when all sources appeared before action | 11/12 | 12/12 |
| Other passes | 8/17 | 6/17 |
| Compact UTF-8 bytes of successful recall results | 595,751 | 459,076 |
| Actor input tokens, including cached | 540,367 | 475,283 |
| Cached input / output tokens | 311,926 / 11,882 | 283,954 / 11,705 |

Every covered fact had at least one full source. Previews added no
additional covered fact. One candidate response included 15 extra previews. The
candidate returned only partial matches on 20 reads. The candidate agent
requested overview twice and explicit expansion twice. Neither arm issued
a successful search ending in a question mark. The short question changes
therefore have little opportunity to explain these results.

Across all 30 completed candidate attempts the agent passed 57 of 87
checks. Of 12 task failures, ten failed semantic action checks and two
lacked a required call. All 12 lacked complete linked evidence before
action. This association does not establish that any particular source
would have changed the outcome.

### Identical queries

The [call table](dolphinbench-trial-queries-2026-12-15.csv) records 119
successful query calls, including five from the one-sided task. The
[case table](dolphinbench-trial-replay-2026-12-15.csv) aggregates each
trajectory by unique required fact. Replay each query separately on both
frozen binaries, alternating which runs first on private copies of the
same stores. Carry over both effective clocks and the request options.
Remove server-specific snapshot handles. Check the original arm against
the recorded items, previews, window, limitations, coverage and presence
of a cursor. All 119 reproduced. No agent or judge receives this replay.

The following 114 calls are from the mutually graded pairs. Each row
holds agent choices fixed. Counts are task–fact pairs with a source at
rank one, within five, or anywhere on the returned primary pages.

| Recorded queries | Replay server | First | Top 5 | Page | All facts | Empty calls |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Baseline, 53 | Baseline | 7 | 19 | 34/61 | 13/29 | 15 |
| Baseline, 53 | Candidate | 6 | 19 | 34/61 | 13/29 | 15 |
| Candidate, 61 | Baseline | 7 | 20 | 31/61 | 10/29 | 23 |
| Candidate, 61 | Candidate | 8 | 22 | 34/61 | 13/29 | 22 |

The candidate server gains one linked fact on each of three tasks under
candidate queries. Under baseline queries every task has the same count
on both servers. Across all 114 fixed calls the baseline took 77.6 ms
median and 313.0 ms at p95, returning 1,009,474 bytes. The candidate took
88.3 and 391.0 ms, returning 1,073,510 bytes. These are local debug
stdio measurements from one alternating pass. They exclude model time.
Reduced live traffic reflects the actual mix of calls and responses.

### What changed on discordant pairs

| Task | Baseline and candidate linked facts before action | Identical-query check |
| --- | --- | --- |
| Alex 007, gain | 0/1 → 1/1 | Only the candidate server recovers the source on the candidate queries. |
| Morgan 074, gain | 0/2 → 2/2 | Either server finds both with the candidate queries. |
| Riley 087, loss | 1/2 → 0/2 | Either server finds one with the baseline queries and none with the candidate queries. |
| Riley 120, loss | 1/1 → 0/1 | Either server finds the source with the baseline queries only. |
| Riley 169, loss | 1/1 → no checked action | Either server finds the source with the baseline queries only. |

This separates a reproducible retrieval difference from a difference in
agent behavior. The repeated queries do not explain why the agent chose
them. The two versions also exposed different recall guidance.

### Where additional sources were found

The [stage table](dolphinbench-trial-stages-2026-12-15.csv) applies
[selection diagnostics](../../crates/eval-harness/participants/dolphinbench/study_diagnostics.py)
to matched query paths on the frozen candidate only. These are cumulative
unions. Only the original responses entered the conversations. Later probes may add
cost, broaden the request or violate an original constraint and carry
no grade credit.

| Cumulative step | Baseline queries, facts / complete tasks | Candidate queries, facts / complete tasks |
| --- | ---: | ---: |
| Main results | 34 / 13 | 34 / 13 |
| Include secondary previews | 34 / 13 | 34 / 13 |
| Read every continuation | 39 / 15 | 36 / 14 |
| Explicitly include partial matches | 40 / 16 | 39 / 16 |
| Split capped selections into observation windows | 43 / 18 | 41 / 17 |
| Keep the topic and numeric literals only | 43 / 18 | 41 / 17 |
| Keep only the topic | 48 / 20 | 45 / 19 |

Window probes consumed 37 and 23 additional pages respectively. For
the eleven matched candidate failures, only three of 22 facts had a
linked source on the initial pages. Continuing added zero. Explicit
expansion added three. Even discarding qualifiers in the last diagnostic
left 13 facts without a linked source. Increasing the default page size
alone would not address these failures. A useful next test should
distinguish missing query terms from weak ranking, preserve constraints,
and measure incorrect results on unrelated material. The
[query analysis](RECALL_QUERY_EVIDENCE.md) separates shared vocabulary,
numeric constraints and ranking on these same frozen paths.

### Context from published systems

All fifteen pinned tables contained exactly 200 unique task IDs for their
history. The counts below are sums of the released binary outcomes.
The rightmost column is the intersection with our 30 IDs, including
Riley 167. See the [upstream result archive](https://github.com/mem0ai/dolphinbench/tree/81cb6f8405b40a9e76089cef650806a80af06ea2/results/hermes/gpt-5.6-luna).

| Hermes with GPT-5.6 Luna | Published full set | Alex | Morgan | Riley | Same IDs |
| --- | ---: | ---: | ---: | ---: | ---: |
| Built-in | 394/600 | 8 | 8 | 6 | 22/30 |
| Mem0 | 424/600 | 7 | 9 | 5 | 21/30 |
| Honcho | 411/600 | 7 | 7 | 8 | 22/30 |
| Hindsight | 417/600 | 6 | 7 | 8 | 21/30 |
| Supermemory | 355/600 | 6 | 7 | 6 | 19/30 |

Identical task IDs do not control for agent implementation, model, tools,
judge, history ingestion or budget. For example, the
[separate Supermemory report](https://supermemory.ai/research/dolphinbench/)
uses its own agent loop and reports 498/600 in a different configuration.
This local comparison cannot establish parity with any of those results.

### Integrity and cost

* The frozen selection excluded 85 previous tasks. The schedule digest is
  `eb1850629717e56cdca3fb67dede1d2bf50b220b3adcdb654a6133d1d5624184`.
  The aggregate attempt digest is
  `0ecf1f08f37536fcdd154bf8b0afe49b46d386f6f7c0922f11d86fabf8e84671`.
* The 59 completed attempts account for 269 actor responses. The interrupted
  attempt reserves another eight. With 56 distinct judge requests, the
  debit is **333/600**. The actor subtotals including reservations are
  138 and 139. No currency estimate is available. The allowance was for
  these assignments only.
* A second, offline grading pass produced a byte-identical summary using
  the saved receipts. Reconciliation matched all attempt grades, all 59
  graded trajectories, all 119 query calls and both 29-row stage groups.
  The four CSVs contain public task identifiers and numeric diagnostics.
  No transcripts, prompts, source IDs or judge text are included.
* In the attempt table, blank fields are unavailable. `paired` requires
  both grades. Action columns group checks that require the same call.
  `prior_*` applies the earlier-turn boundary. In the replay tables,
  `arm` identifies where the queries originated. Column prefixes identify
  the replay server. Never sum per-call exposure counts across a task.
* The participant and build digests are part of the study. Later changes
  to query performance, Cyrillic analysis or skills have no grade here.
