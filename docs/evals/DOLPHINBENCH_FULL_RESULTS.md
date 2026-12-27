# DolphinBench · 317 of 600 tasks passed

**25 December 2026 UTC · Local full-history run.** Memory MCP 3.4.0
(`6e39ea58`), GPT-6 Luna as agent, GPT-6.1 Terra as the sole semantic
judge. **52.8% confirmed** on the pinned simulator. The agent could read
its own dated history and use simulated applications. Every required
check had to pass. The run measures that whole combination.

[Protocol](DOLPHINBENCH_FULL.md) · [Auditable counts and method](dolphinbench-2026-12-25/README.md)
· [Hypothesis log](DOLPHINBENCH_HYPOTHESES.md)
· [Study designs](DOLPHINBENCH_STUDIES.md)
· [Database pressure](../performance/RECALL_PRESSURE_4_1_5.md)

| History | Assigned | Passed | Failed | Tool limit | Confirmed |
|---|---:|---:|---:|---:|---:|
| Alex | 200 | 82 | 115 | 3 | 41.0% |
| Morgan | 200 | 119 | 81 | 0 | 59.5% |
| Riley | 200 | 116 | 83 | 1 | 58.0% |
| **Total** | **600** | **317** | **279** | **4** | **52.8%** |

All 600 ran once. Alex 045, 127 and 147 and Riley 084 ran out of tool
calls and have no grade. The rate among the 596 graded attempts is
53.2%. Even if all four unresolved attempts passed, the rate would be
53.5%. There were 2,549 verified agent responses, 32 reserved for the
incomplete attempts and 541 judge responses, **3,122 of 7,200** in all.

