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
