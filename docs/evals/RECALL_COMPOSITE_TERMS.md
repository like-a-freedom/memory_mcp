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