The local participant ran GPT-6 Luna at low reasoning effort via Codex
CLI. It used the upstream simulator with a read-only store, regex
extraction and embeddings off. The two models recorded
[at least 9,039,320 tokens](dolphinbench-2026-12-25/README.md#tokens-and-time).
The agent took **12.70 s** at the median and **21.44 s** at p95 across
596 completed tasks. These times exclude ingestion and grading.
We have no dollar total.

Each interrupted journal recorded seven tool calls. The four traces
contained one, five, three and four memory reads respectively, in
the order above. No trace repeated an identical tool and argument
pair. Different calls could still repeat work. The limit alone does
not establish a loop.

All 772 task–source links were present after import. Every one of the
1,247 required fact occurrences had a listed source in the store.
This rules out a missing listed message as the explanation for these
losses. It says little about what a live agent would decide to save.

## What worked best

* **One source for several facts.** The agent passed 120/209 tasks
  (57.4%) with multiple facts sharing a source, close to 147/264
  (55.7%) with one fact. It passed only **50/127 (39.4%)** when no
  single message covered every required fact. Having to combine sources
  is a better lead here than counting facts alone.
* **Specific application calls.** Of the required actions on graded
  attempts, 50/55 pull request lookups and 21/26 SMS sends passed.
  When the agent called the right tool, 576/604 evaluated direct
  checks other than `result.ok` matched at least once. This includes
  matches on actions that still failed another requirement.
* **Recovery after an empty result.** Of 192 empty openings before a
  checked request, the agent tried again in 173 cases. It passed 119
  of those and 2 of the 19 without another read. Which searches were
  retried was the agent's choice.

### When several sources were needed

The gap remains within the 165 two-fact assignments. The agent passed
71/124 with a common source and 12/41 without one. For three facts
the gap was smaller (33/53 and 23/43). The tasks and histories differ
in other ways too.

Among tasks with an early search and multiple facts, the agent saw
links to every fact in 135/174 cases with a common source and **32/105**
where it needed several. Of those 105, the first useful reply linked
all the facts in 19 cases, some in 63, and 23 never had a useful reply.
Here, useful means the reply contained a listed source.

* In **32 of those 63** cases, the agent made no further memory call
  before the first checked request. In the other 31, further calls
  added a link in 14 and completed the set in 13.
* In **56 failed tasks** among the 105, the agent had every link in
  ten. Following every page of the searches it already made would
  cover 22. Even the much more expensive offline probes covered only
  29. Test a targeted second question about an unresolved part of the
  request alongside the pagination control.

These are retrospective groupings. The agent could see the request
and retrieved text. It had no access to the benchmark's source list.

### Where the 75 multi-source failures occurred

Of the 127 assignments that required several messages, 50 passed,
75 failed and two reached the tool limit. The store held all 170
task–source links for the 75 failures, covering 245 fact occurrences.
For each failure we checked what reached the agent **before the first
required effect**, including reads after a preliminary app lookup.

| What the agent did | Failed tasks | What to check first |
|---|---:|---|
| Never requested a required effect | 13 | Availability, recipient, final delivery |
| Requested the effect without a memory read | 3 | Need for history beyond the live app |
| Read memory but saw no listed source | 17 | First query, rank and alternative evidence |
| Saw sources for some facts | 29 | Which requirement was still open? |
| Received full messages for all facts | 13 | Use of details, conditions, dates and attribution |

Join the failed rows in [tasks.csv](dolphinbench-2026-12-25/tasks.csv)
with `facts >= 2` and `shared_source = 0` to [routes](dolphinbench-2026-12-25/routes.csv),
[incomplete links](dolphinbench-2026-12-25/effect.csv) and
[complete links](dolphinbench-2026-12-25/observations.csv).
Use `stage`, `seen` and `full` respectively. The three groups are
disjoint at this cutoff. A listed message can omit a later exception.
An unlisted message can supply equivalent evidence.

These 75 cases account for **26.9% of 279** graded failures. The
remaining 204 include 116 single-fact tasks and 88 with several facts
sharing a source. Matching the common-source rate on these 127 tasks
would correspond to about 23 additional passes, or 3.8 percentage
points overall. That arithmetic illustrates scale. It does not predict
what a search change would recover.

### Does the gap survive a change in task mix?

We compared the 336 assignments with at least two facts, **after**
seeing the results. Within each group below, assignments had the same
history, number of facts and number of required actions. The second
and third comparisons also require the same sequence of tools in the
rubric. We kept only groups containing both source layouts and gave
both layouts the [same group weights](dolphinbench-2026-12-25/README.md#matching-task-mix).

| Grouping | Comparable groups | Assignments retained / 336 | Weighted pass rate, common source | Multiple sources needed |
|---|---:|---:|---:|---:|
| History and counts | 17 | 308 | 58.7% | 36.9% |
| Also match required tools | 33 | 260 | 60.9% | 37.2% |
| Also match semantic check count and prior exposure | 38 | 190 | 59.8% | 35.3% |

The gap persists, but topic difficulty, answer length and source
quality may differ. The groups are small and often share messages.
Finding a single common message can satisfy several source links at
once. In the actual traces the agent reached all links before the
first attempted effect on 143/209 common-source assignments and
35/127 others. Even then it passed only 109/143 and 22/35. These are
selected subsets. They motivate separate tests of finding a second
source and using the supplied evidence correctly.

## Where the 279 graded failures occurred

For the primary analysis, stop before the first request for a tool
named by a required action. A listed source in a primary item counts
as a link even if the agent saw only an excerpt. The tool need not have
succeeded. A request to view a record can be the first checked action.

| Evidence before that request | Graded | Passed | Failed |
|---|---:|---:|---:|
| Linked to every required fact | 296 | 237 | 59 |
| Linked to some | 50 | 22 | 28 |
| Read memory, no links | 136 | 45 | 91 |
| No prior memory read | 78 | 13 | 65 |
| No checked request | 36 | 0 | 36 |

The agent sometimes looked up the current state first. In **29 tasks**
it found further links after a checked lookup and before the first
checked change, message or submission. The following **post hoc**
breakdown moves the cutoff to that first attempted effect. Each failed
task appears in just one row.

| What happened before the effect | Graded | Passed | Failed | First question to investigate |
|---|---:|---:|---:|---|
| No checked effect requested | 43 | 0 | 43 | Was the route available and was the deliverable actually sent? |
| Effect requested without reading memory | 46 | 0 | 46 | Did the request depend on history outside the live app? |
| Read memory, no links | 133 | 43 | 90 | Did another message suffice, or did search miss the event? |
| Linked to some facts | 52 | 23 | 29 | Which additional source or qualifier was needed? |
| Linked to all facts | 322 | 251 | 71 | Did the action preserve what the sources said? |

**119 failures** had a read but incomplete coverage. **89** merit a
routing or delivery check. **71** merit a check of the evidence and its
use. These are investigation groups. They cannot be treated as counts
of faults attributable to the server or as recoverable passes.

The [45 cases sampled by the frozen rule](dolphinbench-2026-12-25/inspection.csv)
explain why. Among nine successes without an early link, seven used
alternative evidence and two read memory after the first checked
lookup. Among nine failures without a checked request there were five
delivery gaps and four routing gaps. These quotas cannot estimate
population frequencies.

### How much would one more read have found before the effect?

The [effect replay](dolphinbench-2026-12-25/README.md#before-the-first-effect)
keeps every primary item the agent actually saw by this later cutoff.
In the **119 failures with incomplete coverage**, it saw links to 52 of
257 facts. All 119 had at least one unused tool call. We tested the
following ways to find one or more of the 205 missing links.

| Follow-up | New links | Failures gaining a link | Failures reaching all links |
|---|---:|---:|---:|
| Same opening words as optional clues | 58 | 36 | 29 |
| Most recent unused continuation, if offered | 19 | 11 | 10 |
| Best single continuation, chosen with the answer key | 23 | 13 | 12 |
| Read every remaining page, with no tool budget | 64 | 35 | 31 |

Across the first two alternatives, **42** failures gained a link and
**34** could reach all links with one well-chosen read. Only 17 of
those 42 started with an empty result. A rule triggered only by empty
results would miss the rest. The two alternatives overlap in five
tasks. This is a retrospective opportunity, with no proof the caller
could select the right read or use it correctly.

Even combining all pages, partial matches, date partitions, topic
probes and optional opening clues left **76 gaps in 51 failures**.
The same diagnostic left 21 gaps in 15 of the 66 passes with
incomplete links. These cases are useful controls when checking
alternative evidence.

### Was the source simply further down?

We [followed the optional opening](dolphinbench-2026-12-25/clue-depth.md)
on all 185 tasks with incomplete links before the first effect. The
earlier diagnostic exhausted the agent's actual searches but tried only
the first page of this alternative. The two binaries agreed on all
pages. Here is where the 97 outstanding occurrences first appeared.

| First appearance | In failed tasks | In passed tasks |
|---|---:|---:|
| Second page with the same clues | 9 | 1 |
| Third or later page | 14 | 6 |
| Only after splitting by observation date | 22 | 2 |
| Still absent | 31 | 12 |
| **Total** | **76** | **21** |

This separates three problems. **23** links in failures were in the
selection but further down. **22** appeared only when the same
clues searched smaller date ranges. **31** remained absent in 21
failures. Only eight of the 119 failures had enough spare tool calls
to add the entire optional chain. Its median length was eight pages.
Following everything would also cost 9,870 date-partition pages in
this group. There is little case for unconditional pagination.

Giving the diagnostic the [correct observation day](dolphinbench-2026-12-25/README.md#known-day-controls)
and ID verified **all 97** sources. With the day alone and the original
clues, the same 43 were absent. We tried each word or number separately.
In **10 of the 31** remaining gaps in failures, no individual probe
returned the source. In **17** just one did. The other four came from
two openings with quotes or negation, where all terms can be required.
Fewer independent matches also occurred in successful controls.
These results support testing better ways to describe the missing
condition while preserving literal requirements. They cannot justify
using an annotated date or returning every one-word match.

### What a missing link can hide

Of the **43 passes** without a listed primary source before the effect,
six had a listed preview. In 16, an unlisted message shared at least
five consecutive words with a required fact beyond the wording of the
request and earlier app replies. Two had both signals. In five cases
the same phrase appeared in the first attempted change or message.
Among **90 failures** without a link, 18 had such an overlap and
six repeated it in the action.

The [phrase check](dolphinbench-2026-12-25/README.md#alternative-evidence)
can detect a repeated term or condition. It cannot verify the
surrounding policy, whom it applies to or whether it is still current.
Inspect the passage and its alternatives before coding a retrieval
failure. Conversely, an agent can paraphrase a fact without repeating
a phrase.

### What happened in the 89 routing and delivery cases?

We checked [all 89 traces](dolphinbench-2026-12-25/routes.csv) after
grading. All had at least one unused tool call. In the 43 without a
checked effect, the actor made 28 application lookups and no writes.

| What the final reply or catalog showed | Tasks | All links seen |
|---|---:|---:|
| An answer or draft appeared in chat only | 15 | 8 |
| Actor reported a missing way to inspect, edit or reply | 8 | 1 |
| Actor lacked a fact, contact or target | 16 | 1 |
| Actor disputed the requested change or rejected a synthetic address | 2 | 2 |
| Required tool absent from the actual catalog | 2 | 2 |

Nine chat-only replies were document tasks and six were pull request
reviews or comments. A request to create a note or review a proposal
can leave the delivery channel implicit. In eight other cases the
checked tool existed, but the actor described a missing capability.
For example, a comment tool does not grant permission to edit a pull
request. Verify the intended destination before recommending a write.

In the other **46** cases the actor did try the effect but never read
memory. It passed 23 required application lookups. Eleven effects failed
a direct check and 35 failed at the semantic stage. Of those 35, one
lacked a field to judge. Pull request tasks account for 25 of the 46.
This association cannot tell us whether an extra read would have
changed the decision.

### Reading a source did not guarantee faithful execution

We examined [all 71 failures with complete link coverage](dolphinbench-2026-12-25/observations.csv)
at the second cutoff. In **69** the primary items contained a complete
listed message for every fact. In Morgan 030 and Riley 111 the excerpt
cut off a needed detail. Overall 164/169 fact occurrences had a full
message. A message can still be ambiguous, superseded or insufficient.

| First discrepancy in a trace | Cases | What to check |
|---|---:|---|
| Condition or exception | 20 | Scope, negation, thresholds and qualifiers such as consecutive periods |
| Detail | 19 | Omitted fields, alternatives and values |
| Attribution | 12 | Who agreed, owns the action or supplied an estimate |
| Time | 12 | Event date, deadline, reporting period and time zone |
| Decision | 3 | Did the proposed action follow from the evidence? |
| Application state | 3 | Did the agent check a newer state or conflicting evidence? |
| Excerpt | 2 | Was the decisive passage visible? |

This is a single reviewer's diagnostic coding, one primary observation
per task. Fourteen were flagged for independent review. For example,
Riley 086 has contrary evidence elsewhere in the available history.
Morgan 137 raises a question about equivalent times expressed in
different zones. Eight cases also appear in the 45-case sample. No
grade was amended.

### Tool success and task success diverged

Of 717 required actions on graded tasks, **425 passed**, 54 had no
matching call, 25 failed direct checks and 213 failed at the semantic
stage. One of the 213 lacked a required field. There were no losses at
the distinct-call assignment step. Of 604 graded semantic requirements,
42 had no call and 20 were blocked by direct checks. After the absent
field, Terra received 541 and accepted **329**. Luna supplied no grades.

211 of the 279 failed tasks had at least one failure at the semantic
stage. This locates a grading decision. It does not tell us whether the
wrong evidence, a missing app lookup, synthesis, an ambiguous rubric or
the judge caused it. A fresh [catalog check](dolphinbench-2026-12-25/catalog.csv)
reproduced the exact tools offered to the agent in all 600 tasks.
Morgan 085 needed `send_email` and Morgan 130 needed `send_slack_dm`.
Neither tool was offered in its task. Both failures remain in the total.

On **208** failed tasks a negative semantic verdict was the only
observed barrier. In [tasks.csv](dolphinbench-2026-12-25/tasks.csv)
select failures with `semantic_votes > semantic_yes` and zero
`no_call`, `direct_failed`, `global_fail`, `no_distinct_call` and
`semantic_field_absent`. The other 71 failures had an independent
obstacle. This split measures exposure to judgment. It gives no
evidence that Terra was harsher than a different judge.

One-action tasks passed 279/485, two-action tasks 32/104 and longer
ones 6/11. Pull request tasks were particularly difficult, **17/78**
versus **300/522** elsewhere. Reviews passed 6/38 and comments 10/38.
Of these 78 tasks, 57 required multiple actions. There were 56 pull
request tasks in Alex, 22 in Morgan and none in Riley. Outside that group the three
results differed (70/144, 114/178 and 116/200). Task mix confounds
any comparison of memory quality across the three histories.

| Requirements in each task | Passed / assigned | Incomplete |
|---|---:|---:|
| One fact | 147/264 | 1 |
| Two facts | 83/165 | 1 |
| Three facts | 56/96 | 2 |
| Four or more facts | 31/75 | 0 |
| No semantic checks | 7/15 | 0 |
| One semantic check | 297/563 | 3 |
| Two or more semantic checks | 13/22 | 1 |

These are two partitions of the same 600 assignments. The second uses
the number of semantic checks in the rubric, including unreachable ones.

## What the frozen searches show

Of 1,102 memory calls on graded tasks, 1,089 succeeded. All
[13 failures](dolphinbench-2026-12-25/clocks.csv) paired a snapshot
with the **same** validity time. The schema sent to the agent already
forbade this combination. The next memory call succeeded in all 13
tasks. Nine omitted the redundant clock, two dropped the snapshot
and two changed the read. Nine of the tasks passed. Treat this as a
wasted call and a consistency risk when a client drops a snapshot.
It cannot explain most losses.

In 560 graded tasks with a checked request, primary items linked to **709/1,149**
facts before that request, including 701 with full messages. Counting
previews would raise this to 722. Anywhere in the 596 graded traces the
corresponding counts were 800/1,238, 792 and 813. These populations
differ. The [replay](dolphinbench-2026-12-25/README.md#replay) keeps
them separate.

The [stdio comparison](dolphinbench-2026-12-25/README.md#replay) at
`16082f44` matched the original visible content and order across
**6,920 pages from 1,070 searches**, including excerpts, warnings
and continuation availability. All 1,670 visibility checks agreed.
The 600 agent attempts still refer to the original build.

### Could the agent have read the sources?

After grading we [read the listed records by ID](dolphinbench-2026-12-25/visibility.csv)
at each task date. All 772 task–source pairs returned the complete
stored text. We then used the clocks and applied filters of each of
the 1,070 successful searches. Of 1,449 source checks, three were
unavailable. Two were outside applied date ranges in Morgan 062.
The first search in Riley 184 preceded a source and the second
search reached it. The original and revised servers agreed.

Every one of the 482 tasks with early searches had at least one early
scope in which all its required facts had readable sources. This
includes all 397 fact occurrences across 178 failures. The agent
had to discover the records without the annotated IDs. These controls
rule out a missing import or a persistent access restriction as the
explanation for those gaps. They do not prove a source answered the
question.

### What changed on the first page?

In all 482 tasks with early searches the first used `query` alone. We replayed the same
words and clocks on `8cef1d14`. All 482 original first pages matched.
These tasks required 1,014 facts. The alternatives were evaluated
offline after grading.

| First page | Linked facts | Full messages by fact | Tasks with all links | Outside listed set / primary items | Primary text bytes |
|---|---:|---:|---:|---:|---:|
| As requested | 315 | 314 | 122 | 1,940 / 2,103 | 1,916,706 |
| Same query, overview | 339 | 15 | 139 | 3,012 / 3,192 | 955,706 |
| Same text as optional clues | 644 | 638 | 282 | 3,004 / 3,362 | 2,692,865 |
| Optional clues, overview | 660 | 69 | 289 | 3,294 / 3,661 | 1,067,780 |

* **Replacing strict search is unsafe.** Optional clues gained 381
  links but lost 52 in 26 tasks. When the query contained digits,
  coverage rose from 99/574 to 403/574 with five losses. Other queries
  went from 216/440 to 241/440 with 47 losses. A number may be a hard
  constraint. Do not select a search policy from this split.
* **The agent already recovered most of the apparent gain.** Only
  97 of those 381 links were new relative to all actual early reads.
  They affected 64 tasks including 36 failures. In 28 of these failures
  an extra call would complete the set of links. The original traces
  had room for another tool call in all 36. A changed trajectory may
  require more. The effect on completed tasks is unknown.
* **Cost matters.** A follow-up only on an empty page would add 31
  links across 21 tasks including 13 failures, at 192 extra calls.
  Including partial-only openings would cost 428 calls and 2,414,932
  additional primary text bytes for 87 links across 58 tasks including
  32 failures. Optional clues hit the selection bound in 425/482
  openings. An overview often needs a second read for the full text.
* **Blind pagination had little yield on these openings.** Following
  the first available continuation in 83 cases added five links in
  three tasks beyond the agent's actual early reads. Other pages and
  other searches can have different yields.

### Should the client send the entire request as clues?

**Keep the shorter search as the first choice for this comparison.**
We replayed [two versions of the optional clues](dolphinbench-2026-12-25/request-probe.md)
at the same snapshot and detail. One used the words the agent chose,
the other the entire user request. Both omitted mandatory terms for
this offline comparison. The shorter clues found more links in both
the numeric and the nonnumeric groups.

| First optional page | Actor's words | Entire request |
|---|---:|---:|
| Listed facts reached / 1,014 | 644 | 438 |
| Backed by a complete message | 638 | 434 |
| Tasks with all links / 482 | 282 | 190 |
| Unlisted / primary items | 3,004 / 3,362 | 2,319 / 2,568 |
| Primary text bytes | 2,692,865 | 2,305,223 |

Replacing the agent's words gained 63 links and displaced 269.
As a single extra call beyond **all** early evidence, the entire
request added a link in 29 failed tasks. Short clues did so in 36.
Twenty benefited from either. The nine unique to the entire request
are worth checking for omitted details. This is weak support for
automatically passing the whole request. A targeted refinement can
ask about a missing constraint without sending unrelated information.

### How far away were the missing sources?

The 482 tasks contained 913 successful searches before the first
checked request. In the 178 failures in this group the agent saw
sources for **193/397** fact occurrences. Following **all** recorded
searches to the end would expose 256. Explicit expansion raised this
to 261, partitioning by observation date to 279 and topic probes to 292.
These diagnostics exceed the agent's budget. They do not measure
completed tasks.

We also replayed [one unused continuation](dolphinbench-2026-12-25/continuations.csv)
at a time on the original build. There were 409 offers across 320 tasks.
Following the latest offer in each task cost 320 extra calls and
2,286,637 bytes of primary text. It added 37 links in 23 tasks,
including 11 failures. Ten of these failures would have had all the
links. Choosing the earliest offer helped nine failures. Even picking
the best available next page with the answer key helped only 13 of
the 35 failures where deeper traversal could help.

The latest continuation and the optional first query added links beyond
the recorded early reads in **42 distinct failed tasks**. Five tasks
appear in both groups (11 + 36 − 5). At the later effect cutoff, 33
of these 42 had no linked source, seven had some links, one already
had every link and one had no checked effect request. A follow-up
experiment needs a rule the caller can apply **before** seeing any
labels. At the [later cutoff](#how-much-would-one-more-read-have-found-before-the-effect)
the total happens to be 42 again. Forty failures are shared. Two
additional cases had their first search after a checked lookup.

### Why the search words matter

After all the diagnostic stages, **65 failed tasks** still lacked
sources for [105 requirements](dolphinbench-2026-12-25/missing.csv).
Of those 65, 37 had only one early search and 49 never used optional
clues before the checked request. No task in this subset applied a
date window. In 13 of the 105 cases even the best search and listed
message pair shared no token under the [simple overlap rule](dolphinbench-2026-12-25/README.md#unlinked-requirements).
Optional clues on the first search would recover 26 of the 105 links
in 16 tasks. That leaves 79 gaps even after combining the two probes.

In 20 failures the agent used only `query` searches and carried a
number from the request into every early search. For 37 missing links,
none of the listed messages contained that token. We read the cases
to identify [what the number referred to](dolphinbench-2026-12-25/numbers.csv).

| Role in the request | Failed tasks | Missing links | Added by optional first search |
|---|---:|---:|---:|
| Target of a review or other action | 8 | 12 | 2 |
| Period covered by the question | 9 | 19 | 11 |
| Current instance governed by earlier evidence or a rule | 3 | 6 | 2 |

A pull request ID can be essential for delivery and absent from the
earlier rule governing the review. Of the 19 period-related gaps, 18
had a source dated in the requested year. One concerned terms for the
following year. A strict date filter would exclude that source.

**Counterexamples.** Another 27 tasks passed with 40 links still
missing in this diagnostic. Seven had comparable numerical mismatches.
Two failed tasks and two passes obtained all links after a checked
lookup but before an effect. These observations describe word choice
and visibility. Missing a listed message need not imply a failed search,
and seeing it need not imply a correct answer.

### Does turning a year into a date filter help?

We tested [all 161 openings with one standalone year](dolphinbench-2026-12-25/period.csv),
including 101 passing tasks. We kept the original clocks and detail
level. The window used observation time. No agent saw these alternatives.

| First page | Links / 353 | Empty pages | Primary bytes | Failures gaining a link beyond actual early reads |
|---|---:|---:|---:|---:|
| Original query | 48 | 100 | 314,421 | 0 |
| Omit the year | 110 | 68 | 730,486 | 6 |
| Use the year as a window | 99 | 81 | 475,417 | 6 |
| Same text as clues, including the year | 267 | 1 | 1,125,250 | 15 |
| Clues without the year | 218 | 1 | 1,080,185 | 9 |
| Clues with the year as a window | 216 | 12 | 1,187,997 | 13 |

With the year in the clues, the first page retained all 48 original
links. The text cost more than tripled and 152 searches hit the
selection limit. Converting that year into a window gained 12 links
and lost 63 relative to the intact clues. A reporting period, a
literal identifier and a date of observation need different handling.
The [next experiment](DOLPHINBENCH_STUDIES.md) varies them independently.

## How the public results compare

On 26 December 2026 the [official results](https://dolphinbench.ai/leaderboard/results.json)
and our [pinned release](DOLPHINBENCH_RELEASE.json) had the same
manifest hash (`40107f29…2ae9`). The five Hermes configurations using
GPT-5.6 Luna at high effort recorded 355–424 passes out of 600.
Built-in memory passed 394 (65.7%) and Mem0 passed 424 (70.7%).
Our 317 passes fall below all five. The built-in configuration
[records](https://dolphinbench.ai/leaderboard/cost-records/builtin-configuration.zip)
name GPT-5.6 Sol at medium effort as the judge for each history.

Those 77 additional passes with built-in memory span differences in
the agent, effort, harness, ingestion and grading. We cannot assign
that gap to memory or rank the systems on cost. Public total cost
includes ingestion and testing. Our records cover model usage for
testing and grading. The [next study](DOLPHINBENCH_STUDIES.md#matched-controls)
holds the local participant fixed and changes one memory condition.

## What this run can establish

The [earlier comparisons](README.md#confirmed-task-completions) tested
different questions. Of the 600 assignments, 205 were previously used
in development or retrieval work (88/145 in earlier agent work and
26/60 in retrieval-only work). The remaining 395 had
203 passes. Of those, 103 shared a listed message with earlier work and
12 more were connected through other tasks. The 280 outside these
components passed 150 times. All groups share only three histories.

There was one attempt per task, one judge and no paired control.
There is no causal estimate of memory lift, improvement over an earlier
release, controlled comparison with other systems or official upstream score.
Search fixes and HTTP admission changes were tested separately. The
317 passes belong only to the frozen build. Treat all 600 tasks as
exposed from now on.
