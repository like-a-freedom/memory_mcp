# Where history stopped helping · 15 December 2026

[Paired trial](DOLPHINBENCH_RESULTS.md) · [Per-task counts](dolphinbench-diagnosis-2026-12-15.csv)

GPT-6 Luna passed 13 of 30 scheduled history tasks before the numeric
search fix. Sixteen graded tasks failed. One hit the tool limit and has
no verdict. All further measurements here reuse frozen queries. They
cannot establish a new task score. The same model acted and judged in
the local trial. This is a development sample.

## Failure analysis

We joined the recorded outcomes to a replay on `f9bddfeb` with both
recorded cutoffs. The first stage that exposes a listed source for
every required fact assigns each task to one row. This is a way to
locate missing evidence. The model may have used equivalent evidence,
missed a passage or misunderstood it. Three successful tasks lacked a
listed source for at least one fact on replayed first pages.

| Boundary on 16 failed tasks | Tasks | What to investigate |
| --- | ---: | --- |
| No memory request | 3 | Decision to consult history before acting |
| Still missing after expansion and all pages | 6 | Query formulation, eligibility, matching and selection limits |
| All represented after continuing original reads | 3 | Long sources blocking later matches |
| All represented only after expansion | 1 | Full matches crowding out related material |
| All represented on first pages | 3 | Two omitted actions and one semantic failure |

In the six unresolved tasks, all nine required facts had a listed
session in the accepted store. This rules out missing ingestion for
those references. It does not prove eligibility at the requested time.
Among their 16 openings, 12 contained digits. Across all 57 openings,
15 of 29 with digits returned nothing after the numeric fix, compared
with 3 of 28 without digits. This association cannot establish that the
numbers caused a miss. Removing required numbers risks false matches.

## Delivery experiment

For the 29 graded histories, count each (task, required fact) once if
any returned ID maps to an annotated session. The source text may omit
the relevant passage. The 61 references are clustered by task.
Query text, cutoffs, filters and original inclusion settings stay fixed
unless explicitly expanded. The server sees no targets or grades.

| Read policy | References with an ID / 61 | Tasks with all IDs / 29 |
| --- | ---: | ---: |
| Recorded detail, first pages | 37 | 13 |
| Add one continuation per opening when available | 39 | 15 |
| Follow every continuation | 41 | 16 |
| Overview only | 41 | 16 |
| Expanded overview | 48 | 19 |

For expansion use `include_partial=true` on each query. Exhausting expanded
reads at the recorded detail also gives 48. These comparisons exceed
normal agent budgets in some cases. They do not measure reasoning.

Overview preserved the shared ID prefix on all 57 openings. It returned
366 source positions versus 211. Combined compact UTF-8 structured
payloads fell from 363,511 to 203,391 bytes. Expanded overview returned
809 positions in 423,684 bytes. No overview page needed a cursor in this
sample. Synthetic escaped data exercises that boundary.

**Do not switch all reads to overview.** The recorded detail delivered a
complete listed source for 36 references on first pages. Overview alone
delivered zero. On each page marked `source_preview`, opening the first
three distinct IDs together with the same snapshot and window at full
detail added 38 calls. Counting only the first follow-up page, this
recovered complete sources for 28 references. The 370,360 total bytes
also exceeded the original policy. Full means exact equality to an
accepted message, independent of how useful it was. Use overview when
choosing among long records, then verify the selected text.

On the [108 fixed probes](DOLPHINBENCH_RETRIEVAL.md), standard, full and
overview exposed a listed source on 58, 76 and 77 first pages. No prior
first-page target was lost in overview. Standard and full reproduced
previous target ranks, source counts and cursor indicators across all
216 comparisons. This panel has no digits and cannot validate numeric
precision.

Two alternative tie-breakers were rejected. Favoring co-occurrence on a
line changed five of 57 openings. Favoring matches early in a record
changed four. Neither added any annotated fact on those openings.
On the 108 probes the former gained one top-five target and lost two.
The latter gained one and lost one. Neither change ships.

## Next experiments, in order

1. **Separate candidate loss from query loss.** In an offline observer
   record counts after visibility and time filtering, literal constraints,
   subject matching and selection limits. Join labels only after retrieval.
   For empty searches, distinguish a date filter from a required literal.
   Test aliases, corrections, near-identical identifiers, negation, and
   out-of-window distractors on separate neutral fixtures. Never relax
   caller-specified constraints silently.
2. **Return a verifiable passage.** Compare a bounded excerpt around a
   match with the current prefix. Preserve source, offsets, attribution,
   adjacent negation and corrections. Check permission and withdrawal
   again on expansion. Measure passages containing evidence and complete
   reads under equal call and byte limits. A gain in IDs alone is insufficient.
