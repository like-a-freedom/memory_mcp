# Where did the agent's own hint searches lose listed sources?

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
the cap. Exclusions in precedence order were two scope overrides
or windows, one quoted query, 161 containing digits, three negations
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
