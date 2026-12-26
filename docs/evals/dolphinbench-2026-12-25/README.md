# Evidence for the 25 December full run

[Results](../DOLPHINBENCH_FULL_RESULTS.md) · [Frozen protocol and amendment](../DOLPHINBENCH_FULL.md)
· [Participant and replay commands](../DOLPHINBENCH_LOCAL.md)
· [Pinned upstream release](../DOLPHINBENCH_RELEASE.json)

Use the CSV files to recount observations. They omit raw messages,
queries, answers, call arguments, model text, public memory IDs, private
handles and judge prompts. Only the original local stores, transcripts
and receipts permit a fresh audit of source passages and grades.
This is a local study. It has no controller submission or upstream score.

## Boundaries and provenance

The participant used Python 3.13, Codex CLI 0.179.0-alpha.3, a private
application workspace and one read-only memory copy per task. The actor
received the original dated request and the dynamic tool catalog.
The controller disabled host skill discovery. The server used regex
extraction with embeddings off. Interactive decisions about storage
and the production HTTP profile were outside the trial.

| History | Offered | Stored and read back | Required fact occurrences | Distinct listed sources summed by task |
|---|---:|---:|---:|---:|
| Alex | 5,011 | 5,010 | 393 | 245 |
| Morgan | 3,400 | 3,399 | 354 | 246 |
| Riley | 5,128 | 5,128 | 500 | 281 |
| Total | 13,539 | 13,537 | 1,247 | 772 |

Two nonempty messages failed the credential filter. Every listed source
was stored. One message can support several requirements. The release
contains 1,057 distinct required facts and 576 distinct listed sources
when keyed by history and counted once across tasks. Tasks linked by
shared listed sources form 417 connected components. Of these, 330 are
singletons. The largest contains 34 tasks. Even disconnected components
can depend on the same history.

`89ee437f` introduced the single-arm schedule used here. The operator selected
Terra alone while the actor was running, before any judge reservation.
The schedule retains its original model field. The recorded runtime and
all 541 judge request identities agree on `gpt-6.1-terra`. The actor
is `gpt-6-luna`. We replayed grading without model access and obtained
the same grades. No replacement attempts, Azure or leaderboard upload.

| Private artifact | SHA-256 |
|---|---|
| 3.4.0 server at `6e39ea58` | `0c973ebb8b44a086af6230f4a1bf0c5b9e6ec181e966d1e85351f62a792b660e` |
| Schedule | `30c6ed8ced1cabe2ab91c1a88de76b4edb8656ebe4993fff29890d0f7f819297` |
| Attempts | `a9a84e478ac9a446025b111eeeb187c5e9585f645cda86d6bbbb31a222378e3e` |
| Judge runtime | `88270102fcdf11e29030816663b501dd518b6231dfd3296bb472dba802454427` |
| Grades | `512a4a1e5e295e3e40f4e72b3d8c26b2050d6003c643a2aff0e776c8da0f3d75` |
| Offline search at `8cef1d14` | `5bee0193f462fbc5a1509b9e15768905598c82218fc1816ad813f5eed7a353c4` |
| Offline source checks at `7fb3745d` | `f59d2b4eb999f371dd1929507c39937c2654a2b057684eb2e47792d9e5c3a0b1` |
| Complete page comparison at `16082f44` | `6e0cffe3062ef2a9b3ba0ac8948bc35b5b33aadf8376bced47d5d03a0aec39bd` |
| Synthetic wording and skill check after `2a6b587e` | `97c5a3adeadd5e1096d7eb628ed714a45f9da6fd9436c988c507ec11f78436e2` |

## Tokens and time

The 600 assignments used **at least 9,039,320 tokens**. This counts model
input and output for the agent and judge. The local import, offline
diagnostics, earlier pilots and development work are outside this run.
Codex CLI supplied no dollar total. A missing price is unknown.

| Model and scope | Responses with counters | Input | Of which cached | Output | Total |
|---|---:|---:|---:|---:|---:|
| Luna, 596 completed tasks | 2,549 | 8,273,314 | 5,027,093 | 207,222 | 8,480,536 |
| Luna, 4 partial journals | 28 | 76,894 | 57,386 | 1,041 | 77,935 |
| Terra, all judgments | 541 | 443,687 | 0 | 37,162 | 480,849 |
| **Recorded** | **3,118** | **8,793,895** | **5,084,479** | **245,425** | **9,039,320** |

Luna accounts for **8,558,471** tokens. Across both models, **3,709,416**
input tokens were uncached. Output includes 48 reasoning tokens for
Luna and 2,757 for Terra. Cache writes were zero. To estimate a future
bill, price uncached input, cached input and output separately for each
model. Counting cached or reasoning tokens again would inflate usage.

Completed agent sessions and verified judge receipts account for
**8,961,385** tokens. Four interrupted sessions lack final receipts.
Their journals each contain seven usage events. The budget charged all
eight slots per session, including one with no recorded usage. This
explains the difference between **3,122** budget slots and **3,118**
recorded responses. The four unresolved slots have unknown cost.

