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
