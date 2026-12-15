# Complete identifiers in recall

15 December 2026 · Follow-up after [the search reliability fixes](RECALL_SEARCH_RELIABILITY.md)

**The full identifier matters.** A maintenance record may place a code
inside a field, for example `type:(HX-4),ready`. Ordinary search could find
the source, but topic discovery overlooked the code and an overview
could show an earlier, unrelated passage. Another failure went in the
opposite direction. Treating every closing bracket as decoration let the
code `PP-6(5)` match the longer `PP-6(5)0`.

## Correctness controls

Use the public stdio interface on independent copies of each synthetic
store. Check returned source IDs, completion through the last cursor and
the excerpt at its reported offset. Exercise the
[agent contracts](../../crates/memory-mcp/tests/agent_contract/hints.rs)
and [indexed plans](../../crates/memory-mcp/tests/retrieval_query_projection.rs)
separately.

* For five identifiers, store nine valid contexts and twelve near misses
  each. Include signs, units, longer suffixes, mismatched endpoints and
  adjacent fields. The earlier discovery path missed 35 of the 45 valid
  instances. With the shared literal boundaries all 45 matched. Both
  versions of ordinary search found all 45. Neither mode admitted any
  of the 60 near misses. In a separate long record containing both
  `U-170` and `U-17`, the overview moved from the opening to offset 822,
  exposing the requested value.
* Test 18 input forms in each mode against ten stored spellings.
  Recognizing the same opening and closing punctuation on both sides
  recovered nine forms per mode. The other responses stayed the same.
* Vary 64 alphanumeric spellings across five topical requests each.
  Retaining brackets internal to the spelling removed the extra source
  in all five changed requests. The other 315 returned the same ordered
  sources and excerpts. All 64 single-code controls matched their
  expected sets after the fix.
* Repeat eight integration cases on an isolated SurrealDB 4.0.1 server.
  All passed, including a 3,959-byte request with 792 words and a
  4,016-byte request with 800 numbers.

## Reducing the work before scoring

An unbound topic needs two distinct words, or one word with a whole
alphanumeric code. For each bit of the term position, split the words
into two groups by that bit. Intersect their index matches and take the
union across bits. Every pair of different positions splits at least
once. All alternative codes occupy a single additional position, so
codes by themselves cannot satisfy the word requirement. A shared stem
can cross groups. The final analyzer check still counts distinct stems.

For each numeric spelling, select its longest run of ASCII digits.
Only consider its literal pattern on rows with that run. Require a
complete match, including signs, units and internal punctuation. Keep
the original eligibility and authorization checks, the 512-source
scoring pool and the 64-result limit. A required name or a separate
`query` retains its existing predicate.

In a [synthetic control](recall-code-cost-2026-12-15.csv), add ten
observations to 8,192 distractors. Alternate the order of the two debug
builds across eleven requests and three repetitions. Grouping codes
alongside words reduced median opening time from 444.3 to 69.4 ms
(p95 from 521.6 to 131.5 ms). All 33 response pairs agreed. The control
deliberately uses a very frequent topic. The public corpus below had
little benefit from the same optimization.

## Public duplicate search