Across 596 completed tasks, combined tokens per task had a median of
**12,870** and p95 of **34,872**. Agent time had a median of **12.70 s**
and p95 of **21.44 s**. The upstream runner timed the participant from
entry to return, including local server startup, model calls, tools
and shutdown. It excluded history preparation and deferred grading.
No duration was available for the other four tasks. The figures
include many operations beyond `recall`.

### How to check the totals

Join [usage.csv](usage.csv) to [tasks.csv](tasks.csv) by history and
task. Unprefixed counters describe the agent. Sum `input_tokens`,
`output_tokens`, `judge_input_tokens` and `judge_output_tokens` once.
The four partial rows have no judge or duration. For completed tasks,
zero judge tokens means no judge call. All 541 judge inputs were distinct
in this run. If a later run reuses a verdict, count its receipt once.
Sort the 596 completed rows separately by combined tokens and by
`duration_ms`. Average positions 298 and 299 for each median. Use position
567 for p95. Positions start at one. Durations retain three decimal places.

For the local audit, we checked the grade file hash above, all 596
evidence digests and all 541 judge receipt hashes. We matched completed
sessions to controller hashes and token ledgers. For each recorded response,
the last usage increment matched its ledger entry. The running sums matched
the native cumulative counters, including in the four partial journals.
The public CSV permits arithmetic checks without exposing the private traces.

## Row keys and denominators

Join by `persona` and three-character `task`. Keep leading zeroes.
An empty value means unavailable or inapplicable. A stored zero is a
measured count or false indicator.

* [tasks.csv](tasks.csv) contains **600** assignments. `facts`, `checks`
  and `required_actions` describe the released rubric even on incomplete
  attempts. `responses_or_reserved` is charged to the actor. A pass
  requires every action and every global check. The four incomplete
  tasks account for 26 checks (six semantic) and ten actions. Their
  grades are blank. `prior_assignment` follows the protocol's exposure
  list. `source_group` is the smallest task key in a connected component.
  `prior_overlap` distinguishes assigned, direct, indirect and separate.
  `shared_source` means the intersection of listed source sets across
  all required facts is nonempty.
* [catalog.csv](catalog.csv) compares **600** fresh simulator catalogs
  with each task's original private tool configuration. After verifying
  the release digest, start the released runner's test apps in a new
  temporary workspace for each task. Use only `tools/list`. Check for a
  complete page, empty call log and unchanged app-state digest. Apply
  the participant's `dynamic_tools` conversion. All definitions matched
  the recorded tools in order after removing the memory tool, including
  the four ungraded attempts. `offered` and `needed` count distinct app
  tool names. `missing` lists required names absent from the catalog.
  An available name does not prove a specific action was feasible.
