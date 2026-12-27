# Where did the agent's own hint searches lose listed sources?

**27 December 2026.** The [original search selections](#what-the-actual-selections-contained)
held every missing listed link in 31 of 119 failed tasks with incomplete
sources. This is a diagnostic of 3.4.0, with the original actions,
requests and grades frozen. It does not measure a new completion rate.

## Rules before inspection · 27 December 2026

Use the [frozen 3.4.0 run](DOLPHINBENCH_FULL.md) and its original
[reads](dolphinbench-2026-12-25/reads.csv) before the first request
for a required tool. This is a retrospective check of the actor's
own requests. The [optional opening replay](dolphinbench-2026-12-25/clue-depth.md)
uses different inputs and a different cutoff. Keep the two separate.

1. Account for all 312 successful hints-only searches across 256
   tasks. Freeze eligibility without the answer key. Restrict exact
   reconstruction to plain English hints without digits, double
   quotes, negation, special identifiers, explicit or inferred windows
   or snapshot overrides. Use the actual valid time, default frozen
   read-only history, stored messages only and receipt order. Require
   at least two distinct analyzed search words. Leave other requests
   unclassified. Keep the reason for each exclusion.
2. Use the 3.4.0 lexical filters and the isolated 4.1.5 analyzer.
   Retain the original token stream for pairs. Rank only eligible
   sources with at least two distinct hits. First take up to 512 by
   hit count then latest write, then apply the [validated scoring
   calculation](HINT_SCORING.md#check-the-reconstruction-first--27-december-2026)
   and the 64-source bound. Validate every visible primary ID in
   order, the selection limit and whether there are further pages
   against each saved reply. Handle partial pages by their actual
   count. Report discrepancies and diagnose before interpretation.
   Never change a score, pick a tie rule or filter a result because
   it matches a listed source.
3. Only after freezing the predictions, join listed sources. For the
   [119 failures with gaps](RECALL_HINT_DIAGNOSTICS.md#before-the-first-request-for-a-required-tool)
   and separately graded passes with the same gaps, subtract all links
   seen in primary items before that request, across all reads. Report
   the number of tasks covered by the plain subset and the remaining
   missing fact occurrences. For each missing occurrence take the
   earliest available stage across its listed alternatives and all
   validated plain searches of that task. Distinguish selected but
   unseen, in the 512 but below 64, eligible outside 512, visible at
   the clock without two hits, unavailable at that clock and no
   validated search. Require the exact prior evidence counts from
   [tasks](dolphinbench-2026-12-25/tasks.csv). Count tasks with any
   and with all gaps reachable at each depth. Break out tasks with
   other unclassified hints. Keep ungraded tasks out of both groups.
4. This is an upper bound on **listed evidence** accessible to these
   searches, conditional on the reconstruction. A matching prefix
   cannot validate an unseen tail. Do not equate any recovered link
   with a better action or assume perfect selection is possible.
   Report only counts and anonymous row keys. No query or message
   text, handles, live stores, new model calls or changes to grades.

## Before joining the reference links

All **144** plain searches across **135** tasks reproduced the primary
IDs in order and both flags. The [search ledger](scoring/plain-searches.csv)
records counts before joining the reference links. It includes all
312 searches. The SHA-256 of the private, compact predictions in
persona and ledger order is
`dce699524a6eaaa512d4c1b2ac820d2f74f2a5ca702ff4adc2fd5cd24ce3f58f`.

| Matching messages before selection | Searches |
| --- | ---: |
| 0 | 0 |
| 1–8 | 1 |
| 9–64 | 5 |
| 65–512 | 60 |
| Over 512 | 78 |

The largest reconstructed pool had 1,562 matching messages before
the cap. Exclusions in precedence order were two requests specifying
a window, one quoted query, 161 containing digits, three negations
and one other syntax. The remaining requests used ASCII letters,
spaces or punctuation from `,.;!?-` and passed the two-word minimum.
Exclusions can overlap. Count each once.

We checked the [receipt sequence](../../crates/eval-harness/participants/dolphinbench/raw_history.py)
and mapping for all 13,537 stored messages against the frozen manifest.
The two rejected inputs were not eligible. The store was never opened.
The analyzer ran in memory with networking disabled. We used the
3.4.0 English stop list, split on non-alphanumerics, omitted one-byte
terms, and counted each analyzed hint once for eligibility. We kept
the original adjacent words, including separators introduced by words
excluded from scoring. The submitted order breaks ties because these
were sequential forward writes. Each candidate gets a score only after
the 512 cut. Reconstruct the join by persona, task and call order.

## Results for plain hints

**In 18 of 119 failures, every missing listed link had a source in the
reconstructed scoring pool of at least one plain search per link.**
For nine of those failures every missing link even had a source in
the selected list. These are counts of tasks that could potentially
receive evidence. They are not estimates of extra passes.

Only 33 of the 119 failures with prior reads and incomplete sources
had a validated plain hint search. Twenty had other hints only.
The remaining 66 had no successful hints-only search before the first
checked request. In the 33 with plain hints, 26 had only plain searches
among their hints and seven had a mix. The corresponding counts for
the 67 passes with gaps were 21 plain only, two mixed, ten other hints
only and 34 without any hints-only search. All groups can use queries.

| Best stage per missing occurrence | Failed | Passed |
| --- | ---: | ---: |
| In the selected list but not seen | 21 | 28 |
| Ranked below 64 within the first 512 | 17 | 1 |
| Matched, outside the 512 | 3 | 1 |
| Available at the clock, insufficient matching words | 16 | 8 |
| Outside the clock only | 0 | 0 |
| No plain search to inspect | 147 | 63 |
| **Missing before the checked request** | **204** | **101** |

Each cell below gives tasks with at least one / all missing links
reachable at that depth. The columns accumulate. One task can use
several searches. A listed message can support several occurrences.

| Tasks with plain hints | Count | In 64 | In 512 | Any match |
| --- | ---: | ---: | ---: | ---: |
| Failures | 33 | 13 / 9 | 22 / 18 | 23 / 21 |
| Of which plain only | 26 | 11 / 9 | 18 / 15 | 19 / 17 |
| Of which mixed | 7 | 2 / 0 | 4 / 3 | 4 / 4 |
| Passes | 23 | 17 / 16 | 18 / 17 | 19 / 18 |
| Of which plain only | 21 | 15 / 14 | 16 / 15 | 17 / 16 |
| Of which mixed | 2 | 2 / 2 | 2 / 2 | 2 / 2 |

The [per-task rows](scoring/plain-gaps.csv) join to the task ledger.
Keep graded rows with a positive prior read count and fewer prior
facts with a primary source than required facts. We rechecked
each read's linked count, the prior distinct listed source count
and the union of prior links against the original records. Subtract
the latter from the required count. For each stage add the columns
through that stage. Compare with zero and with missing to obtain the
two task totals. Verified and excluded count hints-only searches.

## Cross-check registered after the plain results

Prior replays already exhausted the agent's selections. Use those
measurements to check the prediction beyond page one and extend
the selected-list count to other hint syntax. Do not reopen any
store. Restrict the earlier per-call replay records to the exact
original persona, task, call order, transcript digest and the same
cutoff as above. Where both records exist, require agreement.
Use only the original selected list, never a broader search or a
different date range as a substitute. Report any mismatch.

Check the full set of listed occurrences in each predicted top 64
against the available per-search records, including already seen
links. On limited plain searches with an exhausted date partition,
also compare the union to the predicted matches before the 512
cut. Counts of linked facts cannot validate every ID or its rank.

Across all 186 graded tasks with gaps, group hints-only calls under
the original cutoff. Count tasks with all calls available, no calls
or incomplete coverage separately. For any missing records bound the
unknown contribution between zero and all remaining missing links.
Use the [original aggregate replay](dolphinbench-2026-12-25/README.md#replay)
to constrain this upper bound only where every previously seen primary
link came from an original search chain. Include all successful
selectors as a separate ceiling. Do not claim that paging is affordable,
that a caller can pick a source with the key or that missing a listed
message caused a failure.

## Archive cross-check

We matched 114 of 116 hints-only searches in the graded gap groups
to archived per-call selections. Records came from the [two replay
builds](dolphinbench-2026-12-25/README.md#boundaries-and-provenance)
at `8cef1d14` and `7fb3745d`. We used the original request's call
number and checked the digest of the complete original transcript.
The second study followed activity longer. We discarded any call
outside the earlier cutoff. Both records existed on 22 calls and
agreed on their selected and partitioned fact sets.

* Predicted and replayed **sets of listed fact positions** in the
  full selection agreed on all 62 plain searches with per-call records.
  The two other plain searches had no per-call record in these files.
* On the 60 limited plain searches with a record, sets also agreed
  between full date partitions and predicted matches before the 512
  cut. This does not verify how the unseen matches divide at 512.
* [Search checks](scoring/cross-check.csv) uses blanks where a comparison
  was unavailable. Linked counts include known links. Added counts
  subtract all prior primary links for the task. Do not sum added
  over calls. The same link can occur several times.

The first [task bounds](scoring/bounds.csv) use per-call selections
only. Of 53 failures with hints, 52 had complete records. Across them
52 missing links were in the selections, helping 29 tasks and covering
all gaps in 25. One unmatched call left the bounds at 52–55 links,
29–30 tasks with any and 25–26 with all. Among 33 passes with hints,
32 had complete records, giving 37–38 links, 24–25 tasks with any and
23–24 with all. We left the all-selector column blank on four tasks
with direct reads pending a subset check.

### Resolve only the missing cases

Inspection after this comparison found that the [saved next-page
counts](dolphinbench-2026-12-25/continuations.csv) can resolve both
missing selections at the level of missing links. Accept a lower
bound from the exact same call and require it to equal all remaining
gaps before calling the result complete. Leave the two missing
per-call comparisons blank. For the four direct-read cases verify
that every observed primary link was also present on a search page
before subtracting the prior count from the aggregate replay.

As a further breakdown, separate links selected by any hint search
from those found only by subdividing its original observation period.
Use the saved partition sets only for limited, unwindowed searches,
never as a proposed date policy. Keep unresolved links separate if
partition coverage is uncertain. Count each gap once. Report any
and all per task, keeping failed and passed tasks separate.

## What the actual selections contained

Here “with hints” means at least one successful hints-only search
before the first checked request. “Without hints” allows combined
query and hints requests. The two groups together lack 204 links.
The [later cutoff](DOLPHINBENCH_FULL_RESULTS.md#was-the-source-simply-further-down)
also has 119 failures but 205 missing links. Only 114 task keys
overlap. Do not mix the denominators.

**Across 119 failures, reading all pages of every original search
could have supplied all missing listed links in 31 tasks.** Hints-only
selections contained those links in 26. This is a ceiling for paging
under the observed requests. It does not bound the value of a new
query, an alternative source or a change to the agent.

Both calls missing from the archive comparison had an unused cursor.
Their verified next pages closed all gaps (three in one failed task,
one in a pass). All four tasks with direct reads had already seen
every prior primary link on a search page. This allows an exact
subtraction from the original all-selector replay in these groups.

Each cell gives new links / tasks with any / tasks with all, keeping
the original evidence. The two middle columns start from the same
hints-only requests. The last column includes query-only and combined
searches but excludes diagnostic partitions.

| Group | Missing links | Hints, all selected pages | Hints, also partitioned | All original searches, all selected pages |
| --- | ---: | ---: | ---: | ---: |
| 53 failures with hints | 88 | 55 / 30 / 26 | 70 / 40 / 37 | 56 / 30 / 27 |
| 66 failures without hints | 116 | — | — | 7 / 5 / 4 |
| **119 failures** | **204** | **55 / 30 / 26** | **70 / 40 / 37** | **63 / 35 / 31** |
| 33 passes with hints | 50 | 38 / 25 / 24 | 41 / 28 / 27 | 38 / 25 / 24 |
| 34 passes without hints | 51 | — | — | 9 / 7 / 7 |
| **67 passes** | **101** | **38 / 25 / 24** | **41 / 28 / 27** | **47 / 32 / 31** |

The 88 missing occurrences in failures with hints split into 55
already selected, 15 more found through date partitions and 18
unreached. Changing the time range can change eligibility, competition
and weights. It cannot identify the precise cause of each omission.
One limited search in a passing task requested a window. The server
left it unapplied because the time axis was ambiguous. The replay
skipped partitioning whenever a window was requested, even in this
case. See [the scope rules](dolphinbench-2026-12-25/README.md#row-keys-and-denominators).
All missing links in that task were already accounted for through
the other checks. The 116 occurrences without hints did not test this
path at all.

[Reach by task](scoring/reach.csv) supersedes the preliminary bounds
for these counts. Check the two next-only cases against the matching
continuation order. For all selectors, use the before_action rows of
replay.csv. Subtract prior_facts_with_source from facts_after_pages.
The selected and partition-only columns are disjoint **within hints**.
Do not add them to all_selectors. All computations reused local records.
No benchmark task or search was run again.

### Why the two hint totals differ

The plain reconstruction and the broader replay answer different
questions. Joining the two task tables gives the following breakdown.
The three rows are disjoint. The last two columns count missing
occurrences present on the selected pages, before partitions.

| Hints-only requests in failed tasks | Tasks | Missing | From plain requests | From all hints-only requests |
| --- | ---: | ---: | ---: | ---: |
| Plain only | 26 | 40 | 18 | 18 |
| Plain and excluded syntax | 7 | 17 | 3 | 15 |
| Excluded syntax only | 20 | 31 | 0 | 22 |

On every task using only plain hints, including the 21 passing
controls, both the selected count and the additional count after
partitioning agreed with the prediction. The latter combines matches
below 64 and matches outside 512. The 12 additional links in the
seven mixed failures show why the plain results cannot be extrapolated
to all searches. Multiple calls and different query contents prevent
attributing that difference to syntax.

### Last check before choosing a follow-up

Most failures with gaps had no successful hints-only search. Use the
existing [opening comparisons](dolphinbench-2026-12-25/openings.csv)
to estimate whether that group warrants a separate experiment. Count
only the optional opening with the original wording and detail, as
one extra page alongside all existing reads. The [probe](../../crates/eval-harness/participants/dolphinbench/study_diagnostics.py#L512)
kept the original detail setting (126 full, 42 standard and 18
default). This clarifies “full-text” in the registration at
`4a5158fe`. We used `probe=hints` throughout. Leave the observed requests
and grades unchanged. Include graded passes with the same gap condition.
Split by whether any hints-only search succeeded, report new links,
tasks helped, complete coverage, primary bytes and unlisted items.
Also restrict to tasks with an unused call (reads plus app calls
below seven). This measures headroom only. Do not select a trigger,
prompt or call from any grade or required fact.

## One extra page with the original wording

In the 66 failures without a successful hints-only search, the
optional opening supplied every missing link in 15 cases. Exhausting
the actual selections could do so in four. These groups can overlap.
The extra page also showed **404 items outside the listed source set
out of 432**. A message outside the list may still be useful, and
a listed item does not necessarily contain the decisive clause.

| Prior hints-only search | Tasks | New links | Any / all tasks | Outside list / items | Primary text bytes |
| --- | ---: | ---: | ---: | ---: | ---: |
| No, failed | 66 | 31 | 19 / 15 | 404 / 432 | 347,043 |
| Yes, failed | 53 | 25 | 17 / 13 | 337 / 363 | 255,689 |
| No, passed | 34 | 23 | 16 / 14 | 194 / 216 | 166,140 |
| Yes, passed | 33 | 18 | 12 / 12 | 186 / 205 | 153,920 |

Restricting to an unused call leaves all failures and 66 passes.
The last row becomes 32 tasks, 18 links, 12 / 12 tasks, 178 / 197
items and 146,214 bytes. Join the hints probe to the reach table.
Use new_to_prior, counting positive rows and rows equal to missing.
Spare calls only measure room in the tool budget. Time, safety and
the ability to notice an omission were not measured here.

### How much of the opportunity overlaps?

This additional check counts tasks on which each option independently
covered every missing link, not whether combining two partial answers
might have done so.

* Among the 66 failures without a hints-only search, three could reach
  full coverage either way, 12 only with the extra optional opening,
  one only by exhausting the original searches and 50 neither way.
* Of the 18 failures with all gaps reachable in the reconstructed
  plain scoring pool, **12 already had full coverage somewhere on
  the original searches' pages**. Six had a missing link beyond
  those selections. Finding a link sooner can still matter. The 18
  cannot be treated as 18 new opportunities beyond paging.

Join by persona and task. Compare all_selectors to missing and test
the same equality separately for new_to_prior from the hints opening
and for selected plus below64 from the plain reconstruction. Match
tasks, not just totals.

**Decision.** Defer expanding the 512 pool or changing tie order.
Test whether a fixed first-page budget can expose complementary
evidence in already eligible records without hiding a correction.
Test a follow-up that keeps a hard constraint separately. Preserve
both unlisted messages and apparently complete openings as controls.
These data cannot justify automatically relaxing a request.