3. **Check the transition to action.** The embedded recall guide now asks
   the agent to identify missing historical details and verify exceptions.
   Measure tool discovery separately from use of the guide. The benchmark
   client may only see the tool schema. Track omitted calls, invalid
   arguments and unsupported claims as separate outcomes. Check execution
   receipts before retrying an external action.

Keep the development data frozen. Evaluate the selected policy on fresh
paired tasks with identical model, prompts, tool limits and blind grading.
Report unresolved attempts, false matches and cost with task completion.
No new model responses were used for this analysis.

## Reproduction

The tested server includes the overview implementation in `746a01f0`.
The local debug executable had SHA-256
`9cc4fcd512d8f9d643d3e1f2ea42b4461229455812bff165dd46e9a28aad79a5`.
The subsequent skill wording and test changes used no new model calls.

Use the [local checkpoints](DOLPHINBENCH_LOCAL.md) and original binaries
for memory-3, memory-4 and memory-5. The reporter verifies the release,
grade evidence, inventory, original first page, window and clocks.
Run once per schedule, substituting the original and candidate binaries.

```sh
"$PY" -I -B "$P/study_report.py" --output "$D/$schedule" \
  --stores "$D/raw-2" --replay-binary "$original" \
  --candidate-binary "$candidate" --candidate-detail overview
```

Compare `candidate_facts_first_page` against the CSV's `overview` column.
Omit the override to reproduce `first` on the updated server. The
reporter's original columns still refer to the historical binary.
The additional traversal and three-ID policies above are separate
offline diagnostics. In the CSV, `full_original` refers to recorded
detail on the updated search. Zero openings give zero delivered sources.
The ungraded attempt is excluded. No private message text is exported.

### Locating candidate losses

Add `--candidate-stages` to the offline report command to exhaust the
candidate's cursors and compare the selected IDs with a same-snapshot
expansion. The reporter verifies that expansion preserves the original
ordered prefix. It then runs separate first-word probes for multi-word
queries with an alphanumeric first word and an unambiguous date axis.
One probe retains every whitespace-delimited word containing a digit
when that yields a distinct query. The other keeps only the first word.
Both preserve the applied window. These probes can drop constraints and
must never be used to answer a task.

Counts are deduplicated per task and fact. `candidate_facts_topic_literals`
counts new references beyond expansion. `candidate_facts_topic_only` excludes
both earlier sets. `candidate_facts_unstored` counts references with no
accepted source. A miss can still reflect visibility, the time boundary,
tokenization, identity resolution or the selection cap. These external
probes cannot attribute a miss to an internal predicate. No target IDs
or answer labels enter a server request.

On the 29 graded histories, all 61 references had an accepted source.
The frozen overview server at recorded detail exposed 37 on first pages,
41 through cursors, and 48 after expansion. Retaining first word and
numeric tokens exposed one more reference. First word alone added none
beyond those 49. The remaining 12 include tasks with no queries. This
result does not justify silently discarding constraints.

