# Finding earlier records when a request contains several values

15 December 2026 · Local transfer protocol fixed before retrieval

An identifier may already be in the history while a proposed amount
is new. A shared prefix is weaker evidence than a complete identifier.
Keep every required value in `query` binding. A discovery lead cannot
establish that a condition was met. [Almasian, Bruseva and Gertz](https://arxiv.org/abs/2407.10283)
study quantity-aware retrieval. Our scope is narrower. Test spelling
and ranking, without inferring comparison operators or converting units.

## Controls

Use synthetic observations for nearby identifiers, signs, units, dates,
unseen values, duplicate terms, a required subject, visibility and
negation. Preserve the ordinary `query` result and cursor contracts. Check
English and Russian. Never use a specific corpus or a test answer to
choose a rule. The [closed paired trial](DOLPHINBENCH_DISCOVERY.md)
and earlier retrieval studies are now development evidence. No new grades
or paid inference are part of this test.

## Independent transfer

Use the [BEIR release of FiQA-2018](https://github.com/beir-cellar/beir/wiki/Datasets-available),
[archive](https://public.ukp.informatik.tu-darmstadt.de/thakur/BEIR/datasets/fiqa.zip)
MD5 `17918ed23cd04fb15047f73e6c3bd9d9`, SHA-256
`32c7df99ed21252fdfb2cf3f5673502a8d245ee0c44c4a133570d92ce2b3ad02`.
Use all 648 test queries verbatim. Form a local store of 5,000 documents
including all test positives, filling the remainder in ascending SHA-256
order of the UTF-8 document ID. Index the text field only, in the same
hash order. Use `tool_observation` with a common observation date of
2020-01-01 UTC. Preserve rejections in the denominator. Verify every
accepted source by ID. Test positives determine the sampled collection
and evaluation only. Never pass relevance labels or external IDs into
the server. This reduced pool is unsuitable for BEIR leaderboard claims.

Freeze the candidate executable before running test queries. Use private
copies of the same store. Order questions by SHA-256 of their UTF-8 ID,
rotate the order of the three calls per question and use `overview`
at 2020-01-02 UTC. Compare `query` and `hints` on `65cde6e6`, SHA-256
`87a8f906716a0b4e1ed66a6eb220570b94900b67148f1b2ce1fef7c8194fb39d`,
with the new `hints`. No expansion or continuation. Count an error,
rejected target or empty response as a miss if no listed source is
delivered. Report these separately. A source hit does not measure
whether the answer is correct.

Primary measure is the number of questions with at least one listed
document in the first five primary items. Report paired gains and losses,
rank one, reciprocal rank through five, empty calls, median and p95
latency and median returned bytes. Break out requests with zero, one,
or several whitespace-delimited tokens containing an ASCII digit. Compare
the full set first. Retain null and negative results. Do not iterate on
the test set.

## Frozen build

The candidate is `c93e906a`, default debug profile, locked dependencies,
SHA-256 `d852cdcc14537dccfa452af0bd919dcee8fe6f93f9f6cf46dcad274f79c6b658`.
The shared store accepted 4,994 documents. All six rejections reported
`invalid_content`. The two servers must each read back all stored text
before receiving any test question.

## Engineering controls

The previous discovery method could treat the two words inside a single
code as two independent clues. In a three-record test it returned the
requested code, a longer code and a sentence with the components apart.
The new method returned only the requested code. A second check put the
matching identifier first even with a new amount. The same principle
separates two instruments observed on the same day. Required values still
use the original literal predicate. A lead cannot confirm an amount.

All 192 strict probes passed on both the original reference `092aa025`
and the new build. All 106 discovery checks passed on the new build.
The embedded guide and temporal reference matched the installed texts.
On 128 local observations a stress input of 800 numeric tokens in
4,012 bytes took 92 ms with `65cde6e6`, 730 ms with a discarded
per-value regular expression prototype and 95 ms after normalizing
each source once. These single debug measurements test for a gross
slowdown. They do not estimate production tail latency.

## Earlier searches replayed

The [closed trial's original modes](DOLPHINBENCH_DISCOVERY.md#offline-follow-up)
give unchanged source coverage. Preserve search text, detail, window,
partial settings and both recorded cutoffs. The 104 ordinary openings
reproduced the same items, previews, offsets, limitations, window and
cursor presence. Five of 16 discovery openings changed. All first-page
fact sets remained identical by attempt, including before the first
checked action. Advice and opaque handles are outside this comparison.

On the 28 comparable discovery attempts, forcing every search into
`hints` put 32/63 facts within the first pages before action, down
from 39/63 in the equivalent diagnostic on `65cde6e6`. The seven
lost facts shared two requests. One complete identifier was absent from
the linked text, which shared two alphabetic components. The other
mapped to ten exact matches. Its linked source went from fifth to tenth
when the single keyword kept revision order. The original `query`
still returned it. Keeping the original results and adding a discovery
read on empty or partial-only ordinary searches reached 38/63 facts.

Repeat the [earlier 60 retrieval tasks](DOLPHINBENCH_DISCOVERY.md#fresh-retrieval-results)
with their frozen words, date and overview, through exhaustion.
[Ranks](dolphinbench-literal-replay-2026-12-15.csv) are one-based per
task–fact pair, delimited by `|`, with zero for absent. Ordered ID
lists changed on 18 short and 27 verbatim searches. The old column uses
`ecaf6bc0`. Both versions used `hints`.

| Input | First / 138 | First five / 138 | Gains / losses at five | All facts in five / 60 | First twenty / 138 | Through exhaustion / 138 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Short | 25 → 23 | 67 → 66 | 1 / 2 | 26 → 26 | 93 → 89 | 114 → 110 |
| Verbatim | 40 → 42 | 65 → 64 | 1 / 2 | 23 → 23 | 82 → 84 | 95 → 90 |

This is a loss in source reachability on known data. Cleaner identifier
matching does not establish a general gain in recall. Neither these
replays nor the transfer experiment estimates new agent grades.
