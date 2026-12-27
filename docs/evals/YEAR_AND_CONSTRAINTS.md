# How often could changing just the year cover the same gaps?

## Retrospective question · 27 December 2026

The [six year probes](DOLPHINBENCH_FULL_RESULTS.md#does-turning-a-year-into-a-date-filter-help)
already counted gains per opening. The [paging comparison](HINT_EXPOSURE.md#how-much-of-the-opportunity-overlaps)
found 12 failures where one optional opening covered every gap and
all original pages could not. We know those marginal totals. Before
joining them, ask which opportunities coincide. This is diagnostic.
The caller cannot observe the reference set, its gaps or the outcome.

### Method fixed before joining

Use [all graded gaps](scoring/reach.csv) before the first checked
request. Separate failures and passes and tasks with and without a
successful hints-only search. Join by persona and task to the original
[opening probes](dolphinbench-2026-12-25/openings.csv) and [year probes](dolphinbench-2026-12-25/period.csv).
Check that their matching original and hints rows agree on shared
counts. Include only eligible years as [defined earlier](dolphinbench-2026-12-25/README.md#date-as-text-clue-or-filter).
Keep unmatched tasks visible in each denominator. A missing probe is
unknown. Do not equate every standalone year with a reporting period.

1. Within each group count all missing links, the tasks with all
   gaps covered by the optional opening and how many of those could
   not get all links by exhausting the original searches. Count year
   eligibility at each step. Focus on the 12 failures above.
2. Within eligible tasks keep the actual prior reads. Compare one
   additional original query without the year (omit), that query with
   an observation window for the year (window), and the unchanged
   words as optional clues (hints). Each is a separate alternative.
   Omit and window retain other terms in query mode. Partial matches
   are possible. Count new links, tasks gaining any and all missing
   links, and primary text bytes. Use new_to_prior for each option
   independently. Never infer the union of two partial sets.
3. At task level count overlap in complete coverage, including cases
   only the more constrained option could cover. For the 12 separate
   the two constrained variants and their overlap. For context check
   the earlier [number roles](dolphinbench-2026-12-25/numbers.csv)
   where available. Those annotations cover a selected subset.

If either constrained variant separately accounts for at least half
of the 12, prioritize testing that distinction on independent stories.
Otherwise inspect the remaining kinds of constraints before pursuing
a year-only intervention. This triage rule cannot justify relaxing a
date or adopting a search strategy. No new calls or regrading.
