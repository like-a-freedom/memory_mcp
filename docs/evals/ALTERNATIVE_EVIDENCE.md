# Did an unlisted passage add distinctive wording?

## Registration · 27 December 2026

A [previous check](dolphinbench-2026-12-25/README.md#alternative-evidence)
found five consecutive words shared between missing facts and
unlisted messages in 22 of 119 failures. Nine repeated at least one
such phrase in the first attempted effect. That check excluded
requests and earlier app replies but allowed shared language from
other facts, listed messages, previews and previous agent wording.
Measure how much of that signal survives these alternatives. Do not
classify the source as sufficient evidence from wording alone.

### Cohort and controls

Use the [same 185 tasks](dolphinbench-2026-12-25/alternate.csv),
309 missing fact occurrences and actual visible spans. Keep the
**first checked effect request** cutoff, including any earlier
application lookups. The [first checked tool request](IDENTIFIER_SCOPE.md)
is a different cutoff. Never merge those cohorts by row number.
Validate tool order by reply ID. Exclude results not yet received,
including tools requested together. Keep the first checked effect
in request order. Keep failed attempts. No model or new search.

First reconstruct every prior per-task count for lengths three,
five and eight, including same-history control hits, visible primary
sources and listed previews. Use the same tokenization, single-string
and single-fragment rule. Reject any discrepancy. Use **five words**
for the main analysis. Three and eight are sensitivity checks only.

### Remove alternative origins in this order

For each missing fact, keep the set of its matching phrases. A fact
survives a step if at least one phrase remains. The phrase repeated
in an argument must itself survive. A different surviving phrase
does not qualify the argument.

1. Drop any phrase also found in a listed primary fragment for this
   task or **any** visible preview before the cutoff.
2. Drop a phrase if it appears in an earlier assistant message or a
   tool request argument before its first display in an unlisted
   primary fragment. Do not credit a source merely for repeating the
   agent's search. Use visible content and argument strings only.
3. Drop phrases shared with another assigned fact ID in the same
   history, including other facts in the current task. Count a
   repeated ID only once in the comparison dictionary.

Report facts, tasks with any and all gaps covered by these strings,
and the same counts for repetition in the attempted effect. Split
passes from failures. Also intersect with the [remaining gaps](dolphinbench-2026-12-25/effect.csv)
after prior replay probes, using original fact positions. Verify
those positions against the archived counts. Never treat a replay
page as text the agent saw. Show how many tasks overlap the earlier
[30-case audit](DOLPHINBENCH_STUDIES.md#check-the-multi-source-diagnosis)
where the public case keys allow it.

Prioritize a separate masked source review if the five-word check
survives on at least six failed tasks across two histories outside
that audit. Otherwise defer a wider review based on these matches.
Keep counterexamples and previously reviewed cases. Never rewrite a
source list, action grade, prompt or search using these results.

## Results · review the passages before attributing the gaps

**Distinctive five-word matches remained in 14 of 119 failed tasks
and 19 of 66 passes.** One failure was already in the earlier masked
audit. The remaining 13 failures span two histories (nine Alex,
four Riley), enough to prioritize a masked review. No such review
has established whether these passages supply the missing information.
The rates describe selected groups with gaps. They cannot explain
why a task passed or failed.

### Which phrases survived?

Each entry counts **fact occurrences / tasks with any / tasks with
all missing facts matched**. Echo requires the identical phrase in
an argument of the first checked effect. Issuing that request does
not establish it succeeded or that the phrase came from memory.

| Five-word condition | Failed · 205 gaps | Echo in failures | Passed · 104 gaps | Echo in passes |
| --- | ---: | ---: | ---: | ---: |
| Previously reported overlap | 27 / 22 / 11 | 10 / 9 / 2 | 32 / 23 / 14 | 9 / 7 / 3 |
| Exclude listed fragments and previews | 24 / 19 / 9 | 7 / 6 / 0 | 30 / 22 / 14 | 8 / 6 / 3 |
| Also exclude earlier agent wording | 24 / 19 / 9 | 7 / 6 / 0 | 30 / 22 / 14 | 8 / 6 / 3 |
| Also require a unique fact ID within history | 17 / 14 / 6 | 5 / 5 / 0 | 26 / 19 / 11 | 7 / 5 / 2 |

The earlier agent wording check did not change these aggregate
five-word counts. Some phrases could still have been lost within a
fact. Uniqueness concerns the assigned fact statements in the same
history. The wording can recur in other records, in earlier tasks
or in a different history.

### Sensitivity to length

The same units apply after all exclusions. We did not select a
phrase length from the results.

| Words | Failures | Echo in failures | Passes | Echo in passes |
| --- | ---: | ---: | ---: | ---: |
| 3 | 44 / 33 / 15 | 14 / 14 / 4 | 51 / 35 / 26 | 20 / 15 / 8 |
| 5 | 17 / 14 / 6 | 5 / 5 / 0 | 26 / 19 / 11 | 7 / 5 / 2 |
| 8 | 5 / 5 / 2 | 0 / 0 / 0 | 9 / 7 / 2 | 3 / 2 / 1 |

### What remains after the replay probes?

Of the [76 still-unlinked occurrences in 51 failed tasks](dolphinbench-2026-12-25/clue-depth.md),
only four had a distinctive five-word match, one per task. One was
echoed. Among the 21 remaining gaps in 15 passes, one matched and
none were echoed. An agent could paraphrase the fact, use a different
source or apply a rule without repeating its words. The 72 remaining
unmatched occurrences in failures are **not** 72 proven search misses.

The earlier [audit](dolphinbench-source-audit-2026-12-27.csv) included
12 of these 119 failures and three of the 66 passes. Outside it,
15 qualifying fact occurrences remained in 13 failures and 26 in 19
passes. All four failed cases with a match among the 76 residual gaps
were outside that audit.

### Recount

[Phrase flags](scope/phrases.csv) has one row per task, one-based
fact position and length. Within each length, sum the binary flags
by task, then count positive totals and totals equal to the task's
missing count. Original, unlisted, before and specific are cumulative
steps in the table above. The echo column at each step is its subset.
Audited indicates membership in the earlier sample. Unreached marks
membership in the residual set after the replay stages and optional
opening. Never sum different lengths as distinct facts.

All 185 transcript hashes matched the archived source checks at
`7fb3745d`. The first digest check used the separate page comparison
build and stopped before counting. We corrected the build reference
and verified the actual stored binary. All three original overlap,
echo and control-hit counts matched for every task. The effect order,
visible fragments, preview counts and residual totals also matched.
The public flags omit raw messages and arguments. Only the original
archive allows rechecking the fragment and phrase joins.

## Before reviewing the passages · registration

The 32 tasks outside the prior audit can still repeat a fact or a
message from that audit or from each other. Check all 41 qualifying
occurrences before considering any new reading. Keep every supporting
primary fragment that passes the five-word test. Verify against the
frozen flags before inspecting reuse. Do not select one preferred
fragment, use the result to revise the test, or count messages made
visible only by a replay.

Within a history, measure distinct fact IDs, distinct unlisted source
IDs, distinct source texts and fact–source pairs. For text comparisons
collapse whitespace and case-fold only. Check both source identity
and full stored text, including identical copies of listed sources
for that fact. Report exact repeated visible fragments separately.
For the earlier 30 cases count overlap with any assigned fact, any
listed source and any previously displayed message, including previews
up to the first attempted effect. Use the entire trace for the prior
cases with no checked effect request, a conservative upper bound on
their visible source set. Keep earlier exposure distinct from what
the reviewers actually read.

Connect tasks sharing a qualifying fact, source, full source text or
displayed fragment, including indirect connections. Report component
sizes and mixtures of grades. Count components containing a failure
and no prior exposure to those facts or source identities across
the 30 earlier cases. Treat this as a conservative check of evidence
reuse, not statistical independence. If at least six such groups
remain across two histories, keep the masked check next. Otherwise
include independent new cases before interpreting a wider review.
Keep mixed and repeated groups together in any later sampling.

## Reuse results · 30 groups for 32 tasks

**Eleven groups contained a failure and shared no qualifying fact
or source ID with the earlier audit.** Eight were in Alex and three
in Riley. The threshold holds. Keep all 32 tasks in the review,
including passes, repeated evidence and the case with a prior display.

| Grade | Tasks | Fact occurrences | Distinct facts | Sources | Full texts | Exact fragments | Fact–source pairs |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Fail | 13 | 15 | 14 | 25 | 25 | 25 | 26 |
| Pass | 19 | 26 | 26 | 32 | 32 | 32 | 39 |
| Combined | 32 | 41 | 38 | 51 | 51 | 51 | 58 |

Twenty-nine tasks stood alone. The three tasks in the other group
shared evidence across two failures and one success. That overlap
is why the grade rows do not add up to the combined distinct counts.
No supporting source duplicated the normalized full text of a listed
source for the matched fact. The 51 exact fragments appeared in 64
deliveries. Forty appeared once, nine twice and two three times.
Whitespace and case normalization did not collapse further fragments.

In one failed task the actor saw a source also displayed in the earlier sample. None
of the qualifying fact IDs or supporting source IDs overlapped the
earlier assigned facts or their listed sources respectively. The
full-text check added no further overlaps. We used the entire trace
for six earlier cases without a checked effect request. These are
bounds on exposure, not a record of what a reader noticed.

[Reuse rows](scope/reuse.csv) join the five-word table by persona,
task and fact_index. Each row represents a fact and a qualifying
display. Count distinct deliveries before counting fragments. A
delivery can support several facts. All 73 rows correspond to 67
task–fact–source combinations. Fact, source, full text (text),
normalized fragment, exact fragment and delivery are separate local
ordinals within each history. Group identifies connected tasks across
the table. The other columns flag an exact normalized copy among the
fact's listed texts and earlier exposure by fact ID, listed source ID,
displayed source ID and full text. No raw identifiers are included.


### Reuse verification after review

The time test belongs to a phrase at its **first** display. In a
synthetic control, a phrase appeared in A, then in an agent argument,
then in B. The initial reuse calculation wrongly dropped B. It now
establishes eligibility once across all displays, then includes every
matching excerpt, including B. If the agent supplied the phrase before
A, neither qualifies. We checked both cases and re-extracted the
32 tasks. The entire reuse table stayed byte-identical (SHA-256
`4bf423b1e06dc12b5d12f8d7fe881a27e1a8dc22679de4e356235d0ac53ac208`).
