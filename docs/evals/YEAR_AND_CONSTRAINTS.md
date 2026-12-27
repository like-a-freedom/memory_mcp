# How often could changing just the year cover the same gaps?

## Retrospective question · 27 December 2026

The [six year probes](DOLPHINBENCH_FULL_RESULTS.md#does-turning-a-year-into-a-date-filter-help)
already counted gains per opening. The [paging comparison](HINT_EXPOSURE.md#how-much-of-the-opportunity-overlaps)
found 12 failures **without an earlier successful hints-only search**
where one optional opening covered every gap and all original pages
could not. We know those marginal totals. Before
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

## Results · a year alone has limited reach

**Three of the 12 failures qualified for the year probes.** In two
of those three, either change covered all missing links. In the
third, only the optional opening did. The other nine had no matching
year probe. They are outside this comparison. Neither variant meets
the threshold of six documented cases for a year-only study.

Across both failure groups, 15 tasks met the coverage condition.
The other three already had a successful hints-only search.
The 12 without one lacked 21 links. The three eligible ones lacked nine.
The two query variants each added seven of the nine and covered the
same two tasks. Their pages cost 58,387 primary text bytes for omit
and 35,729 for window, against 25,792 for the optional opening. The
original [number annotations](dolphinbench-2026-12-25/README.md#unlinked-requirements)
describe all three as periods. Of the other nine, one had an action
target and one a specific instance. Seven had no role annotation.
This does not show that they had no numbers.

### Starting groups and intersections

Each cell gives tasks / missing links. H means that the extra optional
opening covered every gap. U is the subset of H where reading all the
original pages still left a gap. The last three columns restrict the
corresponding groups to eligible year probes.

| Grade | Earlier hints only | All | H | U | All with year probe | H with probe | U with probe |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Fail | No | 66 / 116 | 15 / 26 | 12 / 21 | 12 / 26 | 3 / 9 | 3 / 9 |
| Fail | Yes | 53 / 88 | 13 / 16 | 3 / 4 | 26 / 47 | 7 / 8 | 3 / 4 |
| Pass | No | 34 / 51 | 14 / 19 | 9 / 14 | 6 / 16 | 1 / 3 | 1 / 3 |
| Pass | Yes | 33 / 50 | 12 / 18 | 2 / 2 | 11 / 13 | 6 / 8 | 1 / 1 |

### One more read on the eligible subset

Each cell gives **additional links · tasks gaining any · tasks
covering all gaps · primary text bytes**. The first column counts
tasks. All three options share the same actual earlier reads.

| Eligible tasks | Earlier hints only | Omit | Window | Hints |
| --- | --- | ---: | ---: | ---: |
| 12 failed | No | 10 · 4 · 2 · 163,121 | 10 · 4 · 2 · 125,582 | 11 · 5 · 3 · 92,078 |
| 26 failed | Yes | 2 · 2 · 2 · 116,796 | 2 · 2 · 2 · 44,720 | 16 · 10 · 7 · 160,750 |
| 6 passed | No | 0 · 0 · 0 · 32,960 | 3 · 1 · 1 · 32,982 | 6 · 2 · 1 · 51,719 |
| 11 passed | Yes | 4 · 3 · 3 · 15,886 | 4 · 3 · 3 · 36,087 | 8 · 6 · 6 · 53,332 |

In both failure groups, omit and window covered the same complete
sets of tasks, all also covered by hints. Only the two cases in the
first group reached full coverage outside the original selections.
The six passes without earlier hints include a counterexample. Window
and hints each completed one set, but on **different tasks**. The
three passes with earlier hints covered by omit were also covered
by window and hints. Neither query variant completed a U case in the
passes. Do not infer the overlap of partial matches from equal totals.

### Recount and decision

For each reach row, group by passed and whether hints exceeds zero.
H is the hints opening with new_to_prior equal to missing. U also
requires all_selectors below missing. Intersect each set with the
161 period keys. All 322 original and hints rows agreed across
the eight shared counters. There were 55 eligible tasks with gaps.
Within each group and probe sum new_to_prior, count positive values,
count equality to missing, and sum source_bytes. Compare the sets of
task keys meeting equality. All inputs are in the tables linked above.

Next distinguish identifiers that name the target of an action from
those that scope a stored rule. Include near matches and exceptions
in both directions. An older rule can apply to a new target, but a
target-specific exception cannot be transferred blindly. Keep the
actual target fixed. These link counts do not measure correct actions.