The [passage and fusion follow-up](DOLPHINBENCH_RETRIEVAL.md#query-passages-and-local-rank-fusion--15-december-2026)
measures the subsequent query-aware overview separately. The historical
numbers above continue to describe the prefix implementation.

## Selection overflow and missing evidence · 15 December 2026

[Per-task counts](dolphinbench-selection-2026-12-15.csv) cover 57 recorded
query openings across 29 graded history tasks. A reference is one required
fact within one task. Seeing any listed source ID counts once, even if its
relevant passage is outside the returned text. There are 61 references.
Every reference has at least one accepted source. No actors or judges ran.

| Cumulative retrieval stage on `7997e0f3` | References | Tasks with every reference | Of 16 previously failed tasks |
| --- | ---: | ---: | ---: |
| Recorded settings, first page | 36 | 12 | 3 |
| Follow cursors | 41 | 16 | 6 |
| Include partial matches and follow cursors | 48 | 19 | 7 |
| Partition overflowing selections by observation day | 50 | 20 | 8 |

At overview detail, first pages alone reached 41 references. Later stages
agreed per task across both detail settings. The earlier 37 on first pages
used a different server. Replaying the differing full-detail read showed
the listed source at position 36 of 64 on all three builds. The earlier
build fit 36 entries on the page. Both the passage build and the selection
warning build fit 35. A cursor reached the same source.

Six openings exceeded the selection limit. The additional 24 page calls
recovered two references in one task. One selection of 64 grew to 96
distinct matches across two adjacent windows. Four other tasks with
overflow gained no new reference. Avoid unconditional partitioning.

To reproduce, use the same private stores and original replay binaries as
above. Run `study_report.py` with `--candidate-binary` pointing to the
`7997e0f3` server and `--candidate-stages`. Repeat with
`--candidate-detail overview` for the first-page control. For unwindowed
expanded reads reporting `selection_limit`, bisect the complete dated
history at UTC midnight, fixing the snapshot, query and partial setting.
Drain leaf cursors. Reject overlapping IDs, lost IDs, unapplied bounds,
overflow in one day or traversal beyond 256 additional pages per opening.
This control assumes every session has an observation date. It does not
establish completeness on undated stores. Keep any existing applied window
on follow-ups and omit response metadata.

### Eleven missing references after windows

* Four belong to three failed tasks with zero reads. Search changes cannot
  affect a request that never reaches the server.
* Three more appeared in a separate probe retaining the leading term and
  words containing digits. Keeping just the leading term found one more.
  The revised probe includes hyphenated terms with alphanumeric components,
  which the earlier probe skipped. The cumulative diagnostic union is
  54 of 61. These probes may remove constraints and supply no actor evidence.
* Three remained outside those probes. A reconstruction using the store's
  text analyzer found two without a matching leading subject in the listed
  sources. The third shared a subject but only three of seven descriptors
  on one opening. These are lexical observations, not internal rejection
  traces. The probes themselves may also hit selection limits.

Keep the matching threshold and numeric constraints. For the eight failed
tasks with all references reachable after windows, compare the actual
passages seen by the actor with the needed evidence and subsequent actions.
The replay does not show that the actor read, understood or used them.

### What the original actor actually received

Of those eight failed tasks, five lacked a listed source for at least one
fact in the original tool responses. One had every source represented but
only a fragment for one required fact. Two had complete source text for
every fact. One of those two lacked a required action and one failed a
semantic check. Across the eight, 11 of 21 references had a visible
source and 10 had a complete one. The reporter verifies fragment offsets
against stored text and merges contiguous spans before counting completion.
These counts describe the original responses, before retrieval changes.

## Evidence available before acting · 15 December 2026

[Decision counts](dolphinbench-actions-2026-12-15.csv) use the original
graded history conversations. The boundary is the first assistant turn
requesting a tool covered by an action check. A required lookup can itself
be checked. An action request does not prove a side effect. A parallel read
in that turn cannot inform the choice. Count only previous tool replies.
Leave prior fields blank if the agent never requested a checked tool.

| Observed outcome | Tasks | Passed | Failed |
| --- | ---: | ---: | ---: |
| Memory requested before the first checked tool | 19 | 11 | 8 |
| Memory requested later only | 4 | 2 | 2 |
| No memory request | 3 | 0 | 3 |
| No checked tool requested | 3 | 0 | 3 |

All three runs without memory used application tools to inspect current
state and then acted. They shared a workflow. A general remedy is to
distinguish live state from unstated prior agreements when the request
depends on both. These data do not establish that a mandatory read would
help. Two tasks passed despite the first checked tool preceding recall.

In the 26 runs that requested a checked tool, all listed references were
represented by complete source text before that turn in ten runs. Nine
of these passed. In the other 16, four passed. A reference can be repeated
in other sources, and the task groups differ. This is an association.

The agent attempted 58 reads. The 57 successful requests were searches,
11 with partial matches enabled. The only attempted continuation included
a detail setting with its cursor and was refused. Twelve issued cursors
were never consumed. There were no ID reads or explicit snapshot reuses.
The later cursor refusal explains how to retry with the handle alone.
The report counts successful read modes separately from failed attempts.

## Replay on the frozen candidate · 15 December 2026

The [per-task comparison](dolphinbench-server-replay-2026-12-15.csv)
reopens all 57 successful historical searches on `02d311b1`. Reproduce the
original first pages with `4671e9a6` for memory-3 and `bbcb3314` for
memory-4 and memory-5. Preserve both clocks, original query constraints
and detail settings. Run the same `--candidate-stages` procedure above.
All common per-task retrieval counts agree with the selection experiment
on `7997e0f3`. This is a fixed-query comparison with the original actors'
settings. It cannot measure a change in agent behaviour.

| Historical measure | Original servers | Frozen candidate |
| --- | ---: | ---: |
| Empty searches with digits | 23 / 29 | 14 / 29 |
| Empty searches without digits | 3 / 28 | 3 / 28 |
| Listed facts on opening pages | 33 / 61 | 36 / 61 |
| All listed facts on opening pages, tasks | 12 / 29 | 12 / 29 |
| Listed facts through all cursors | 37 / 61 | 41 / 61 |
| Listed facts including partial follow-ups | 45 / 61 | 48 / 61 |

Twelve first-page ID lists changed. Ten empty searches became nonempty.
One other search became empty because both old results contained the
digit attached to other characters. Neither full message contained the
requested standalone number or was a listed source for that task. The
remaining change moved a listed source at position 36 onto the next page.
Riley 083 gained three distinct references and Alex 172 gained one.
Riley 128 lost one until continuation. Counts of gains per query are
larger because several queries can find the same reference.

The candidate found 50 of 61 references after also splitting overflowing
selections into dated windows. This path costs 24 more page requests.
No new actor received these additional reads. Keep this ceiling separate
from the [new matched server trial](DOLPHINBENCH_SERVER_COMPARISON.md).
