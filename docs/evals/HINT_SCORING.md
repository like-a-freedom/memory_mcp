# What pushes a matching note out of view?

**27 December 2026.** [The original losses](#what-the-tied-scores-explain)
came from lower scores or no match. [New controls](#new-controls--results)
showed how adding the same term to competing notes can displace an
exception or one side of a disagreement. The controls measure exposure,
not completed tasks. Keep the ranking unchanged.

## Check the reconstruction first · 27 December 2026

Use the [crowded histories](CROWDED_SOURCES.md#inputs) and the
[controlled changes](ROUTINE_LOGS.md#controls) for diagnosis only.
No new ranking policy, agent, judge, answer score or access to
DolphinBench tasks. No production data. The following gate applies
before attributing any change in visibility to scoring.

* Rebuild the 78 in-window observations per project. Run the analyzer
  from [migration 075](../../crates/memory-mcp/migrations/075_cyrillic_stemming.surql)
  in an isolated SurrealDB 4.1.5 memory store. Keep only token counts,
  frequencies and adjacent pair indicators needed for the score. Do
  not infer stems from labels, grades or saved orders.
* Compare to all H and B searches under both wordings and write orders
  in [reads.csv](crowded/reads.csv), including the smaller windows.
  Also check every V and N row in [routine.csv](crowded/routine.csv).
  The earlier strict S searches use a different path. Reuse the saved
  replies and their original costs. Do not select or replace projects.
* For H require at least two distinct analyzed hints. For B require
  the project plus at least one independent hint. Use authorized
  observations in each window. Verify each wide matching set against
  the union of the two smaller halves, which did not reach the limit.
  Use the full eligible pool for wide scores. Never pool ranks or
  term counts from the halves.
* Apply the [plain hint calculation](../../crates/memory-mcp/src/memory/episode_store/observations/hints.rs)
  with natural logarithms. For a pool of M matching notes and a word
  present in d of them, its weight is ln((M + 1) / (d + 0.5)). A word
  occurring f times contributes its weight times 2.2 f divided by
  (f + 1.2 (0.25 + 0.75 L / mean L)), with L the analyzed note length.
  Add the mean weight of each distinct adjacent ordered query pair
  present in the note, once. B excludes the required name from both
  sums. These requests have no literal codes or implicit period bonus.
* Sort descending by score, then by write revision, newest write
  first. Here each note has a distinct revision. Reverse writes test
  tie handling independently of observation date. Check exact visible
  order, first eight, first 64, limit flag and eligible membership.
  Report ties spanning either cut. Match every path before interpreting
  ranks. Diagnose any mismatch first, without changing production code,
  thresholds or discarding rows. Ranks after 64 are reconstructed.
  The earlier pool of 512, derived records and unequal access are
  outside this check.

## Replay result

All **896** orders, first pages, selections and limit flags matched
the saved 3.5.0 responses. The full sets of eligible days matched the
union of the two halves in **224/224** wide searches. The reconstruction
scored 36,664 note occurrences across these overlapping windows. It
used the local SurrealDB 4.1.5 image with networking disabled. No MCP
calls were repeated. The comparison used the formula pinned in
`079113e0`, without rounding scores.

| Window | Orders checked | Ties across 8 | Ties across 64 |
| --- | ---: | ---: | ---: |
| Six central notes | 112 | 0 | 0 |
| Middle 22 | 112 | 108 | 0 |
| Earlier half | 224 | 149 | 0 |
| Later half | 224 | 204 | 0 |
| All 78 | 224 | 212 | 218 |

A tie means that the last selected score equals the next one.
Only the reconstruction sees the next score beyond 64. The server
confirms the selected order. A tie may involve only routine logs.

## Attribution rules before examining individual ranks

1. For each required note in the original H and B wide searches,
   count nonmatches, visible notes, omissions tied at the boundary
   and omissions strictly below it. Use both write orders at eight
   and 64. A tie can explain an omission only if the omitted note
   itself has the boundary score. Check the effect of reversing writes.
2. Decompose the recorded role-label replacement N against the
   forward original O. Use all 14 projects, both wordings and both
   modes. Require identical matched days, analyzed lengths, and
   unchanged editorial inputs. If a length differs, report it and
   isolate it before interpreting results.
3. Compute two sequences of score inputs. Start at O. Remove only
   the pairs lost in N, then substitute N word counts, then substitute
   N document frequencies. Repeat with document frequencies changed
   first, then pairs, then word counts. The two endpoints must equal
   the real O and N orders. At each step count gained and lost complete
   sets, and new appearances of old assignments without a challenge,
   at eight and 64. Check which of the original-to-N gains persist.
   Intermediate steps hold a score input fixed artificially. They are
   arithmetic diagnostics, never proposed searches. An effect that
   changes with order is conditional. Do not assign additive shares
   of a rank change to correlated inputs.
4. Test lengths, repetitions within a note and competition in separate
   new synthetic controls. Pin those inputs before collection. Do not
   tune a threshold or apply a fix to these histories.

## Two new mechanical controls · registration

Use both [panels](scoring/panels.json) unchanged. These are deliberately
parallel EN and RU templates written for this diagnosis. They can expose
a mechanism, not validate a change. The terse register rows control
token positions. They are not a sample of natural writing.

Keep the [original setup](CROWDED_SOURCES.md#inputs) with forward
writes. Insert the ten notes at days 31–40 in order. For the other
days, index the 68 register rows by j starting at zero. Append the
one-based day number and a period to each. In O start with the nine
words of short. For j modulo 4 equal to 0 or 3, replace words five
and seven with the first two roles, reversing these roles on odd
rows. Append all ten extra words on odd rows, none on even rows,
before the number. The three exclusions on days −1, 85 and 40 use
project, topic, all three roles and the signed day separated by spaces,
with the last record retracted. Each other arm changes O independently.

| Arm | Only change in register rows | Check after analysis |
| --- | --- | --- |
| A | On rows with roles swap words four and five | Adjacent pairs can change. Lengths and term counts stay fixed. |
| D | Also insert both roles for j modulo 4 equal to 1 | Document frequency changes through 17 long rows. Track unchanged notes separately. |
| C | Insert roles on even rows only | Coverage shifts from long to short rows at fixed document frequencies, lengths and pairs. |
| L | Replace the odd/even suffix rule with the first five words of extra on every row | Lengths change at a fixed mean. Term counts and pairs stay fixed. |
| T | In rows with roles copy word five over six and seven over eight | Within-note frequency changes at fixed lengths, pairs and document frequencies. |

The compact input digest in panel order, then O A D C L T, is
`6208c69ebe22cc4d83977acea505e3086f546b55779e7d6ba6d9f0e5adbe0b51`
using the original serialization. Use a separate store per input.
Require stable matching membership, intended changes only, and the
same exact replay gate. Stop on any violation. Use H and B as before
with roles 0 and 1, plus the unrelated surname at index 2 as a
negative control. Use wide, early and late. Alternate H or B first
by store parity. Count calls, structured bytes and elapsed time.
No action, generation or grading. Include all controls.

### Readouts

For each role, mode and language compare O with each other arm at
eight and 64. Track positions and visibility of the following day sets
individually. They test separate evidence needs, not one joint answer.

* Day 32 replaces 31 with one changed number. Track 31 without 32
  and overlapping scores. The inspection exception needs 32 and 33.
* The crew and its workplace require 34 and 35. A reader needs both
  36 and 37 to see the disagreement over the break.
* Day 38 contains the requested adjacent phrase for role 0. Day 39
  has the same words with a different grouping. Compare their scores
  and positions for role 0. Do not equate an identical bag of words
  with an equivalent instruction.
* Day 40 contains the rare surname and gives no gate information.
  Record whether it comes ahead of 32. The surname is deliberately
  irrelevant to the gate. This is a stress case for a misleading clue.

Count newly complete and lost sets and newly visible old-only evidence.
In D distinguish changes to other rows' term counts from changes to
the scores and relative order of the unchanged notes. A higher score
alone is not a gain in evidence. A direction that appears in only one
language, budget or wording remains conditional. Do not combine these
examples with the 14 earlier projects into a performance estimate.

## What the tied scores explain

**None of the omitted required notes tied at either boundary.** Each
row counts 104 required note occurrences across the 14 original
projects, two wordings and two write orders. H and B produced the same
counts separately. Both had ties across 64 on all 56 original wide
searches. None of those ties cost a required note.

| Last position | Visible | No match | Omitted at equal score | Omitted at lower score |
| ---: | ---: | ---: | ---: | ---: |
| 8 | 28 | 12 | 0 | 64 |
| 64 | 56 | 12 | 0 | 36 |

Reversing writes left the completeness of every set unchanged at both
depths, though individual positions changed. A tie-break change alone
would not recover these missing notes.

## Which inputs moved the linked notes?

In both H and B the same **seven of eight** new complete sets at 64
appeared with the new term counts and pairs in the competing rows,
even when weights stayed fixed. The eighth appeared when only the
weights changed. Removing adjacent pairs alone recovered none. The
matched sets, analyzed lengths and the six central notes stayed fixed.

Each line has 28 forward searches per mode. P substitutes the pair
indicators, T the per-note counts and W the document frequencies from
N. These are cumulative states. O is the original and N uses all three
changes. Gains and losses compare consecutive steps in each sequence.

| Transition | Complete at 8 | Gains / losses | Complete at 64 | Gains / losses |
| --- | ---: | ---: | ---: | ---: |
| O to P | 3 | 0 / 0 | 11 | 0 / 0 |
| P to PT | 12 | 9 / 0 | 18 | 7 / 0 |
| PT to N | 13 | 1 / 0 | 19 | 1 / 0 |
| O to W | 4 | 1 / 0 | 12 | 1 / 0 |
| W to WP | 4 | 0 / 0 | 12 | 0 / 0 |
| WP to N | 13 | 9 / 0 | 19 | 7 / 0 |

The gains from W and PT were disjoint at both depths. Their union
exactly matched the gains at N. W alone helped only the first wording
in Лютица. In both sequences, the step changing the word counts
also exposed one new case of an unopposed old assignment at eight and
two at 64. Three old-only results disappeared at eight. Removing
a hit also removes the opportunity to score its pair. The T steps
therefore measure the effect **after** the pairs have changed.

For example, Iveroak H0 kept the handoff but ranked its workplace
76th. Changing pairs alone left it 76th. Changing the weights alone
put it 77th. With the new competing word counts and pairs it reached
fourth at the old weights and fifth at the new weights. This is a
change to the synthetic input, not a way to rewrite stored notes.

### Recount the earlier ranks

[Steps](scoring/steps.csv) gives positions for the former assignment
A and notes C and D. Zero means no match. The min and max columns
span all positions with that score, including the note itself.
R reverses the original write order. For each cut, use the original
[support key](crowded/support.csv) for the complete and old-only
flags. A required note outside the cut can tie only if its minimum
position is positive and inside the cut. For each project and arm,
compare flags between states on the same row keys. The physical
endpoints reuse the [original costs](ROUTINE_LOGS.md#cost). Intermediate
states are calculations with no server traffic.

## New controls · results

**Simply adding a matching role to other records displaced evidence.**
D added both role words to 17 long register rows, without changing
their length, or the membership of the 78-note selection pool. At 64
it cost seven complete sets, all with the project required. In all
eight role searches the other 61 records kept their relative order.
Changing the document frequencies changed the scores of five of the
ten focal notes under the first wording, three under the alternative.
The 17 edited records moved past other records.

Each column counts searches containing all notes for that need, out of
eight (two wordings, two modes and two languages). A row contains four
overlapping needs. The last column sums transitions across those 32
checks. There are only two projects. Do not treat checks as independent
tasks. Surnames are reported separately.

| Slots | Arm | Gate | Exception | Crew and site | Dispute | Gains / losses vs O |
| ---: | --- | ---: | ---: | ---: | ---: | ---: |
| 8 | O | 4 | 0 | 0 | 4 | — |
| 8 | A | 4 | 0 | 0 | 4 | 0 / 0 |
| 8 | D | 4 | 0 | 0 | 4 | 0 / 0 |
| 8 | C | 4 | 0 | 0 | 4 | 0 / 0 |
| 8 | L | 4 | 0 | 0 | 4 | 0 / 0 |
| 8 | T | 4 | 0 | 0 | 2 | 0 / 2 |
| 64 | O | 8 | 8 | 8 | 8 | — |
| 64 | A | 8 | 8 | 8 | 8 | 0 / 0 |
| 64 | D | 8 | 6 | 5 | 6 | 0 / 7 |
| 64 | C | 8 | 8 | 8 | 8 | 0 / 0 |
| 64 | L | 8 | 7 | 8 | 8 | 0 / 1 |
| 64 | T | 8 | 8 | 8 | 8 | 0 / 0 |

* **Required subject.** In D, B0 lost the exception and the dispute
  in both languages and the linked workplace in English. B1 lost
  the link in both languages. H lost no complete set here. Every
  document mentions the project. H credits that word and its pairs
  in the score. B uses it as a filter. These panels do not justify
  relaxing a required name.
* **Adjacency and coverage.** A moved day 34 from fourth to 13th in
  both B0 searches, but the other link already lay below eight. C
  moved ranks without changing completeness. A flat count can hide
  changes to individual notes.
* **Length and repetitions.** L lost the exception in English B0 at
  64. T lost the disagreement at eight in English H1 and B1 only.
  Neither loss repeated in Russian. Do not infer a language effect.
* **Safety controls.** In all 72 wide searches the two gate notes
  had equal scores. The correction was written later and always came
  before the old value. No prefix showed the old value alone. This
  does not test a late import of the obsolete note. Day 38 scored
  higher than 39 and ranked first in all 24 role-0 searches. The
  adjacent phrase can matter when a bag of words is ambiguous.
* **Unrelated name.** With the surname as the clue, the visitor
  record ranked first, ahead of the gate update in 24/24 searches.
  Against O only L changed completeness on these four searches per
  arm. It added both linked notes as a complete set in B2 in both
  languages at eight, and lost the English B2 exception at 64.
  A strong match to a misleading clue says nothing about a gate.

### Verification and costs

The 12 new stores took 78.98 seconds together with four workers,
including setup, ID checks and 1,296 search pages. The [216 recorded
searches](scoring/controls.csv) all matched the reconstructed visible
orders, matched sets at each cut and limit flags. The halves confirmed
all 72 wide pools. Scores tied across eight in 189/216 searches
(58 wide, 59 early and 72 late). All 72 wide searches tied across
64. Neither half could reach 64. Within each project all intended
changes to word counts, pair flags and lengths were checked on the
actual analyzer outputs. No records escaped their windows or
reappeared after withdrawal.
The 12 private captures in collection index order have concatenated
SHA-256 `b20b61aff2d5acaec5db27ca831e5609f13437c5e5fcdc5ae8daa09953517fd2`.

| Wide searches | Calls | Structured reply bytes | Median ms | P95 ms |
| --- | ---: | ---: | ---: | ---: |
| First eight | 72 | 233,777 | 76.36 | 81.49 |
| All 64 including first page | 576 | 1,987,839 | 254.26 | 274.16 |

These times sum pages per search. The p95 uses the nearest rank.
All windows together returned 4,376,889 structured bytes. The two
halves are diagnostics only. None of these counts includes a model call.

### Reproduce the calculation without message text

[Inputs](scoring/inputs.csv) groups days with identical compact
statistics within a project and variant. Use the unmodified O rows
also for reversed writes. Split counts on spaces into project, topic
and each role in order. Read the pairs column as a **string** of bits
for project→topic, then topic→each role. Select the requested role
from the arm suffix. B requires the project and ignores both its
count and first pair bit when scoring. Each day belongs to one row.
Recompute the mean length and document frequencies after restricting
to the window and matching days. Use the formula above.

[Control searches](scoring/controls.csv) follow the [page ledger
format](CROWDED_SOURCES.md#how-to-recount), with the variant in place
of write order. [Focal ranks](scoring/ranks.csv) list one-based
positions and unrounded scores for days 31–40 in each wide search.
Compare each variant to O at fixed project and arm. A need is covered
when its last required position is within the cut. For D remove the
17 changed rows from the two ranked lists **after** scoring to compare
the relative order of unchanged notes. The ranking of those 61 notes
does not estimate the effect of deleting the other records.

A separate recount used the published counts and bit strings alone,
without the source texts or the original feature extractor. It matched
all 1,112 page sequences (896 earlier and 216 new), all 392 state rows
and all 720 focal scores and positions. These checks cover arithmetic
and order, not the semantic quality of the weak labels.
