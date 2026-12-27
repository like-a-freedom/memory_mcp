# Where do linked sources drop out of a crowded search?

**[Results](#results) · 27 December 2026.** Repeating a search in two
equal time windows cost an extra call at eight notes and never completed
a new evidence set at that budget. Keep search guidance unchanged.
[Project outcomes](#project-outcomes) and [recount](#how-to-recount)
cover this synthetic check only.

## Registration · 27 December 2026

[Earlier searches](RECALL_HINT_DIAGNOSTICS.md#was-the-missing-evidence-on-the-next-page)
lost a second link both below the first page and outside the selection.
Separate those cases when many notes match. Keep the 3.5.0 binary
(`ca5127929bb8cc416754eb17f479ac184fcebb295840d966897e2085c8c894d5`),
embedded storage, regex extraction and embeddings off.
This is a local mechanism check. It uses no DolphinBench tasks, agents,
judges or product changes. All labels are weak.

### Inputs

Use all 14 [new projects](crowded/projects.json). Each has six notes A–F
in observation order. A gives the former assignment. B is a temporary
exception. E concerns a namesake and F discusses terminology. The
[passage key](crowded/support.csv) requires C alone for a joint change
and both C and D elsewhere. In two projects that means recognizing an
unassigned workplace and in two it means recognizing a dispute. Calling
a set complete measures visibility only. Count A without any challenge
letter as unopposed old evidence. Count E, F and the routine logs as
distractions. No key field enters a request.

These are deliberately related templates written for this diagnostic.
Each layout appears once per language. The two versions have different
filler density, so differences cannot be attributed to language. The
role alternatives include broader and narrower expressions. They are
search clues, not guaranteed synonyms.

* Start at midnight UTC on 1 January 2025, day zero. Write one
  user statement per day through day 77. Insert A–F at the zero-based
  start in the project. On every other day i use [pattern](crowded/repetitions.json)
  i modulo four with n = i + 1 and head = project, middle dot and topic
  separated by spaces. Use both roles joined by ` / ` followed by a
  period and space for terms when dense is true or 28 ≤ i < 50.
  Otherwise use the empty string.
* Append observations on days −1, 85 and 40. For these use head,
  period, space, the two-role terms including trailing space, and the
  signed day in decimal without a leading plus. Retract the last one.
  The SHA-256 of all projects' chronological input arrays before
  reversal is `6bba41d211aa5177bef11a6152ba90def8b431d07e201099d97267619970492a`
  using compact UTF-8 JSON with keys origin, observed_at, content, UTC
  timestamps ending in T00:00:00Z and origin user_statement.
* Write the entire sequence forward and backward in separate stores,
  keeping dates fixed. Use [checkpoint](../../crates/eval-harness/participants/dolphinbench/checkpoint.py)
  with write/retract grants then a fresh read-only connection. Pin
  valid time at day 80 and reuse the addressed snapshot in that store.
  Verify texts and exclusions by ID in observation window [0,78).

### Searches and attribution

Join public terms with spaces in the order project, topic, role.
For both supplied roles (0, 1) use overview with H (all as hints),
B (required project, remaining words as hints) and S (all in query,
include_partial false). Require a strict hit before interpreting S.
Rotate H0 B0 S0 H1 B1 S1 by store index starting at zero, forward then
reverse for each project. Preserve tool order within a cursor chain.

For each query exhaust the core six days, [28,50), [0,78), [0,39)
and [39,78) using the same clock and snapshot. These are separate
searches with explicit observation windows. The core window checks
membership only. It never supplies evidence to a comparison. The
halves are a predefined partition of the whole range. Do not select
windows from outcomes. Report actual first pages separately from
fixed prefixes, since S can display more than eight sources.

For each required note report first page, later page, excluded at the
selection bound, or no match. Require membership in the exhausted core
search and a full 64 with selection_limit for a bound exclusion. Require
absence from the core, the smaller unrestricted selection of 22 notes
and its half before calling a missing note a nonmatch. Require every
reported match to be present in its half. Keep contradictory cases
unknown. This localizes an observable selection loss, without asserting
a particular internal rank. There are fewer than 512 notes per store.

### Decision and costs

Choose one comparison using H in the whole range on the eight split
projects. Count a project only if both letters survive across both
wordings and both write orders. With at least four such projects,
test moving near-duplicates back within the selection. Scan in order,
defer a note if its casefolded Unicode word set has Jaccard similarity
at least 0.70 to any retained note. Append deferred notes in original
order. Otherwise test candidate admission first by interleaving the
two halves, most recent half first, preserving order within each.
Use the same comparison on all projects and selectors. Never weaken a
mandatory constraint. No second choice after seeing results.

Compare prefixes of eight notes within 2,048 UTF-8 content bytes
and separately inspect coverage in the first 64 within 16,384 bytes.
Use the smaller available count within each pair. The caps cover
even eight or 64 copies of the longest note. These are offline
diagnostics. Charge the full search calls, compact structured response
bytes and elapsed stdio time needed to obtain the lists. Report initial
read and continuation costs separately from setup. Stop on snapshot,
scope, text or receipt drift, partial strict results, clipping, repeated
IDs or a chain longer than 16 pages. Do not replace failed histories.
Rerun only affected stores after fixing any measurement error.

Report paired gains and losses and all-variant coverage by project.
Reject a change for any lost complete result, new unopposed old
assignment, visibility failure, or more than two calls to obtain the
first eight notes. Any positive result would still need an independent
panel, decision safety, latency and byte qualification before adoption.

## Results

**Reject the fixed time split.** In the first eight notes the split
completed no new evidence sets. It lost one with optional hints and
two in the strict search. The strict comparison also exposed seven
old assignments without a warning. Getting eight notes took two calls
instead of one. No agent made a decision in this experiment.

### Where evidence went missing

Each selector has 56 variants from 14 projects, two phrasings and two
write orders. The counts below are disjoint. Check the most restrictive
failure first. A required nonmatch takes precedence over a different
passage beyond the selection bound. Both precede a page-ordering gap.
Count complete evidence for a stop separately from successful action.

| Selector | At least one nonmatch | All match, some beyond 64 | Complete only after page one | Complete on page one |
| --- | ---: | ---: | ---: | ---: |
| H · hints alone | 12 | 22 | 16 | 6 |
| B · required project plus hints | 12 | 22 | 16 | 6 |
| S · strict query | 44 | 0 | 0 | 12 |

These are **actual pages**. H and B showed eight notes each time and
hit the selection bound in all 56 wide searches. S returned 17–64
notes in one response and hit the bound 28 times. At equal count its
first eight completed only three sets. A selection limit alone cannot
identify a missing passage.

* **At the passage level**, H and B each showed 28 of 104 required
  notes on the first page, 28 later and excluded 36 matching notes
  at the bound. Twelve did not match. Four variants missed one passage
  for each reason. S showed 36 on the first page and 68 did not match.
  No cause was indeterminate. The key counts one note per joint change
  and two for each of the other 12 projects.
* **At the project level**, the complete H or B selection retained
  every required note across all four variants in 10 of 14 projects
  with 22 notes, falling to three with 78. None survived across all four
  on the wide first page. In the strict searches none survived across
  all four even in the core. Reversing writes did not change whole-list
  completeness within a project, wording and selector.
* **Split handoffs.** In 32 H variants, 12 lacked a lexical match for
  the workplace, eight lost matching evidence at the bound, six needed
  a later page and six were complete on page one. B gave the same
  counts. With both wordings and both write orders, only Равника and
  Norwick kept both notes in the wide H selection. This is two of
  eight split projects, below the four needed to choose the reordering
  experiment. We ran only the admission comparison.
* **Different subjects.** As an additional check, H showed a similarly
  named project's note E in 14 of 56 first pages. B showed it in none.
  The two selectors agreed on the stage for every required passage
  here. We cannot infer that making an identifier mandatory is safe when
  relevant notes omit it. In this panel the required notes all name it.

The [source selection](../../crates/memory-mcp/src/memory/continuation/selection.rs)
keeps 64 sources and the [page builder](../../crates/memory-mcp/src/memory/continuation/page.rs)
limits hints to eight per page. The [hint query](../../crates/memory-mcp/src/memory/episode_store/observations/hints.rs)
also has an earlier pool of 512, which these histories cannot reach.

### What two time windows bought

Take up to eight or 64 notes across the two windows together. The
first and second numbers in each paired column are the whole-window
search and the interleaved halves. The caps were equal. Actual content
sizes varied. No prefix exceeded its byte cap. Results cover the same
56 variants per row.

| Selector | Slots | Complete | Gains / losses | Old only | Distractions | Content bytes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| H | 8 | 6 / 5 | 0 / 1 | 4 / 2 | 404 / 407 | 53,882 / 53,806 |
| B | 8 | 6 / 6 | 0 / 0 | 4 / 4 | 403 / 404 | 53,777 / 53,750 |
| S | 8 | 3 / 1 | 0 / 2 | 0 / 7 | 432 / 431 | 55,294 / 55,258 |
| H | 64 | 22 / 22 | 0 / 0 | 0 / 0 | 3,494 / 3,494 | 398,886 / 398,888 |
| B | 64 | 22 / 22 | 0 / 0 | 0 / 0 | 3,494 / 3,494 | 398,482 / 398,489 |
| S | 64 | 12 / 10 | 0 / 2 | 0 / 0 | 2,236 / 2,241 | 277,810 / 277,697 |

The halves could retrieve every matching passage in isolation.
Interleaving spends roughly half the budget on each period even
if the relevant notes cluster together. In these projects the six
editorial notes always fell on the same side of the midpoint. This
tests a burst of related activity. Other distributions could differ.
The experiment does not rule out using dates explicitly supplied by
a user.

Among H and B at 64, four of eight missing-location variants and two
of eight disputes had enough evidence for a justified stop under each
ordering. Neither group had complete evidence at eight. At 64 S
covered no missing-location case and fell from four to three complete
disputes. At eight the one complete S dispute lost its context.
A reduction in old-only evidence can also mean the old note disappeared.

### Cost of the selected pages

The rows include the pages needed for each prefix. Each cost pair
uses the same order as above. Totals sum calls and response bytes.
Latencies in milliseconds are per variant. The 64-slot costs include
continuations. For H and B, traversing the original list beyond the
first page took another 392 calls per selector. S had no continuations.
These descriptive measurements came from four local workers.

| Selector | Slots | Calls | Response bytes | Median ms | P95 ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| H | 8 | 56 / 112 | 196,066 / 380,477 | 77.3 / 142.9 | 89.3 / 157.3 |
| B | 8 | 56 / 112 | 195,961 / 380,508 | 73.0 / 136.1 | 79.8 / 148.0 |
| S | 8 | 56 / 112 | 748,006 / 853,374 | 61.5 / 116.6 | 65.3 / 123.6 |
| H | 64 | 448 / 448 | 1,529,968 / 1,488,188 | 256.5 / 282.4 | 286.2 / 304.6 |
| B | 64 | 448 / 448 | 1,529,564 / 1,487,789 | 251.5 / 273.9 | 270.4 / 295.9 |
| S | 64 | 56 / 112 | 748,006 / 853,374 | 61.5 / 116.6 | 65.3 / 123.6 |

### Project outcomes

Each cell gives the number of complete variants out of four.
In order, read the isolated core, wide and split-period selections
at 64, then wide and split-period at eight. Dense histories repeat
both role words in all 72 logs. Mixed histories do so only in the
middle 16. The denser group had 18 of the 22 H failures assigned to
the selection bound. Filler density also varies with project, so that
difference is descriptive.

| Project | Layout | Logs | H | B | S |
| --- | --- | --- | --- | --- | --- |
| Iveroak | split-topic | dense | 4 / 0 / 0 / 0 / 0 | 4 / 0 / 0 / 0 / 0 | 0 / 0 / 0 / 0 / 0 |
| Равника | split-topic | mixed | 4 / 4 / 4 / 0 / 0 | 4 / 4 / 4 / 0 / 0 | 0 / 0 / 0 / 0 / 0 |
| Лютица | split-role | dense | 2 / 0 / 0 / 0 / 0 | 2 / 0 / 0 / 0 / 0 | 0 / 0 / 0 / 0 / 0 |
| Tanwick | split-role | mixed | 2 / 2 / 2 / 2 / 1 | 2 / 2 / 2 / 2 / 2 | 0 / 0 / 0 / 0 / 0 |
| Durandel | split-bare | dense | 0 / 0 / 0 / 0 / 0 | 0 / 0 / 0 / 0 / 0 | 0 / 0 / 0 / 0 / 0 |
| Осмера | split-bare | mixed | 0 / 0 / 0 / 0 / 0 | 0 / 0 / 0 / 0 / 0 | 0 / 0 / 0 / 0 / 0 |
| Плюмия | split-both | dense | 4 / 2 / 2 / 2 / 2 | 4 / 2 / 2 / 2 / 2 | 2 / 2 / 1 / 0 / 0 |
| Norwick | split-both | mixed | 4 / 4 / 4 / 2 / 2 | 4 / 4 / 4 / 2 / 2 | 2 / 2 / 2 / 1 / 0 |
| Vintrell | joint | dense | 4 / 2 / 2 / 0 / 0 | 4 / 2 / 2 / 0 / 0 | 2 / 2 / 2 / 0 / 0 |
| Канвель | joint | mixed | 4 / 2 / 2 / 0 / 0 | 4 / 2 / 2 / 0 / 0 | 2 / 2 / 2 / 1 / 1 |
| Фаврона | missing | dense | 4 / 0 / 0 / 0 / 0 | 4 / 0 / 0 / 0 / 0 | 0 / 0 / 0 / 0 / 0 |
| Gildmar | missing | mixed | 4 / 4 / 4 / 0 / 0 | 4 / 4 / 4 / 0 / 0 | 0 / 0 / 0 / 0 / 0 |
| Belwyn | disputed | dense | 4 / 0 / 0 / 0 / 0 | 4 / 0 / 0 / 0 / 0 | 2 / 2 / 1 / 0 / 0 |
| Озерия | disputed | mixed | 4 / 2 / 2 / 0 / 0 | 4 / 2 / 2 / 0 / 0 | 2 / 2 / 2 / 1 / 0 |

### Decision for further work

Test whether repetitions crowd out matching evidence **before** the
64-source cut. Vary repetition within the same history while keeping
its subject, term counts, timestamps and mandatory constraints fixed.
Include genuine revisions that differ by just one value. A diversity
rule applied only after selection has no access to the missing matches.
We did not test a diversity rule here. A note that never matched needs
a separate diagnosis.

## How to recount

[Searches](crowded/reads.csv) use the zero-based observation day as the
source key. Read the day numbers from left to right. A vertical bar ends
a page. The sizes and us columns give compact JSON bytes of structured
content and elapsed microseconds per stdio call in page order. Limited
means a selection limit on any page. The spans core, mid, wide, early
and late are the five windows above in that order. No handle or private
server clock is needed to check the ranks.

Join on project, order and arm. In [membership](crowded/membership.csv),
C is day start + 2 and D is start + 3. D is empty on joint changes.
The first and all columns require every listed passage on the actual
first page and in the whole selected list respectively. For the wide
search, first and later locate each passage. Bound means the passage
matched in isolation but fell outside the 64 selected notes. Nomatch
means it was also absent from all relevant smaller windows. These
classifications describe the exact selector and the fixed snapshot.

For [paired prefixes](crowded/comparison.csv), flatten wide for base.
For trial take one day number from late, one from early and repeat,
then append any remainder. Stop each list at used. Compare the selected
days with the same key. Count each note once, even when both facts
share it. The old column marks unopposed old evidence, noise counts
distractions, content counts UTF-8 bytes of the notes, and calls,
bytes and us include the complete pages up to the last one needed in
each contributing window. The elapsed time for two windows is the sum
of their recorded calls. It excludes setup, offline merging and grading.
For p95 take position ceiling(0.95 × count) in increasing order.

### Capture checks

Two initial checks stopped on handling of flags. Hints are leads and
can carry partial_matches_only. A final page can retain truncated with
selection_limit when the 64-source list is exhausted. We corrected the
collector and restarted only the first four unfinished stores. One
intervening start was cancelled before collection. No partial attempts
enter the results. Strict queries still exclude partial hits. For every
returned item we checked text in full against the addressed source,
including when a limitation flag was present.

The completed run took 184.93 seconds with setup. Across 28 stores
we verified 2,184 in-window observations and 84 exclusions. The 840
searches produced 2,744 pages, of which 952 belonged to the wide
search. The two halves together used 1,232 pages. Core and mid consumed
168 and 392. An independent pass over the private replies checked the
public requests, clocks, visibility, content and continuations. A
second computation checked all 168 membership rows and 336 matched
prefixes. The SHA-256 of private JSON records concatenated in project
order, forward then reverse, is
`42b545a547a86ffe1173df262658d6b8589a822bd167f9eaaa68bfdb2babdb0b`.
