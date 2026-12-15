# Does one whole model code count as one clue?

15 December 2026 · Independent transfer protocol

An unbound topical search for a device, its model and a new problem
may concern a note mentioning just the device and model. Splitting
one code into independent words can admit nearby devices. Ignoring
the whole code for admission can hide an exact match.

## Controls before transfer

Require at least one independent word. Test whether a whole spelling
containing both a letter and an ASCII digit can supply one more clue
in an unbound topic. A sign, quantity or calendar date containing no
letters cannot supply that clue. Spelling is case insensitive. Do not
let a prefix, a split spelling or repeated codes qualify. Preserve
required terms, negation, quotes, the temporal view, dependency checks
and continuation. Mark every topical result as partial. These checks
use synthetic English and Russian notes. Do not change the actor,
grader, earlier results or the [FiQA experiment](RECALL_LITERAL_EVIDENCE.md).

## Unseen questions

Use the Android partition of [CQADupStack in BEIR](https://huggingface.co/datasets/BeIR/cqadupstack)
from the [public archive](https://public.ukp.informatik.tu-darmstadt.de/thakur/BEIR/datasets/cqadupstack.zip).
The Android files occupy the end of the archive. The downloaded range
5245814219–5343728039 inclusive has SHA-256
`3df221de31aaee817cff659f9b814fd87fbd5a3c313882f18d58acc134372404`.
Verify member CRCs and the following SHA-256 digests.

| Member under `cqadupstack/android/` | SHA-256 |
| --- | --- |
| `corpus.jsonl` | `aa1bad1bd193e374da8bf30299487d24059c7555a2d437f33e15b7e071cbae95` |
| `qrels/test.tsv` | `8965c2259e76144f857a36b197f2dedf073e838c5196e6720990ba10251e322b` |

Use all 22,998 documents in ascending SHA-256 order of UTF-8 document ID.
Join the nonempty title and body with one newline. Store each document
as one tool observation at 2020-01-01 UTC. No corpus IDs or labels in
content. Keep rejections and verify every accepted source by ID. Use
the same immutable store in private copies. Preserve all 699 test queries
including those with unavailable positives. Use the verbatim text field
in ascending SHA-256 order of their UTF-8 IDs. The 1,696 distinct listed
documents enter scoring only. Use no other Android queries.

Freeze the candidate before reading the questions. On each question
rotate the order of three calls by its zero-based position. Use ordinary
`query` on `65cde6e6`, then `hints` on `c93e906a`, then candidate
`hints`. Use `overview` at 2020-01-02 UTC, one opening only. The
[earlier study](RECALL_LITERAL_EVIDENCE.md) pins the first two binaries.
All programs run locally without model inference.

Primary comparison is candidate against `c93e906a` on the count of
questions with any listed document in the first five primary items.
Report paired gains and losses, first rank, reciprocal rank through five,
empty results, errors, median bytes and median and p95 latency. Retain
empty and failed searches as misses. Break out queries containing any
whitespace-delimited token with an ASCII digit and a Unicode letter.
Report how often the first pages actually change. Keep negative outcomes
and do not tune against these questions. A duplicate question link measures
source retrieval only. It cannot establish that an agent solved a task.

## Frozen build

The candidate is `b005fb4d`, default debug profile with locked
dependencies, SHA-256
`07611009f8413f8a7ac824d028b0e5beb4e6cfbfa4306c3fb7daa0f2fe2b7203`.
The original corpus and relevance file checksums passed before freezing.
Use the same debug profile for all measurements.

## Engineering controls

The local controls use five unrelated English and Russian topics, each
with a complete code, a longer spelling, the components separated, the
code alone in unrelated prose and a plain amount or date. Each topic
has twelve searches including exact lookups, repeated codes, negation,
quotes, a required binding and a new value. Compare exact sets of
returned source IDs across 60 searches.

| Version | Wrong sets | Extra sources | Missing sources |
| --- | ---: | ---: | ---: |
| First discovery build `ecaf6bc0` | 22 | 32 | 8 |
| Whole literal scoring `c93e906a` | 20 | 0 | 20 |
| Whole code with a topic word `b005fb4d` | 0 | 0 | 0 |

Each of the 192 ordinary lookup controls passed on the candidate and on
`092aa025`. The candidate also passed 106 discovery controls. These are
targeted correctness checks, unsuitable for estimating general quality.

## Replay of previously opened searches

The [paired ranks](dolphinbench-composite-replay-2026-12-15.csv) isolate
the change from `c93e906a` to `b005fb4d` in the
[previous retrieval sample](DOLPHINBENCH_DISCOVERY.md#fresh-retrieval-results).
Keep both forms, dates, source mappings, snapshots within each traversal
and overview settings. Ranks are one-based, one per required fact in
order, separated by `|`. Zero means no listed source reached the selection.

| Input | Changed lists / 60 | First / 138 | First five / 138 | Gains / losses at five | First eight / 138 | First twenty / 138 | Through exhaustion / 138 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Short | 9 | 23 → 25 | 66 → 67 | 2 / 1 | 70 → 74 | 89 → 93 | 110 → 114 |
| Verbatim | 0 | 42 → 42 | 64 → 64 | 0 / 0 | 75 → 75 | 84 → 84 | 90 → 90 |

For short searches, the first five contained sources for every fact in
26 of 60 tasks on both builds. At eight the count went from 28 to 30,
and through exhaustion from 45 to 47. Relative to the first discovery
build this restores the original short-search coverage at five and at
full depth. Verbatim queries still lose one hit at five and five at full
depth relative to that build. Hash of the candidate's private ordered
trace, SHA-256 `a5d3edda1ca7ba251ad732919ee2033195de0b7c5e2a99aa1a161cf1872aa436`.

The closed agent comparison used its own searches. Replaying all
120 successful text openings at their recorded settings gave the same
change flags, byte counts and fact coverage as the
[literal build](RECALL_LITERAL_EVIDENCE.md#earlier-searches-replayed).
All 104 ordinary openings and 11 of 16 discovery openings reproduced the
earlier issued result comparison. Five discovery openings differed from
the issued result. These replays cannot change a task grade.

## Independent Android result

Both discovery builds failed on **430 of 699** questions. On the primary
comparison, letting a code corroborate one word changed six first pages,
all in the 59-question mixed subset. It gained zero and lost zero at five.
The candidate lost 118 and gained 28 against ordinary search. Count errors
as misses, even when comparing a successful response with an error.

| Frozen build | First | First five | MRR@5 | Empty | Errors | Median bytes | Median / p95 ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `query` · `65cde6e6` | 144 | 180 | .2268 | 260 | 0 | 844 | 115.3 / 3,184.7 |
| `hints` · `c93e906a` | 61 | 90 | .1037 | 66 | 430 | 4,743 | 715.3 / 5,113.1 |
| `candidate` · `b005fb4d` | 61 | 90 | .1037 | 66 | 430 | 4,744 | 713.1 / 5,496.1 |

| Subset | Ordinary, first / five | Literal, first / five | Candidate, first / five | Discovery errors per build |
| --- | ---: | ---: | ---: | ---: |
| Mixed (59) | 12 / 12 | 7 / 10 | 7 / 10 | 37 |
| Remaining (640) | 132 / 168 | 54 / 80 | 54 / 80 | 393 |

The [2,097 calls](recall-composite-android-2026-12-15.csv) include two
measures of coverage. `rank` is the first one-based listed position
among primary items, or zero when absent. `listed5` counts listed items
in the first five. Reciprocal rank contributes zero after position five
and on misses. `mixed` counts qualifying tokens. `changed` on a candidate
row compares its ordered primary IDs to the literal build. Empty counts,
median bytes and wall times use successful calls only, including empty
responses. Use compact UTF-8 structured responses for byte counts and
nearest rank for p95. The large difference between success counts makes
the latency columns unsuitable for speed comparisons.

The store accepted 22,996 of 22,998 texts. Both rejections were
`invalid_content`. Neither was a listed target. Each build read back
all 22,996 sources before searching. No question was discarded.
SHA-256 of the test ID to verbatim text map using the pinned upstream
`harness.runner.digest` was
`9f2b9acef883e0e6417d474d86d48db327f9605955ba54b2a927e9d4b08cca01`.
The private result trace had SHA-256
`afc0d0fd83bd0acd3610617157754a651214ed2253f76d076112ed7376dc427c`.
The public rows contain no source texts or question strings.

[Diagnostic replays](RECALL_SEARCH_RELIABILITY.md) investigate the
failures after this comparison closed. They use these same questions
and cannot serve as new independent trials.
