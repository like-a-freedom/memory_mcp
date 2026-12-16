# How query order affects recall

15 December 2026 UTC · Offline replay after v3.2.0

**Keep word positions when scoring adjacent clues.** The request
`garden gate garden hose` contains the phrase `garden hose`. Removing
repeats first used to give a bonus to `gate hose` and overlook the
actual phrase. The correction fixes this ranking rule. The effect
on source coverage is mixed.

## Independent checks

The [topic ranker](../../crates/memory-mcp/src/memory/episode_store/observations/hints.rs)
now takes adjacent pairs in the original order of the index analyzer. A
digit-bearing token breaks a run. Keep pairs of different eligible words
and count each ordered pair once. Deduplication, ignoring a function word
or removing a required subject cannot bring distant words together. A
source can qualify without a phrase. The eligibility rules, permissions,
time filters, weights and retrieval limits stay fixed.

[Five regressions](../../crates/memory-mcp/tests/agent_contract/hints.rs)
cover repetition, Russian inflection, required words, numbers and repeated
pairs. Four failed on the earlier build. All five passed locally and in
a separate SurrealDB 4.0.1 instance alongside 16 earlier checks.

In a separate stdio exercise, each pair of sources had equal word counts
and term frequencies. Additional examples covered an English inflection,
a conjunction, a mixed code and an unchanged phrase. We ran nine cases
in both storage orders and both detail modes. The intended source
ranked first in 16 of 36 reads before the fix and all 36 afterwards.
These are variations of nine controls.

## Three frozen histories

