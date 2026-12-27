# Does routine wording displace a matching update?

**[Results](#results) · 27 December 2026.** Changing the routine
sentences left support intact. Changing role labels in those logs
exposed more complete evidence and some old assignments without
a correction. No search policy changed.

## Registration · 27 December 2026

In [the crowded search](CROWDED_SOURCES.md#project-outcomes), projects
differed in both subject and how often the routine logs mentioned
the role. Separate two properties of those logs within each project.
This is a new input perturbation on familiar synthetic data. Do not
change the server, queries, date policy, ordering or labels. Do not
test another retrieval policy on this panel.

Reuse the 14 forward stores' wide H and B paths from
[the original ledger](crowded/reads.csv) at `aa080c93`. Reversal did
not change whole-list completeness there. Keep both wordings together.
Make two fresh forward stores per project with the same binary,
write batches of 32 then the remainder, read-only grants after setup,
snapshot checks, observation dates, three exclusions and stopping rules.
Repeat only the changed inputs. For H and B in role order alternate
which mode goes first by store parity. Use wide and the two halves.
Halves only verify membership. Never merge them into the search.
Do not test S because removing a mandatory word from a competing note
would directly remove its eligibility.

### Controls

Use the [original material](CROWDED_SOURCES.md#inputs) and
[vocabulary](crowded/vocabulary.json). Keep all six editorial notes
and three exclusions verbatim. Each variant preserves the number of
words and numbers in every note, measured as Unicode word runs. This
does not assert identical index tokenization.

* V varies only incidental prose. Number the 72 log entries j from
  zero in date order. Replace the sentence after the log number with
  a name at floor(j / 8), verb at (floor(j / 8) + j) modulo 8, object
  at j modulo 8 and the phrase keyed by the remaining word count.
  Join with spaces and end in a period. This makes 72 distinct tails,
  retaining their shared headings, role labels and syntax.
* N leaves the original prose intact. Replace the paired role labels
  with the neutral pair only in logs that contained those labels.
  The project and topic still match. This changes document frequency,
  available word pairs and term coverage together.

The SHA-256 of compact inputs in project order, V then N, using
the same serialization as the original is
`448e2b53109a630ffb67f8cf37e729c99509c98024fcec513cebc28e79c6548c`.

### Decision

Check that the two halves' union is unchanged per path. If membership
changes, report it separately and do not attribute displacement to
ordering alone. Compare complete support at 64 first, then at eight,
with the original search under each mode. Report paired gains and
losses, changed orders, old evidence without a challenge, noise and
cost. Use 8 or 64 notes within the same 2,048 or 16,384 content bytes.
Preserve incomplete attempts, never replace histories.

A change in either direction at 64 in at least two projects with one
in each language warrants further investigation of that factor. Flag
any displacement or new old-only evidence even without replication.
This is a diagnostic threshold, not an adoption criterion. These
related histories cannot qualify a product change. No agent actions,
benchmark inference or paid calls.

## Sensitivity check after the main capture

V left all 64-note sets unchanged. Only Равника changed order at
that depth. Inspection exposed a confound in the original Russian
template “Для печати повестки нужна бумага.” It repeats the topic
бумага for Равника and includes a form of печать for Фаврона.
We keep both in the primary result. As a sensitivity check only,
restore that exact sentence wherever V replaced it in these two
projects. Keep V everywhere else. Run the same four queries and three
windows and compare full orders with the original forward rows.
Report any residual difference. Do not select or drop a project
based on the result.

## Results

**The role words in the competing notes mattered.** Varying the text
after those headings did not change complete evidence at either depth.
Replacing the role labels in the logs changed which relevant notes
ranked high enough to be seen. This identifies competition under
the current ranking. It does not justify rewriting logs, removing
repetitions or changing a search policy.

The two smaller windows together returned the same set of matching
observations before and after each perturbation on every path. The
78-day window hit the selection bound throughout. Each row has 28
comparisons, two wordings on 14 projects. H uses hints alone, B requires
the project. The second number of each pair is the changed input.

| Mode | Change | Slots | Complete | Gains / losses | Both wordings / 14 | Old only | Distractions |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| H | V | 8 | 3 / 3 | 0 / 0 | 0 / 0 | 3 / 3 | 201 / 201 |
| B | V | 8 | 3 / 3 | 0 / 0 | 0 / 0 | 3 / 3 | 200 / 199 |
| H | N | 8 | 3 / 13 | 10 / 0 | 0 / 3 | 3 / 1 | 201 / 175 |
| B | N | 8 | 3 / 13 | 10 / 0 | 0 / 3 | 3 / 1 | 200 / 175 |
| H | V | 64 | 11 / 11 | 0 / 0 | 3 / 3 | 0 / 0 | 1,747 / 1,747 |
| B | V | 64 | 11 / 11 | 0 / 0 | 3 / 3 | 0 / 0 | 1,747 / 1,747 |
| H | N | 64 | 11 / 19 | 8 / 0 | 3 / 7 | 0 / 2 | 1,747 / 1,723 |
| B | N | 64 | 11 / 19 | 8 / 0 | 3 / 7 | 0 / 2 | 1,747 / 1,723 |

* **Repeated prose.** V changed the eight-note set once in H and twice
  in B, all in Равника. At 64 it changed order twice per mode, with no
  set changes. No project gained or lost a complete result. In the
  [sensitivity check](crowded/restored.csv) each affected project kept
  17 original sentences and 55 varied ones. All 24 chains, including
  the two smaller windows, reproduced the original ordered day numbers.
  This check cannot exclude effects of repeated headings or syntax.
* **Term overlap.** N changed 28 of 28 first-page sets in H and 27 in B.
  At 64 it changed 28 H sets and 25 B sets. All eight gains per mode
  at 64 came from six dense projects, three in each language. The
  prespecified threshold for further investigation was met. Mixed
  projects had fewer role labels to remove and no complete-set gains
  at 64. No result here isolates the contribution of term rarity from
  that of term coverage or adjacent words.
* **New risk.** In both modes at eight, N removed three cases of old
  evidence without a warning and introduced one on Vintrell. At 64 it
  introduced two, on Канвель and Озерия. All three new cases involved
  the alternative wording. These are separate budgets. We did not test
  how a person or agent would act on the old evidence.

### Complete results per project

Numbers are out of two wordings. Both modes had the same counts per
project. V kept baseline completeness throughout. N changed the role
labels only in the routine notes.

| Project | Logs | Original at 8 | N at 8 | Original at 64 | N at 64 |
| --- | --- | ---: | ---: | ---: | ---: |
| Iveroak | dense | 0 | 2 | 0 | 2 |
| Равника | mixed | 0 | 0 | 2 | 2 |
| Лютица | dense | 0 | 1 | 0 | 1 |
| Tanwick | mixed | 1 | 1 | 1 | 1 |
| Durandel | dense | 0 | 0 | 0 | 0 |
| Осмера | mixed | 0 | 0 | 0 | 0 |
| Плюмия | dense | 1 | 2 | 1 | 2 |
| Norwick | mixed | 1 | 1 | 2 | 2 |
| Vintrell | dense | 0 | 1 | 1 | 2 |
| Канвель | mixed | 0 | 1 | 1 | 1 |
| Фаврона | dense | 0 | 2 | 0 | 2 |
| Gildmar | mixed | 0 | 0 | 2 | 2 |
| Belwyn | dense | 0 | 1 | 0 | 1 |
| Озерия | mixed | 0 | 1 | 1 | 1 |

### Cost

Each row costs 28 calls at eight notes and 224 at 64, inclusive of
the original 28. Bytes sum structured replies across all 28 queries.
Time is median / p95 milliseconds per query, summed over its pages.
The two original rows reuse the earlier measurements.

| Mode | Input | Bytes at 8 | ms at 8 | Bytes at 64 | ms at 64 |
| --- | --- | ---: | ---: | ---: | ---: |
| H | Original | 98,083 | 77.4 / 82.4 | 765,028 | 256.9 / 278.1 |
| H | V | 96,774 | 80.7 / 99.6 | 765,709 | 259.6 / 324.0 |
| H | N | 95,691 | 78.2 / 94.6 | 762,586 | 260.6 / 298.2 |
| B | Original | 98,047 | 73.2 / 79.8 | 764,827 | 251.6 / 269.4 |
| B | V | 96,759 | 75.3 / 96.7 | 765,530 | 258.7 / 290.6 |
| B | N | 95,439 | 75.9 / 94.1 | 762,653 | 254.6 / 334.5 |

The 28 new stores completed in 167.23 seconds with four workers,
including setup and 2,016 search pages. The two-store sensitivity
check took 18.61 seconds for setup and 144 pages. Neither consumed
paid responses.

### Recount

[Changed searches](crowded/routine.csv) use the
[original columns](CROWDED_SOURCES.md#how-to-recount), replacing the
write order with the variant. All writes here ran forward. Match
the [pairs](crowded/routine-pairs.csv) on project, arm, variant and
prefix size. In the baseline select the forward order and match on
project and arm. Compare unions of day numbers across early and late
to check membership, then compare the wide prefixes at each cap.
A changed order means any difference in the sequence. A changed set
ignores order. A role pair replacement may change word length in bytes.

Score both prefixes with the original passage key. Count old evidence
and distractions exactly as in the original comparison. Costs for the
eight-note prefix cover the first page. At 64 they include all seven
continuations. The comparison omits the diagnostic halves, setup and
verification. Timings are descriptive across separate collections.

The private V and N JSON records have concatenated SHA-256
`7f341d2d06fd6212f629e14d552bc21b94cb56ad2751588b42a1a3d6cfb8fd88`
in project order, V before N. Recounting against the replies matched
all 224 comparisons, including order, exposure, timing and bytes.

## Archive exposure · rules before counting

The synthetic records repeat their headings. How often do the actual
[3.4.0 searches](dolphinbench-2026-12-25/reads.csv) even show a similar
pattern? Use all successful query, hints and combined searches before
the first request for a required tool. Verify counts, selectors and
primary bytes on the archived replies. Include blank searches in the
denominator. Inspect up to the first eight primary texts in order.
Do not score answers, replay calls, select by outcome or publish text.

Count pages with at least one pair of nonempty Unicode word sets at
Jaccard similarity ≥ 0.70 after case folding. Use the same threshold
as in the [earlier design](CROWDED_SOURCES.md#decision-and-costs).
Separately, on full eight-item prefixes, check for at least two distinct
words from the public query and hints together, each appearing in at
least seven items. Neither indicator implies redundant meaning. Count
distinct tasks as well as searches. Break out the previously defined
[119 failures with incomplete sources](RECALL_HINT_DIAGNOSTICS.md#before-the-first-request-for-a-required-tool)
only after computing both indicators. Report counts for all selectors.
No answer key contributes to the indicators or any product rule.

### What appeared on the archived pages

**Similarity between visible texts was uncommon on these pages. Shared query
words were much more common.** In 913 successful searches across
482 tasks, 545 replies showed at least two primary texts. Only seven
had a similar pair in the inspected prefix. Of 387 replies showing
at least eight primary texts, 225 had two or more query words that
each appeared in at least seven of the first eight. Four searches
satisfied both indicators. The indicators use different denominators.

Each cell gives searches / distinct tasks. Tasks can use several
selectors and appear in multiple rows. Full prefix means at least
eight primary texts, regardless of clipping. The last column requires
both common words and a selection limit.

| Sample | Selector | All | At least two | Similar pair | Full prefix | Common words | Common and limited |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| All | Query | 587 / 482 | 247 / 213 | 4 / 4 | 111 / 106 | 105 / 100 | 10 / 10 |
| All | Hints | 312 / 256 | 295 / 243 | 3 / 3 | 274 / 226 | 120 / 103 | 116 / 101 |
| All | Both | 14 / 12 | 3 / 3 | 0 / 0 | 2 / 2 | 0 / 0 | 0 / 0 |
| All | Any | 913 / 482 | 545 / 410 | 7 / 7 | 387 / 321 | 225 / 198 | 126 / 111 |
| Gaps | Query | 152 / 119 | 59 / 49 | 2 / 2 | 24 / 22 | 24 / 22 | 3 / 3 |
| Gaps | Hints | 72 / 53 | 64 / 47 | 0 / 0 | 59 / 43 | 20 / 17 | 20 / 17 |
| Gaps | Both | 7 / 5 | 3 / 3 | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Gaps | Any | 231 / 119 | 123 / 86 | 2 / 2 | 83 / 63 | 44 / 38 | 23 / 20 |

The [per-search counts](crowded/archive-exposure.csv) join to the
original reads by persona, task and order. The protocol was recorded
in `3e6949cc`. We validated each conversation with the upstream
check_messages function. We compared the selector, primary item count,
UTF-8 text bytes and selection limit with the original rows. Use
Unicode word runs after case folding, retaining numbers and function
words without stemming. The raw task files, read once each in order
of first appearance among eligible rows, had concatenated SHA-256
`32c2abe2a55db11b05b81f2e029d0708b72fe5f29674a789ed5cc71ae308af14`.

Mandatory words often recur by construction. In the 119 failures
with gaps, 17 tasks had a hints-only reply with both common words
and a limit. None of the 72 hints-only replies in this group had
a similar pair under this test. Visible excerpts can hide repetition
elsewhere. A frequent word can be essential. These observations
cannot show that a particular ranking caused a failure or estimate
how many actions a change would recover. They give little reason
to prioritize removing similar texts from the first page.
