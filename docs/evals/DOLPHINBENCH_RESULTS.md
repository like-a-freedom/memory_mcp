# DolphinBench paired results · 15 December 2026

GPT-6 Luna completed every required action on **13 of 30 scheduled tasks
with history** and **1 of 30 with empty memory**. Twelve tasks passed only
with history. One passed in both conditions, sixteen failed in both, and
one history attempt reached the tool limit. No task passed only with empty
memory. The difference in confirmed passes is 40 percentage points on this
development sample.

[Protocol and reproduction](DOLPHINBENCH_LOCAL.md) ·
[Per-attempt counts](dolphinbench-local-2026-12-15.csv) ·
[Release pin](DOLPHINBENCH_RELEASE.json) ·
[Failure analysis and overview replay](DOLPHINBENCH_DIAGNOSIS.md) ·
[Subsequent nine-pair server comparison](DOLPHINBENCH_SERVER_COMPARISON.md#verified-result)

## Scope and controls

* The three test panels cover 30 distinct tasks, 5% of the release.
  Each persona contributes ten. Selection used the release hash and task
  identities, excluded all earlier schedules and alternated condition order
  within each persona. The last three pairs followed the stopping rule
  recorded in `66121ba2`.
* Each attempt received a fresh application workspace and a read-only
  memory connection. Within a pair the model, tools, dated prompt, server,
  application state and limits matched. Only the history differed. Each
  attempt allowed eight model responses and seven tool calls in total.
* Codex CLI 0.179.0-alpha.3 confirmed isolated dynamic tools. GPT-6 Luna
  at low effort acted and separately judged recorded actions without tools.
  The pinned grader applied the original direct checks, semantic prompts
  and distinct-call rules. Identical judge inputs reused recorded verdicts.
  Sampling is controlled by the CLI. Errors of the two roles may correlate.
* The release contains 600 version-2 tool-trace tasks. Fifteen need only
  direct checks, 385 use version 1 semantic judging and 200 use version 2.
  All 30 selected tasks include semantic checks. The separate
  [offline import test](DOLPHINBENCH_IMPORT.md) processed 600 synthetic
  results. It establishes format and verification coverage only.

These are local diagnostics on previously studied histories. Raw ingestion
bypasses the agent's decision about what to remember. The official judge was
not used, and no submission was made. Neither the full 600-task success rate
nor the effects of individual server changes can be inferred from this sample.

## History integrity

The [upstream release](https://github.com/mem0ai/dolphinbench/tree/81cb6f8405b40a9e76089cef650806a80af06ea2)
derives 13,539 single-message inputs from 11,147 original sessions.
The normal `remember` path ingested batches of 32 at the recorded timestamps
with regex entity extraction and embeddings disabled. Every accepted source
was read back by ID, including continuations, and matched the original text
exactly before the store was frozen.

| History | Offered | Verified | Rejected |
| --- | ---: | ---: | ---: |
| Alex | 5,011 | 5,010 | 1 |
| Morgan | 3,400 | 3,399 | 1 |
| Riley | 5,128 | 5,128 | 0 |
| **Total** | **13,539** | **13,537** | **2** |

The credential filter returned `invalid_content` for two inputs. Both
rejections were retained. No content was rewritten or exempted. Every one
of the 61 required fact references in the graded history attempts had at
least one annotated source in the frozen store.

## Results before the numeric search change

Task columns use scheduled denominators. A task passes only when every
check passes. Check columns cover graded attempts only.

| Panel | Server revision | Graded runs | History passes | Empty passes | History checks | Empty checks |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| memory-3 | `4671e9a6` | 30/30 | 4/15 | 0/15 | 19/52 | 6/52 |
| memory-4 | `bbcb3314` | 23/24 | 8/12 | 0/12 | 26/35 | 2/39 |
| memory-5 | `bbcb3314` | 6/6 | 1/3 | 1/3 | 4/9 | 4/9 |
| **Total** | | **59/60** | **13/30** | **1/30** | **49/96** | **12/100** |

| Persona | Pairs graded | History passes | Empty passes | History only | Empty only | Difference on complete pairs |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Alex | 9/10 | 3/10 | 1/10 | 2 | 0 | +22.2 pp |
| Morgan | 10/10 | 4/10 | 0/10 | 4 | 0 | +40.0 pp |
| Riley | 10/10 | 6/10 | 0/10 | 6 | 0 | +60.0 pp |
| **Total** | **29/30** | **13/30** | **1/30** | **12** | **0** | **+41.4 pp** |

Alex 022 reached seven calls with history. Its four checks are ungraded.
The empty attempt failed. No replacement was drawn. Restricting the
comparison to 29 complete pairs gives 13 against 1. The last column
divides the difference in discordant counts by fully graded pairs. The
headline difference uses all 30 scheduled pairs.

## Where actions failed

The grader groups checks by required action. A group needs one call
satisfying all its checks and a distinct assignment across actions. The
following categories are mutually exclusive, applied after grading.

| Action outcome | History | Empty |
| --- | ---: | ---: |
| All checks satisfied | 20 | 9 |
| No matching application call | 4 | 11 |
| No candidate satisfied the direct checks together | 2 | 2 |
| No directly eligible candidate met all semantic requirements | 10 | 16 |
| Eligible call already needed by another action | 0 | 0 |
| **Required actions in graded attempts** | **36** | **38** |

The semantic category includes missing fields. A failed requirement does
not necessarily imply a judge request. The agent made 47 application calls
with history and 44 with empty memory, including reads.

With history the agent made 58 memory calls. One combined a cursor with
an incompatible option. Of the 57 successful query openings, 54 used the
narrative date. Twenty-three of 29 queries containing digits returned
nothing, compared with three of 28 others. All 67 empty-control reads
returned no records. These counts describe the agent's chosen queries.

An annotated source appeared for 33 of 61 required facts. A full source
was visible for 32. Four tasks passed without a listed source and five
failed despite seeing at least one. Other records may carry equivalent
evidence. Source visibility alone cannot establish what the agent used.

## Offline retrieval replay

The stored agent and judge decisions were held fixed. Both recorded clocks
and the application window were preserved on every query. No fact labels
or expected answers entered the requests. Each row counts distinct required
facts per task with at least one listed source ID, then sums across tasks.

| Search procedure on the same 57 openings | Visible facts out of 61 |
| --- | ---: |
| Original first pages | 33 |
| Original search through all cursors, 180 pages including openings | 37 |
| Original search plus optional expansion, 96 additional pages | 45 |
| First pages after the numeric fix in `f9bddfeb` | 37 |

A full cursor traversal and an expansion are diagnostic upper bounds for
these specific queries and options. They exceed the agent's action budget.
The two counts of 37 concern different procedures. Compare the candidate
only with the original first pages.

The search index could split signs, fractions and identifiers into separate
terms. The fix requires the complete numeric spelling before limiting the
result set, independently for canonical names and aliases. Descriptive
search may relax words while still requiring every numeric value. The
first-page ID sequence changed on ten openings. Nine previously empty
queries returned records, and one lost its old prefix. No opening lost an
annotated fact. Two openings added four facts in total. For 24 of 61 facts
the candidate's first pages still showed no listed source.

The [separate retrieval control](DOLPHINBENCH_RETRIEVAL.md) covered 108
queries without digits under four modes. It checks for regressions outside
the change. No agent or judge was rerun on the candidate. Its effect on
task completion remains unknown.

## Response allowance

These counts cover the extended study. They are conservative response
accounting, with no price or invoice implied. Incomplete attempts keep
their entire per-attempt allowance. A closed, untouched suffix costs zero.

| Panel | Scheduled runs | Graded | Incomplete | Unstarted | Actor responses | Reserved | Judge responses | Accounted |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| binding-1 | 12 | 10 | 2 | 0 | 38 | 10 | 0 | 48 |
| memory-1 | 24 | 9 | 4 | 11 | 37 | 20 | 3 | 60 |
| memory-2 | 30 | 0 | 1 | 29 | 0 | 8 | 0 | 8 |
| memory-3 | 30 | 30 | 0 | 0 | 138 | 0 | 16 | 154 |
| memory-4 | 24 | 23 | 1 | 0 | 107 | 8 | 18 | 133 |
| memory-5 | 6 | 6 | 0 | 0 | 30 | 0 | 6 | 36 |
| **Total** | **126** | **78** | **8** | **40** | **350** | **46** | **43** | **439** |

Allow another 18 for preflight responses and two for uncertain internal
CLI activity. Total accounted **459 of 500**, leaving 41 unused. The last
three panels used 323 including eight reserved. The stopping rule was met.

The first two panels used a CLI that did not confirm isolation. The third
stopped when the upstream validator rejected a participant limit in the
settings. The limit moved to the private controller. The first three
panels contribute to accounting and exclusions only. No exposed or
unstarted task from these panels entered the 30-pair comparison.

## Audit trail

The [CSV](dolphinbench-local-2026-12-15.csv) concatenates the count-only
`study_report.py` exports in schedule order. `panel` selects the schedule.
`position` is the order within a pair. Read `task` as a three-character ID.
Blank outcome cells are unavailable. `facts` and `checks` describe the
task even when it did not run. `responses_or_reserved` is the actor count
or full reservation, excluding the judge. For the primary comparison
filter to `memory-3`, `memory-4` and `memory-5`. Use all scheduled rows
for the task denominator and only `complete` rows for diagnostic counts.

The [reporter](../../crates/eval-harness/participants/dolphinbench/study_report.py)
replays each grade before joining sources. The public counts contain no
prompts, messages, credentials, application arguments or judge replies.
The private recordings and stores are required for an independent replay.
The debug binaries used here have the following SHA-256 digests.

| Revision | Binary SHA-256 |
| --- | --- |
| `4671e9a6` | `d6a4a65ac07bd4b45f9de6aa051691d343afebbe05d2b2b6f38471cf4a9c53a6` |
| `bbcb3314` | `c6ccc56f52de67f28b75d7eefde5e010de1b85c9168a21cf80eecd983219e9e0` |
| `f9bddfeb` | `7b7a16a6ad97e79143a5515117ae38a6ddd38529fafff9af4618b1d3ec6cea1d` |