Reuse the [same 60 tasks](DOLPHINBENCH_DISCOVERY.md#fresh-retrieval-results),
each with short clues and the verbatim request in `hints`. Read distinct
primary sources in overview order until the cursor ends, at most 64.
A fact counts when at least one linked source appears. A task counts
when every required fact has a source. The same record can support
several facts. These tasks have been inspected before.

| Input | Depth | Facts before → after / 138 | Gained | Lost | Tasks with all sources before → after / 60 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Short | 1 | 25 → 26 | 1 | 0 | 11 → 11 |
| Short | 5 | 67 → 69 | 4 | 2 | 26 → 26 |
| Short | 20 | 93 → 94 | 1 | 0 | 36 → 37 |
| Short | 64 | 114 → 115 | 2 | 1 | 47 → 48 |
| Verbatim | 1 | 42 → 40 | 0 | 2 | 14 → 13 |
| Verbatim | 5 | 64 → 66 | 3 | 1 | 23 → 22 |
| Verbatim | 20 | 84 → 84 | 0 | 0 | 33 → 33 |
| Verbatim | 64 | 90 → 90 | 0 | 0 | 35 → 35 |

The [paired ranks](recall-pairs-history-2026-12-15.csv) explain why
verbatim coverage at five increased while fewer tasks had all sources. In task
31, three links moved from sixth to fourth. The fourth fact still had
no listed source. In task 36 the only linked hit fell from fifth to
fourteenth. Its text matched two word pairs created by filtering the
query. Neither was adjacent in the original sequence. Both short-input
losses at five also matched a removed pair. The two forms each gained
three net links on Alex, broke even on Morgan and lost one on Riley.

Of 120 ordered lists, 48 changed. Membership changed in 26, all at the
selection limit. Every uncapped list kept its members. An item missing
from a bounded list can still exist in the store.

## Recorded agent requests

Repeat 234 earlier openings with their original clocks and options.
Normalize only the opaque snapshot and cursor tokens to their presence.
All 218 ordinary responses matched. Of the [16 topical openings](recall-pairs-openings-2026-12-15.csv),
three changed primary items on the first page. A fourth changed order on
a later page. Both builds needed 129 pages to exhaust these searches.

* Opening 121 came after the first checked action. One source for four
  facts moved from fourth to eighth. The full text remained on page one.
* Opening 206 preceded the first checked action. One source for two facts
  moved from ninth to eighth and became fully visible on page one.

Across openings, linked facts at five fell from 13 to 9, while first
page full reads rose from 14 to 16 of 31. Restricting to the 14 openings
before a checked action gives 9 to 11 full reads of 26. Count a fact
once per opening. Several openings can belong to the same task.
The [original grades](DOLPHINBENCH_DISCOVERY.md#agent-results) are
unchanged. No actor, judge or new model run was involved.

### What was new by the first action?

The two facts newly visible in opening 206 already had a complete source
in another response by the first checked action. Count a fact once per
assignment to avoid rewarding repeated evidence. Use the same 28 pairs
with checked actions, retain ordinary search openings and replace only
the topical openings with the responses from `fb576a33` at the recorded
cutoffs. Compare the union with both the original openings and all reads
before the action. All three counts agree in each arm.

| Arm | Facts with a complete source / 63 | Tasks with every fact covered / 28 |
| --- | ---: | ---: |
| Reference | 20 | 7 |
| Discovery | 30 | 12 |

The [one extra read comparison](RECALL_SEMANTIC_SELECTION.md#what-does-one-extra-read-buy)
addresses a different question. Keep all original evidence and add the
first eligible optional search, at standard detail. On `fb576a33` the
agent's own search words still reach 37 of 63 facts on the discovery
arm, with every fact covered on 15 tasks. These 21 extra reads are
hypothetical. Using the full user request at that same opportunity gave
31 facts, down from 34 before the word-order change, with 13 fully
covered tasks on both builds. Using the agent's words at all 27 eligible
openings gave the same totals as the first opportunity alone. None of
these counts predicts whether the agent would request or use the text.

## Android transfer check

Use the [Android corpus and ordering](RECALL_COMPOSITE_TERMS.md#unseen-questions)
with the existing 22,996 stored observations. Alternate the build that
runs first within each of three shards. Verify the source map, excerpts
at their offsets, store inventories and executable hashes. Count any
listed duplicate in the first overview page, retaining all 699 questions.

| Depth | Before | After | Gained | Lost |
| --- | ---: | ---: | ---: | ---: |
| 1 | 191 | 194 | 6 | 3 |
| 5 | 286 | 283 | 0 | 3 |
| 8 | 306 | 304 | 1 | 3 |

In the [question rows](recall-pairs-android-2026-12-15.csv), 119 pages
changed order and 88 changed membership. Each of the three losses at
five previously matched a pair absent from the query's actual sequence.
All 59 questions with a mixed letter and digit token kept the same
success status at five. Reciprocal rank through five moved from 0.3265
to 0.3275. Both builds returned 66 empty pages and zero errors. Median
response size was 4,901 bytes on both. Median time was 532.7 and 533.4 ms,
p95 was 1,879.9 and 1,878.4 ms. Concurrent local builds make these
timings descriptive only.

## Reading the evidence

Each row uses an ordinal. A zero in `before` or `after` means no hit
within the read limit. For history and opening rows, pipes separate
facts in the same order on both sides. `limited` marks the selection cap.
In opening rows, `changed` concerns the first response and `moved` concerns
the entire ordered list. `before_action` refers to the original trace.
In Android rows, `mixed` counts tokens containing a letter and an ASCII digit.

For every changed list, rerun the same analyzer over the request and
the union of the returned sources. `dropped` and `added` count distinct
ordered pairs removed from and added to the scoring rule. For each
fact, `lost_pairs_before` counts removed pairs in its first previously
linked source, and `new_pairs_after` counts added pairs in its first
newly ranked hit. Use zero when that source is absent. Leave these four
columns empty for unchanged lists. These diagnostics count matches.
They omit the weights. A source can move because other candidates lost
a bonus.

The rule and builds were fixed before this comparison. The earlier
[identifier checks](RECALL_LITERAL_BOUNDARIES.md#required-and-resolved-subjects)
establish equality of the earlier history lists through `5ac81622`.
The same 120 lists also matched the downloaded macOS ARM64 v3.2.0
binary. No terms, thresholds or prompts were selected from these results.

| Local inputs and traces | SHA-256 |
| --- | --- |
| Before, `5ac81622` | `826af8a92b1efbb601458c82f0986b996049e5c23ca9acf9103012fb8b390eff` |
| After, `fb576a33` | `899afb751bcc25c2bb32e28f99ba3be33b9aa5cba6fd494a850e03b42c4b7e1c` |
| Pre-scoring protocol | `71497b0c2266f67c1e98ef8c39fb6d6dcb7ab2e3ce24e2e3294ad299c2af4767` |
| Earlier history lists | `a5d3edda1ca7ba251ad732919ee2033195de0b7c5e2a99aa1a161cf1872aa436` |
| Later history lists | `7efb6909d73d6b553bfe412db738735295f84d44ba96a14a6b422494b9e8001f` |
| Paired Android trace | `8e1742a1e066d137c718aa3447db105031da7587ebbc51d5ea7633b4b68572cf` |
| Additional read protocol | `e202a8408ea251acc4bf9be5304b90fec923f336b8aa1de773fc13adbf9a8202` |
| Additional read trace | `b7c50c771f9f289930a9c8b3f27ce3216e42ab44fa0a88c152e896f946a6c74c` |
