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
