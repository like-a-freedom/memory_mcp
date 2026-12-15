# Does the excerpt show the relevant part of a long record?

15 December 2026 UTC · Passage visibility, separate from document retrieval

A source can qualify through inflected words even if the spelling in
the query never occurs. The previous `overview` showed the start of
that source, including when every matching word was near the end. In
a record about a pump, the query “датчик насос” can retrieve a note whose
only relevant phrase uses “датчиков насосов”.

**Keep exact matches as anchors.** For a long source with no matching
spelling, compare lowercase Russian and English word forms using one
Snowball pass per alphabetic word. Keep the existing preference for
required terms and the same window. Skip the fallback for exact matches,
numbers on their own and ID reads. If neither pass locates a term, show
the prefix. Offsets refer to the unmodified source in Unicode scalars.

This only changes the excerpt inside a selected source. The test for
scattered matches, selection, scoring and continuation rules keep their
previous inputs. The [agent guidance](../../skills/memory-recall/SKILL.md)
and [CLI guidance](../../skills/memory-cli/SKILL.md) explain how to
open a complete source at the same cutoffs.

## Reproducing the defect

Use isolated stores containing 16 long observations. Ask once with
`query` and once with `hints` for each one. Match the exact intended
sentence and verify the excerpt against the source at its reported
offset. Keep missing sources in the denominator. This deliberately
stresses late text and cannot estimate how often the defect occurs.

| Outcome / 32 | Prior | Word forms everywhere | Only without exact matches |
| --- | ---: | ---: | ---: |
| Intended passage visible | 12 | 30 | 26 |
| Source present, passage outside excerpt | 18 | 0 | 4 |
| Source absent | 2 | 2 | 2 |

The four remaining misplaced excerpts already have a surface match
in an earlier paragraph. Both absent results concern a separate
indexing limitation. The analyzer shortens “клапана” to `klapa` and
“клапанов” to `klapan`. Changing where an excerpt starts cannot
recover a source that did not qualify.

The broad variant can hide exact subject evidence. In a separate
[contract check](../../crates/memory-mcp/tests/agent_contract.rs), the
first paragraph says a station is closed. A later paragraph describes
inspections at other stations. The combined search requires “station”
and uses “inspection crew” as clues. Treating every inflection as equal
moves the excerpt to the other stations. The fallback keeps the exact
subject in view.

On 234 recorded openings the broad version changed 15 main excerpts
and one additional preview in four responses. The fallback changed
four excerpts in one response. All identities, ordering and other
fields agreed, normalizing snapshot and cursor tokens to their presence.
Replaying these requests does not change any [agent grades](DOLPHINBENCH_DISCOVERY.md#agent-results).

## Can the reader see an annotated answer?

Use the earlier [TyDi QA](RECALL_TYDI_TRANSFER.md) store and the
[Russian XQuAD](RECALL_RUSSIAN_FORMS.md#validation-protocol-fixed-before-scoring)
store. These collections were used previously for source retrieval.
Keep the same hash order, all questions, stored text and cutoffs.
Each query opens one `overview` page with the original question,
in ordinary and topical mode separately. Alternate build order on
successive questions. Check both responses against the original text
and require identical primary IDs in order. Never use titles, source
labels or answer text to select the passage.

Compare the broad change on TyDi first. After inspecting its results,
freeze the narrower fallback and run all four comparisons on both
collections before scoring. The fallback has a new XQuAD comparison
and a repeated TyDi comparison. Both modes use the same questions.
A hit requires the labeled passage in the first five and an entire
annotated answer span in its returned excerpt. This is a measure of
text exposure, independent of whether the answer is understood.

### Offset audit

The first scoring attempt stopped before comparison when one annotated
start did not match the supplied string. Of 2,130 TyDi annotations,
1,705 matched at the supplied scalar offset. For 411 more, exactly one
literal occurrence identified the span. For the other 14, never choose
between multiple occurrences. Count that annotation only if every
possible occurrence fits the excerpt. A question counts once if any
of its annotations meets this condition. Preserve all questions and
correct for whitespace stripped before storage. On XQuAD the exact-offset check agreed with the primary counts.

### Results

| Collection | Mode | Questions | Source in five | Prior span | New span | Gains / losses |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| TyDi, broad variant | Query | 1,252 | 361 | 282 | 277 | 3 / 8 |
| TyDi, broad variant | Hints | 1,252 | 860 | 671 | 669 | 17 / 19 |
| TyDi, fallback | Query | 1,252 | 361 | 282 | 281 | 0 / 1 |
| TyDi, fallback | Hints | 1,252 | 860 | 671 | 669 | 0 / 2 |
| XQuAD, fallback | Query | 1,190 | 408 | 328 | 329 | 1 / 0 |
| XQuAD, fallback | Hints | 1,190 | 1,056 | 818 | 820 | 2 / 0 |

The fallback did not improve the combined count of answer spans.
Two distinct TyDi questions lost a visible answer and two XQuAD
questions gained one. One question in each group changed in both
modes. Every gain or loss concerned a long Russian source. The benefit in
the controlled records is the ability to show an inflected search
term that would otherwise be absent from the preview. Neither finding
establishes higher task completion.

On TyDi, accepting any possible annotation location gives 283 to 282
for the fallback with `query` and 674 to 672 with `hints`. Using only
the original verified offsets gives 243 to 242 and 546 to 545. The
direction of the change in this sample survives both checks.

### Reproduction data

The rows for [TyDi, broad](recall-passage-tydi-broad-2026-12-15.csv),
[TyDi, fallback](recall-passage-tydi-2026-12-15.csv) and
[XQuAD, fallback](recall-passage-xquad-2026-12-15.csv) use the
corresponding question order, starting at one. `rank` is the primary
position of the labeled source, zero for absent. `moved` counts all
changed primary excerpt positions on that page. `long` marks a
labeled source longer than 300 scalars. `span`, `possible` and `exact`
cover the conservative, any-location and original-offset measures,
respectively, for the labeled source anywhere on the page. Limit
`rank` to 1–5 for the main measure. Times are wall-clock milliseconds
on a shared development machine.

The [234 earlier openings](recall-passage-openings-2026-12-15.csv)
retain the ordering in the [guidance comparison](RECALL_SEMANTIC_SELECTION.md#what-the-agent-can-do-next).
`main_changed` and `extra_changed` count excerpts moved by the fallback.
The original search implementation corresponds to `cf5e36fd`.
The fallback code is in `1029fed1`. Its final public description
was updated after freezing the executable. The broad variant was
discarded. All programs used the same locked dependencies. The table
lists SHA-256 digests of the local test executables.

| Local executable | SHA-256 |
| --- | --- |
| Original | `45bda398c0a37b13659d317486e6948f4bd997d75703a6ce3224a718f39e133b` |
| Broad, discarded | `c2ca489994278f253352d2b51e11fdc909ac0c81e62029a8f7783f7e6ffcff2e` |
| Fallback | `bea8481c05878247bd079b387aa232b77b5a0d39839d306380f6e2e04886cca0` |