Repeat the [Android protocol](RECALL_COMPOSITE_TERMS.md#independent-android-result)
with topical discovery, debug builds, interleaved arms and three shards.
Each series uses all 699 questions on both builds. Compare times within
a series. The machine was shared and the series ran at different times.

| Series | Change from A to B | Median ms A → B | p95 ms A → B | Different bodies | Different ID sets |
| --- | --- | ---: | ---: | ---: | ---: |
| `all` | v3.2.0 search to all changes above | 1,049.0 → 551.5 | 2,031.6 → 1,777.1 | 7 | 3 |
| `words` | Intersect word groups only | 890.0 → 464.6 | 1,600.4 → 1,488.7 | 0 | 0 |
| `codes` | Add the code group | 510.7 → 506.8 | 1,719.8 → 1,740.6 | 0 | 0 |

All six arms completed without errors. Each found a listed duplicate
first for 191 questions and in the first five for 286, with MRR@5
of .3265 and 66 empty pages. No question gained or lost a top-five hit.
In the full comparison the number of listed positions within five rose
from 334 to 335. Four pages changed order while retaining their ID sets.
The [paired rows](recall-literal-android-2026-12-15.csv) preserve the
question numbering and `mixed` count from the original protocol.
`different` compares normalized response bodies, `order` compares ordered
IDs including membership changes, and `membership` compares sets.
A rank of zero means absent. Times use the nearest rank for p95.

## Closed history checks

Replay [234 prior openings](recall-literal-openings-2026-12-15.csv)
with their original selectors, clocks and page details. Compare all
fields, replacing the snapshot and cursor tokens with their presence.
All 234 pairs agreed. For the 218 ordinary searches, median time went
from 90.9 to 92.3 ms and p95 stayed at 182.0 ms. For the 16 topical
searches the median went from 304.0 to 238.6 ms and p95 went from
561.4 to 425.1 ms. The latter sample is small.

All 120 complete candidate lists from the
[source coverage study](RECALL_SOURCE_COVERAGE.md) also matched
through the final cursor. These fixes improve behavior at literal
boundaries and reduce work on broad topics. They provide no evidence
of higher [task completion](DOLPHINBENCH_DISCOVERY.md#agent-results).

## A code counts once

An unbound topic such as `east EAST-BAY-17 invoice` needs corroboration.
A record that only mentions `EAST-BAY-17` used to qualify because the
same text supplied both the exact code and the stem of “east”. Repeat
the word outside the code and the record should qualify. A different
word such as “invoice” can also supply that evidence.

When an input word shares a stem with a matching code, reanalyze the
source with complete matching codes masked. Use the same boundaries as
the literal search. Masking substrings could split `NORTHA1` into an
apparent word when `A1` occurred elsewhere. Each masked match leaves
a separator on either side so that a second pass also handles adjacent
codes. This check decides whether a stem occurs outside the matching
spellings. Other text still uses the normal index analyzer. The
original text supplies term frequencies and source length.

Six regression scenarios exercise English and Russian, inflections,
two word fragments, overlapping codes, a longer spelling and four
adjacent repetitions. Twelve remote scenarios passed on a new isolated
SurrealDB 4.0.1 instance. The comparison with B of `all` above used
`c87ad23d08e512b0a6124247838c2d9aa26e0b07d0c7b8b9b08f13c570590a77`.
All 234 normalized responses and all 120 exhausted lists were identical.
All 699 Android questions also retained their normalized responses and
ordered IDs. The paired Android trace has SHA-256
`f0229412d3836ebfb43f7d353dea3f4cb5e983a0ed93961091b79e0a52b538e1`.
The [separate guidance change](RECALL_SEMANTIC_SELECTION.md#what-the-agent-can-do-next)
was applied after these comparisons.

### Required and resolved subjects

The first overlap check covered topics without a binding. When the
caller required a subject or supplied a declared alias, the search
still counted words inside an optional code. A marina record with
only `EAST-BAY-17` could qualify for `query: "marina"` and
`hints: "east EAST-BAY-17 invoice"`. Neither “east” nor “invoice”
occurred independently. [The same check](../../crates/memory-mcp/src/memory/episode_store/observations/hints.rs)
now applies to all three paths before ranking.

Compared `c6fcffc7` with `5ac81622` on four synthetic searches over
18 notes plus an alias declaration. The cases covered two languages,
repeated codes, attached fields and independent inflections. In each
of full and overview detail, the earlier build admitted nine unwanted
matches. The fix removed all nine while retaining the eight expected
matches. The two forms repeat the same cases. A separate SurrealDB
4.0.1 run passed the twelve prior controls and all four additional
ones. All 234 recorded opening responses matched after normalizing
opaque handles, as did the 120 lists through the last page. The change
addresses a correctness issue outside those searches.

The [next comparison](RECALL_QUERY_ORDER.md) checks whether removing
repeats and required terms before ranking could create word pairs
that never appeared together in the request.

## Reproduction pins

The `all` series compares the v3.2.0 search with the behavior
through `a377d557`. The two isolated changes correspond to the word
intersection in `b3a550a0` and the code intersection in `d89256a0`.
The independent word check is in `5b1cbd88`. These commits identify
the changes under test. The table pins local ARM64 debug executables
and private traces by SHA-256. The rows omit query text, content,
source identifiers and opaque tokens.

| Series | A | B | Paired trace |
| --- | --- | --- | --- |
| `all` | `fa7cb520788aad12689f723f5449671bf7140d8797acacbe825ddd6bc7bd20bc` | `403ee8c7292e25fd36b0e1c82858877069731af214c1e796c70cdddd107ced1f` | `ee93a1335eea6e0288a611de53344635a44a22cc43ffdbe24619039a3bce0bab` |
| `words` | `0f17de279c84ce5c163437cf172b8df0bc0127a5570564d040d0fa3784b2d7c5` | `7cd81f0643a8569d708960e16dc609fdbefe13bfac6626184e022d54ff2139cd` | `33deb55b7214406c440a28f94ff9309f4bd999e5536e958679d81d710c20ebaf` |
| `codes` | `8ecbc88762e45487a99d22b6f2a19e248357fa53f2d0fe6412749022d0f45f9c` | `4721f4ba1e1b8b938be13712066ee3874d381b5c7f117b7fae3cd4f515f798b8` | `4c90f79d0aab01c3590f7f26d5352f0208b930842f80b4bb591292724b485240` |