* [visibility.csv](visibility.csv) has **1,670** after-grade probes per
  build. The original, `7fb3745d` and `16082f44` produced identical counters. We
  keep one copy without the binary digest. Follow the
  [direct read instructions](../DOLPHINBENCH_LOCAL.md#check-direct-source-access).
  The 600 rows with `order=0` use the task date. The other 1,070 use
  both returned clocks and the applied range of each successful search.
  Join the latter to `reads.csv` by task and `order`. Each probe took one
  page here. A full, verified message through a direct ID read can
  establish availability even if the actor never saw the source.
* [actions.csv](actions.csv) records the **717** required actions on
  graded tasks, one row per action, including absent calls. Required
  actions can outnumber calls to a given tool. The actor made 851 app
  calls, including auxiliary lookups and repeated calls. `tool_available`
  uses the catalog actually offered. `tool_replies_before_request` counts
  all earlier replies before the first request for that tool, even if it
  failed. A blank means no such call. No model response in these graded
  traces proposed parallel calls.
* [checks.csv](checks.csv) contains **1,894** required checks on graded
  tasks, indexed from one within the task. The upstream grader first
  filters calls by tool and direct requirements, then checks required
  fields and assigns distinct matching calls. `matched` means at least
  one eligible candidate passed that check. `assigned` is the upstream
  grader's assignment flag in this local replay. It can be false when the
  field matched but the action failed. A global check has no action.
* [reads.csv](reads.csv) contains **1,102** memory calls from those
  tasks. `order` counts all tool replies starting at one. `when` uses the
  first request for any required tool. 939 reads preceded it, 75 came
  later and 88 belong to tasks with no such request. `new_facts` credits
  the first primary item linked to each requirement. `source_bytes`
  counts UTF-8 bytes of primary text only. `filtered` means an applied
  window. Two searches asked for a window without specifying an axis
  and received an ambiguity warning.
* [clocks.csv](clocks.csv) covers **13** rejected reads in 13 tasks.
  `previous` points to the most recent reply with the supplied snapshot.
  `same_valid_at` compares instants in UTC. `next_order` is the next
  memory read, successful in all cases. `omit_clock` and `omit_handle`
  remove just that argument. `changed_read` covers other edits.
  `same_clocks` compares both returned instants to the original reply.
  The archived `recall` schemas were identical on 596 graded attempts.
  They explicitly exclude a snapshot with either clock. The participant
  sends dynamic tool descriptions and input schemas. It does not attach
  MCP skills to the agent's prompt.
* [inspection.csv](inspection.csv) contains the **45** observations
  selected by the [frozen sampling rule](../DOLPHINBENCH_FULL.md).
  [observations.csv](observations.csv) contains **71** manual diagnoses
  after grading. `review=1` flags a possible interpretation issue or
  competing evidence. The two tables overlap by eight keys.
* [routes.csv](routes.csv) covers **89** failures at the secondary
  cutoff. Each task had one kind of required effect, sometimes twice.
  `app_lookups` lists the observed application reads in order.
  `linked` counts primary links anywhere in the trace. For `no_read`,
  `pattern` is the action failure stage. For `no_request`, one reviewer
  checked the tool list and final answer. `unavailable` means the checked
  tool was absent. `access` means the actor described a missing capability
  despite the checked tool being present. `target`, `contact` and
  `missing` distinguish an unfound record, recipient or other information.
  `conflict` records a disputed premise and `simulation` a refused
  synthetic address. `chat` means substantive content in the reply
  without a reported blocker. A reported blocker takes precedence over
  a draft. These labels describe visible behavior, without inferring
  intent or rescoring the task.
* [openings.csv](openings.csv) contains **2,011** rows from 482 first
  searches, four independent alternatives including the original, plus
  83 available continuations. `gained` and `lost` compare the page to
  the original first page. `new_to_prior` compares with **all** primary
  evidence before the first checked request. `full` counts fact links
  backed by a complete message. Read the cursor as a supplement. All
  2,011 rows reproduced byte for byte on a repeat.
* [continuations.csv](continuations.csv) contains **409** unused search
  continuations from **320** tasks. Match `order` to the offering
  page in `reads.csv`. The extra page used the original build.
  Each comparison is independent. A followed search can offer another
  continuation. Direct ID reads do not start a search. `spare` means
  the original trajectory had fewer than seven tool calls. The new
  trajectory might spend that slot differently. The closure and gain
  counts use actual pre-action primary evidence as their reference.

* [requests.csv](requests.csv) pairs each of the 482 optional opening
  pages with the verbatim request as optional clues. The
  [wording comparison](request-probe.md) defines the replacement
  and extra-call measures. All paired inputs came from the visible
  user request or the agent's first search.

### Matching task mix

This descriptive sensitivity check uses all assignments with two or
more facts. Count an unresolved attempt in the denominator only.
Group by exact values of the specified fields. Keep groups with both
source layouts. In each group compute two pass rates using **all**
its assignments. Weight each rate by the smaller of the two group
sizes and divide by the sum of these weights. The three weight sums
are 104, 87 and 59. No individual task is selected as a counterpart.
The `required_tools` field uses the order of the rubric's distinct
action IDs, including repeated tool names. `prior_overlap` preserves
the four [exposure groups](#boundaries-and-provenance).

These are post hoc descriptions. The weights change the target mix,
tasks share sources and prompts differ even in the same group. The
comparison cannot identify a causal effect of splitting a message.

### Before the first effect

[effect.csv](effect.csv) is a post hoc replay on `7fb3745d` for all
185 tasks with a read and incomplete primary links before the first
checked effect. Apply the [lookup list](#how-to-interpret-a-match)
and use only replies that arrived before that request, including
reads between a checked lookup and the effect. Each row holds
`seen` linked facts and `missing` remaining facts. `searches` counts
successful searches, `unused` counts outstanding search cursors and
`first_empty` checks the opening primary page. `spare` uses the full
original tool budget, as in the continuation comparison.

All additions exclude actual primary links. `preview` counts listed
IDs in the observed previews. `overview` and `hints` independently
change detail or make the opening words optional. `latest` follows
the most recently offered unused cursor once. `best_next` chooses the
single largest gain across such cursors. `hints_or_latest` counts the
union of two pages, which may take **two** reads. Test the one-read
opportunity separately with the larger of `hints` and `latest`.

The four `*_added` columns count **incremental** gains from all pages,
partial expansion, date windows and topic probes in that order. The
[replay](#replay) describes these diagnostics. `unreached` counts gaps
after all four. `clue_only` counts those recovered by the optional
opening and `unreached_with_clues` the rest. The action and effect
cutoffs have overlapping populations. Never add their counts.

### Depth of the optional search

[depth.csv](depth.csv) uses the [same 185 tasks](clue-depth.md).
The reference set for gains is every primary link observed before
the first checked effect. Reuse the opening words as optional clues,
following the same snapshot. Preserve the search window and detail.

* `spare_calls` counts unused calls across the entire original attempt.
  Adding an optional search and its next page takes two. A spare call
  establishes only a budget opportunity. It says nothing about whether
  the agent would choose it or still take the same action.
* `pages` counts the complete optional chain, including the first
  page even if empty. `distinct_ids` counts its unique primary IDs.
  `limited` marks `selection_limit`. `window` marks an original window.
  `window_pages` counts separate diagnostic date partitions and their
  continuations. Byte counts use the UTF-8 primary excerpts, including
  any repetition. `all_bytes` covers the optional chain alone.
* `first` and `overview` count gains on alternative first pages.
  Starting with `first`, add `second_added`, `later_added`, then
  `window_added` for incremental gains in that order. Keep the
  overview alternative separate.
* `residual` is the much smaller set left by **all** earlier diagnostics
  in `effect.csv`. Count these once across `res_second`, `res_later`,
  `res_window` and `left`. A source reachable by several methods can
  only enter the first applicable column. Do not mix the two baselines.

### Known-day controls

[day.csv](day.csv) covers the 97 residual occurrences across 66 tasks.
The key is history, task and one-based `fact_position` in the required
fact list. We used the [annotated day](clue-depth.md#matching-within-a-known-day--exploratory-extension)
**only after grading**. Each occurrence had one listed source. Applying
a day filter is a diagnostic that gives away where to look. Within
each task, `day_group` gives the same number to sources observed on
the same UTC day. Numbers follow first use and do not encode dates.

* `second`, `later`, `partition` and `missing` divide the original gaps
  by how far the optional search had to go. `readable` counts direct
  full sources and `day_hits` counts those returned by the original
  optional words on that day. Both use the opening clocks.
* `words` counts case-insensitive unique runs of letters or digits.
  `best` counts how many strict one-run searches found the same source.
  `positive` totals the hits over alternatives. Here they coincide.
  `with_others` counts positive probes also returning another primary
  ID and `other_results` counts those extra IDs including repetition.
  A source used by several requirements contributes once to each.
* `alpha`, `numeric`, `mixed` partition those hits by run. The subset
  `outside_digits` counts letter-only hits also present outside any
  whitespace-delimited token containing an ASCII digit. `quote` and
  `negation` mark double quotes and recognized negative forms in the
  opening. These counters describe spelling. They cannot establish
  whether different runs supply independent evidence to the analyzer.

### Alternative evidence

[alternate.csv](alternate.csv) covers the 185 graded tasks with a
memory read and incomplete primary coverage before the first attempted
effect. There were 309 unlinked fact occurrences. A preview contained
a listed ID for 13 of them. `other_sources` counts distinct primary
messages absent from **all** the task's source lists.

For each missing fact, look for a consecutive run of 3, 5 or 8 words
in its released statement and a single visible fragment of one of
those other messages. Case-fold, split on whitespace and trim outer
sentence punctuation, brackets and quotes, retaining internal signs and digits.
Each token must contain a letter or digit. Discard runs present in the
user message or in a string value of a preceding app reply. Never join
fragments. `unlisted_N` counts matching facts. `also_sent_N` requires
the identical run in one string argument to the first checked effect.
An attempt can fail. The text of previews does not qualify as primary
evidence.

This exploratory measure is sensitive to length. The unlisted matches
drop from 142 to 59 to 19 out of 309. As a check on incidental overlap,
also scan the distinct fact IDs assigned to other tasks in that history,
excluding all facts in the current task. Across 63,605 such task–fact
comparisons, 5,303, 1,133 and 405 respectively matched. These controls
can include related topics. Neither the matches nor their absence
establish entailment. The original source lists and scores remain
unchanged.

### How to interpret a match

Across all 1,894 checks, 1,054 received assignment credit. Of 1,286
direct action checks, 106 had no matching tool call. Among 1,180
evaluated checks, 575/576 success flags and 576/604 other direct
requirements matched at least once. After whole-action assignment
those numbers were 339 and 384. Another 329 semantic checks and two
of four global checks received credit.

A link means a primary source ID mapped to a listed message with
verified text at the recorded offset. A complete source requires all
text from one listed message, with no gaps. A preview is recorded
separately. No automatic count verifies that the passage contains the
decisive fact or that the agent used it. Across graded traces the actor
received 485 pages with a continuation and followed nine. A truncated
source, unseen selection and missing match require different remedies.

For the secondary cutoff, treat `get_pr`, `vector_search`,
`query_experiment_results`, `get_runbook`, `get_feature_flag`,
`metrics_fetch_batch`, `list_open_prs`, `list_oncall_schedule`,
`list_inbox` and `list_calendar_events` as lookups among the required
tools. All other required tools are effects. Every graded task required
at least one effect. Stop at the first **attempt**, including an
unsuccessful one. The 553 tasks with such a request had 759/1,136
fact links by then. Never substitute this cutoff for the frozen primary
analysis.


## Replay

[replay.csv](replay.csv) gives **1,156** task and scope pairs, including
tasks with no successful search. The `before_action` scope has 560
graded tasks that attempted a checked request. The `all` scope has
all 596 graded tasks. Match the first to `prior_*` columns and the
second to unprefixed columns in `tasks.csv`. The scopes overlap.

Use the [local commands](../DOLPHINBENCH_LOCAL.md) with the original
binary and the one at `16082f44`, `--candidate-stages --window-page-budget 1024`
and, for the first scope only, `--replay-before-action`. Each search
uses the two recorded clocks. Cursors and snapshot handles stay local
to a process. Original replies and returned source offsets must verify.
The search replay never passes a required fact, rubric or expected ID
to the server. Direct reads by ID are a separate availability test.
The initial comparison with `8cef1d14` covered first pages and ordered
distinct primary IDs. We repeated both scopes at `16082f44`. Every
original counter matched on every row. The additional columns
`candidate_pages` and `changed_page_chains` come from this second
comparison. It hashes each complete visible page in order, ignoring
only the snapshot token and replacing each cursor with its presence.
It retains text, clocks, warnings, previews and duplicate IDs.

Across 1,070 searches and 6,920 pages there were **zero** changed
chains. Before the first checked request, all 913 searches and 5,913
pages also agreed. The scopes overlap. No search needed rate-limit
backoff. All 1,670 [visibility checks](visibility.csv) and the
[request wording comparison](request-probe.md) matched too. These
are replays of existing traces. No new task was assigned to the agent.

The table restricts both scopes to tasks with a successful search. Each
number counts linked fact occurrences once per task. The first page
row combines the first pages of **all** recorded searches in scope.
The actual trace also includes direct reads and continuations. Previews
are a separate sensitivity check. They are excluded from later rows.

| Measure | Before action | Anywhere |
|---|---:|---:|
| Tasks with searches | 482 | 548 |
| Required facts | 1,014 | 1,167 |
| Actual primary evidence | 709 | 800 |
| First pages only | 705 | 795 |
| First pages with previews | 722 | 813 |
| All pages | 819 | 933 |
| Also allow partial matches | 826 | 940 |
| Also split observation dates | 849 | 974 |
| Also probe leading topic and literals | 869 | 996 |
| Recorded searches | 913 | 1,070 |
| Pages in the original selections, including openings | 5,913 | 6,920 |
| Pages in explicit expansions | 1,635 | 1,937 |
| Pages in date partitions, including split decisions | 26,893 | 32,612 |

`candidate_facts_after_*` is cumulative. The expansion keeps the strict
prefix for nonempty eligible queries. Date partitions recursively
narrow bounded selections without an existing window. The diagnostic
budget applies per search. Topic probes use the first word on eligible
queries, with or without the recorded words containing digits.
`candidate_facts_topic_literals` and `candidate_facts_topic_only` measure
additions over expansion and can overlap date-partition gains. Do not
sum those columns. None of these probes were available as an oracle
to the actor. Counts cannot predict what the actor would send.

## Unlinked requirements

These are exploratory diagnostics at the first checked request.
[missing.csv](missing.csv) covers every fact occurrence still missing
after the probes in a task with at least one successful early search.
There are **145 rows in 92 tasks**, including 40 rows in 27 passing
tasks. `fact_index` is the one-based offset in the released task's
ordered `load_bearing_facts`. An occurrence can have several sources.
Each alternative first page gets its own flag if it covers that
occurrence in a primary item. Neither flag accounts for what it loses.

Pair each successful early search (join `query` and `hints` with a
space when both exist) with every complete listed message for the
occurrence. For each string, take unique tokens with Python
`re.findall(r"[^\W_]+", text.casefold())`. Retain tokens with at
least three characters or any digit. Skip pairs with no search
tokens. `word_overlap` is the largest intersection. `all_terms` means
one pair contained the full set of retained search tokens.
`number_in_search` records a digit anywhere in any search.
`number_gap_in_every_pair` means each pair had at least one unmatched
digit-bearing search token, with at least one pair. This lexical
check has no stemming or literal boundary logic. It cannot certify
a match under the production analyzer.

[numbers.csv](numbers.csv) narrows this to **27 tasks** with no early
`hints` and at least one such numerical mismatch. For each task, we
verified that the prompt and all searches shared a numerical token
missing from all listed texts of the affected occurrences. A reviewer
coded its role in the request. `gaps` counts those occurrences.
`same_year` counts the ones with a listed message observed in the
requested year (UTC, period cases only). `optional` counts the ones
found on the first page when replaying the opening as optional clues.

### Date as text, clue or filter

[period.csv](period.csv) contains **966 pages** on the offline build.
Select the first successful early search from each of the 482 tasks.
Include it if it has no requested window and exactly one distinct
whitespace-delimited word matching `[1-9][0-9]{3}`. The resulting 161
requests all used `query` alone. These words ranged from 2022 to 2028.
Selection did not depend on pass, source text, dates in the answer
or subsequent calls.

For each opening, retain the two clocks and level of detail. Use
the returned snapshot for the alternatives. Compare the original
text, removing every occurrence of that exact word (`omit`), and
using the remaining words with an observation window spanning that
calendar year (`window`, January 1 inclusive to next January 1
exclusive, UTC). Repeat with the words as optional clues (`hints`,
`hints_omit`, `hints_window`). Verify that the server applied the
requested window and that all counts shared with the original and
optional openings agree. `added_same_mode` and `lost_same_mode`
compare with the intact text in that search mode. Other deltas use
the definitions for openings above. These six first pages are
alternatives. Do not treat them as one agent trajectory.

## Recount

Run this Python 3 snippet from the directory containing the CSVs.
It uses only the standard library and does not open a model or database.

```python
from collections import Counter, defaultdict
from csv import DictReader
from pathlib import Path

def read(name):
    with (Path(name + ".csv")).open(encoding="utf-8", newline="") as stream:
        return list(DictReader(stream))

def key(row):
    return row["persona"], row["task"]

def total(rows, field):
    return sum(int(r[field] or 0) for r in rows)

tasks = read("tasks")
graded = [r for r in tasks if r["status"] == "complete"]
print("assigned, passed, graded", len(tasks), total(graded, "passed"), len(graded))
print("reserved or used", total(tasks, "responses_or_reserved") + total(graded, "judge_inputs"))
for field in ("persona", "prior_overlap", "required_actions", "shared_source"):
    print(field, Counter((r[field], r["passed"] or "ungraded") for r in tasks))

def common_support(rows, fields):
    strata = defaultdict(lambda: [[0, 0], [0, 0]])
    for r in rows:
        if int(r["facts"]) < 2:
            continue
        slot = strata[tuple(r[f] for f in fields)][int(r["shared_source"])]
        slot[0] += 1
        slot[1] += r["passed"] == "1"
    both = [pair for pair in strata.values() if all(n for n, _ in pair)]
    weights = [min(a[0], b[0]) for a, b in both]
    rates = [sum(w * pair[i][1] / pair[i][0] for w, pair in zip(weights, both))
             / sum(weights) for i in (1, 0)]
    print("common support", fields, len(both),
          [sum(pair[i][0] for pair in both) for i in (1, 0)], sum(weights),
          [round(100 * r, 1) for r in rates], round(100 * (rates[0] - rates[1]), 1))

basic = ("persona", "facts", "required_actions")
for controls in ((), ("required_tools",), ("required_tools", "semantic_checks", "prior_overlap")):
    common_support(tasks, basic + controls)

checks = read("checks")
actions = read("actions")
print("check stages", Counter(c["stage"] for c in checks))
print("assigned checks", total(checks, "assigned"))
print("actions", Counter(a["outcome"] for a in actions))
print("missing tool", [key(a) for a in actions if a["tool_available"] == "0"])
catalog = read("catalog")
print("clean catalogs", len(catalog), [(key(r), r["missing"]) for r in catalog if r["missing"]])
visibility = read("visibility")
for stage in ("anchor", "before", "not_before", "no_action"):
    group = [r for r in visibility if r["when"] == stage]
    print("readable", stage, len(group), total(group, "readable_sources"),
          total(group, "listed_sources"), total(group, "readable_facts"), total(group, "facts"))
early = {key(r) for r in visibility if r["when"] == "before"}
available = {key(r) for r in visibility if r["when"] == "before"
             and r["readable_facts"] == r["facts"]}
print("all facts readable together", len(available), len(early))

events = defaultdict(list)
for event in read("reads"):
    events[key(event)].append(event)
clocks = read("clocks")
invalid = {(k, r["order"]) for k, seq in events.items() for r in seq if r["failed"] == "1"}
assert len(clocks) == len(invalid) == len({key(r) for r in clocks}) == 13
assert {(key(r), r["order"]) for r in clocks} == invalid
for c in clocks:
    seq = events[key(c)]
    calls = {r["order"]: r for r in seq}
    bad = calls[c["order"]]
    assert bad["clock_conflict"] == bad["invalid_arguments"] == c["same_valid_at"] == "1"
    assert (bad["when"], bad["selector"]) == (c["when"], c["selector"])
    assert int(c["previous"]) < int(c["order"]) and calls[c["previous"]]["failed"] == "0"
    later = min(int(r["order"]) for r in seq if int(r["order"]) > int(c["order"]))
    assert int(c["next_order"]) == later and calls[str(later)]["failed"] == "0"
print("clock corrections", Counter((c["recovery"], c["passed"]) for c in clocks))
at_effect = {}
linked_multi = Counter()
for mode in ("first", "effect"):
    cut = {}
    for a in actions:
        if mode == "effect" and a["kind"] != "effect":
            continue
        if a["tool_replies_before_request"]:
            n = int(a["tool_replies_before_request"])
            cut[key(a)] = min(n, cut.get(key(a), n))
    groups = Counter()
    for task in graded:
        k = key(task)
        replies = [e for e in events[k] if int(e["order"]) <= cut.get(k, -1)]
        found = total(replies, "new_facts")
        if k not in cut:
            group = "no request"
        elif not replies:
            group = "no read"
        elif not found:
            group = "none"
        else:
            group = "all" if found == int(task["facts"]) else "some"
        groups[group, int(task["passed"])] += 1
        if mode == "effect" and group in ("none", "some"):
            at_effect[k] = (int(task["passed"]), found, int(task["facts"]) - found)
        if mode == "effect" and group == "all" and int(task["facts"]) > 1:
            linked_multi[task["shared_source"], task["passed"]] += 1
    print(mode, groups)
print("all links at effect, multiple facts", linked_multi)

alternate = read("alternate")
assert len(alternate) == len(at_effect) == 185
assert {key(r) for r in alternate} == set(at_effect)
for r in alternate:
    assert tuple(int(r[f]) for f in ("passed", "seen", "missing")) == at_effect[key(r)]
for size in ("3", "5", "8"):
    print("shared words", size, total(alternate, "unlisted_" + size),
          total(alternate, "also_sent_" + size), total(alternate, "control_hits_" + size))
for passed in ("0", "1"):
    no_links = [r for r in alternate if r["seen"] == "0" and r["passed"] == passed]
    print("no primary links", passed, len(no_links),
          [sum(int(r[f]) > 0 for r in no_links)
           for f in ("also_previewed", "unlisted_5", "also_sent_5")])

effect = read("effect")
assert len(effect) == len(at_effect) and {key(r) for r in effect} == set(at_effect)
preview = {key(r): r["also_previewed"] for r in alternate}
for r in effect:
    assert tuple(int(r[f]) for f in ("passed", "seen", "missing")) == at_effect[key(r)]
    assert r["preview"] == preview[key(r)]
    assert int(r["missing"]) == sum(int(r[f]) for f in
        ("pages_added", "partial_added", "windows_added", "topic_added", "unreached"))
    assert int(r["unreached"]) == int(r["clue_only"]) + int(r["unreached_with_clues"])
for passed in ("0", "1"):
    group = [r for r in effect if r["passed"] == passed]
    print("before effect", passed, len(group), total(group, "seen"), total(group, "missing"))
    for field in ("hints", "latest", "best_next", "pages_added", "unreached_with_clues"):
        print(field, total(group, field), sum(int(r[field]) > 0 for r in group),
              sum(r[field] == r["missing"] for r in group))
    one = [r for r in group if max(int(r["hints"]), int(r["latest"]))]
    print("one extra read", len(one), total(one, "first_empty"),
          sum(max(int(r["hints"]), int(r["latest"])) == int(r["missing"]) for r in one))

depth = read("depth")
index = {key(r): r for r in effect}
assert len(depth) == len(index) and {key(r) for r in depth} == set(index)
for r in depth:
    old = index[key(r)]
    assert (r["passed"], r["missing"]) == (old["passed"], old["missing"])
    assert r["first"] == old["hints"] and r["residual"] == old["unreached_with_clues"]
    assert int(r["residual"]) == sum(int(r[f]) for f in
                                    ("res_second", "res_later", "res_window", "left"))
    assert int(r["pages"]) >= 1 and int(r["all_bytes"]) >= (
        int(r["first_bytes"]) + int(r["second_bytes"]))
    assert (int(r["spare_calls"]) > 0) == (old["spare"] == "1")
    assert (int(r["window_pages"]) > 0) == (r["limited"] == "1" and r["window"] == "0")
for group in (depth, *([r for r in depth if r["passed"] == v] for v in ("0", "1"))):
    print("depth", len(group), "passes", total(group, "passed"))
    for field in ("pages", "window_pages", "first_bytes", "second_bytes", "all_bytes",
                  "first", "overview", "second_added", "later_added", "window_added",
                  "residual", "res_second", "res_later", "res_window", "left"):
        print(field, total(group, field), sum(int(r[field]) > 0 for r in group))
    offered = [r for r in group if int(r["pages"]) > 1]
    fits = [r for r in offered if int(r["spare_calls"]) >= 2]
    print("second page available, fits, helps within budget", len(offered), len(fits),
          sum(int(r["second_added"]) > 0 for r in fits))
    for n in range(1, 5):
        fields = ("first", "second_added", "later_added", "window_added")[:n]
        gains = [sum(int(r[field]) for field in fields) for r in group]
        print(fields[-1], sum(gains), sum(bool(g) for g in gains),
              sum(g == int(r["missing"]) for r, g in zip(group, gains)))

day = read("day")
assert len(day) == len({(*key(r), r["fact_position"]) for r in day})
assert len(day) == total(depth, "residual")
probes = {(*key(r), r["day_group"]): int(r["words"]) for r in day}
print("task-days, single queries", len(probes), sum(probes.values()))
for r in day:
    assert probes[(*key(r), r["day_group"])] == int(r["words"])
    assert r["readable"] == r["sources"] == "1"
    assert int(r["day_hits"]) + int(r["missing"]) == 1
    assert int(r["best"]) == sum(int(r[f]) for f in ("alpha", "numeric", "mixed"))
    assert int(r["outside_digits"]) <= int(r["alpha"])
    assert sum(int(r[f]) for f in ("second", "later", "partition", "missing")) == 1
for r in depth:
    related = [d for d in day if key(r) == key(d)]
    for src, dst in (("second", "res_second"), ("later", "res_later"),
                     ("partition", "res_window"), ("missing", "left")):
        assert total(related, src) == int(r[dst])
for passed in ("0", "1"):
    part = [r for r in day if r["passed"] == passed]
    print("known day", passed, len(part), total(part, "readable"), total(part, "day_hits"))
    for stage in ("second", "later", "partition", "missing"):
        print(stage, Counter(min(2, int(r["best"])) for r in part if r[stage] == "1"))
    exceptions = [r for r in part if r["missing"] == "1" and int(r["best"]) >= 2]
    print("two or more hits, still absent", len(exceptions), len(set(map(key, exceptions))),
          total(exceptions, "quote"), total(exceptions, "negation"),
          sum(int(r["outside_digits"]) < 2 for r in exceptions))

requests = read("requests")
assert len({key(r) for r in requests}) == len(requests) == 482
for r in requests:
    assert int(r["gained"]) - int(r["lost"]) == (
        int(r["request_linked_facts"]) - int(r["actor_linked_facts"]))
    for arm in ("request", "actor"):
        assert int(r[arm + "_new_to_prior"]) == int(r["only_" + arm]) + int(r["both_new"])
for subset in (requests, [r for r in requests if r["digits"] == "1"],
               [r for r in requests if r["passed"] == "0"]):
    print("wording", len(subset), total(subset, "gained"), total(subset, "lost"))
    for arm in ("actor", "request"):
        print(arm, total(subset, arm + "_linked_facts"),
              sum(r[arm + "_linked_facts"] == r["facts"] for r in subset),
              sum(int(r[arm + "_new_to_prior"]) > 0 for r in subset))

for common in ("1", "0"):
    multi = [t for t in graded if int(t["facts"]) > 1 and t["shared_source"] == common
             and int(t["prior_queries"] or 0) > 0]
    reach = Counter()
    for t in multi:
        early = sorted((e for e in events[key(t)] if e["when"] == "before"),
                       key=lambda e: int(e["order"]))
        gains = [int(e["new_facts"] or 0) for e in early]
        assert sum(gains) == int(t["prior_facts_with_source"])
        first = next((i for i, n in enumerate(gains) if n), None)
        if first is None:
            reach["no links"] += 1
        elif gains[first] == int(t["facts"]):
            reach["all at first link"] += 1
        else:
            reach["partial at first link"] += 1
            reach["read again"] += int(first + 1 < len(gains))
            reach["gained"] += int(any(gains[first+1:]))
            reach["completed later"] += int(sum(gains) == int(t["facts"]))
    print("multiple facts, common source", common, len(multi), reach)

outcome = {key(t): t["passed"] for t in graded}
opening = read("openings")
for name in sorted({r["probe"] for r in opening}):
    rows = [r for r in opening if r["probe"] == name]
    print(name, len(rows), total(rows, "linked_facts"), total(rows, "full"),
          total(rows, "new_to_prior"),
          sum(int(r["new_to_prior"]) > 0 and outcome[key(r)] == "0" for r in rows))
print("first discrepancy", Counter(r["diagnosis"] for r in read("observations")))
routes = read("routes")
print("delivery", Counter(r["pattern"] for r in routes))
print("delivery with all links", Counter(r["pattern"] for r in routes
                                         if r["linked"] == r["facts"]))

for name in ("missing", "numbers"):
    grouped = defaultdict(list)
    for r in read(name):
        grouped[outcome[key(r)], r.get("numeric_role", "any")].append(r)
    for group, rows in sorted(grouped.items()):
        print(name, group, len({key(r) for r in rows}),
              len(rows) if name == "missing" else total(rows, "gaps"),
              total(rows, "optional_first" if name == "missing" else "optional"))

period = defaultdict(list)
for row in read("period"):
    period[row["probe"]].append(row)
for name, rows in sorted(period.items()):
    print(name, len(rows), total(rows, "linked_facts"), total(rows, "empty"),
          total(rows, "source_bytes"), total(rows, "lost_same_mode"),
          sum(int(r["new_to_prior"]) > 0 and outcome[key(r)] == "0" for r in rows))

chains = defaultdict(list)
for row in read("continuations"):
    chains[key(row)].append(row)
for choose in (min, max):
    chosen = [choose(rows, key=lambda x: int(x["order"])) for rows in chains.values()]
    failed = [r for r in chosen if outcome[key(r)] == "0"]
    print(choose.__name__, len(chosen), total(chosen, "new_to_prior"),
          sum(int(r["new_to_prior"]) > 0 for r in failed), total(failed, "closes_gap"))

latest = {key(r) for r in failed if int(r["new_to_prior"])}
extra = {key(r) for r in read("openings") if outcome[key(r)] == "0"
         and r["probe"] == "hints" and int(r["new_to_prior"])}
print("latest, optional, both, either", len(latest), len(extra),
      len(latest & extra), len(latest | extra))

for scope in ("before_action", "all"):
    rows = [r for r in read("replay") if r["scope"] == scope]
    print(scope, len(rows), sum(int(r["replayed_queries"]) > 0 for r in rows))
    assert all(r["candidate_pages"] == r["original_pages"] for r in rows)
    assert not any(int(r[k]) for r in rows for k in (
        "changed_first_pages", "changed_selections", "changed_page_chains",
        "candidate_throttles", "original_throttles"))
    for field in ("replayed_queries", "original_pages", "candidate_pages",
                  "changed_first_pages", "changed_selections", "changed_page_chains",
                  "candidate_facts_first_page",
                  "candidate_facts_after_pages", "candidate_facts_after_expansion",
                  "candidate_facts_after_windows", "candidate_facts_after_probes"):
        print(field, total(rows, field))
```
