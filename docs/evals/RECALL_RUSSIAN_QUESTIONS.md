# Does recall recognize Russian questions across grammatical cases?

15 December 2026 · Validation protocol fixed before retrieval

## Hypothesis

A note can answer `Кому передали К-8?` without containing `кому`. The
same holds for `Какую смену назначили?` and `В каком цехе проверяют Р-3?`.
The original question handling recognized only some forms of the same
interrogative. Test the declension of existing Russian question words
and introductory location phrases. Keep names, codes, numbers, negation,
time windows and the requirement for a question mark. Preserve literal
declared names before interpreting the question. Do not infer the role
of a person or the direction of a relation from a lexical hit.

## Data and method

Use the complete validation split of
[SberQuAD](https://huggingface.co/datasets/kuznetsoffandrey/sberquad/tree/deb870ee29b280657470f2c3851e9b23899fdbc3/sberquad)
from the [Russian reading comprehension study](https://www.hse.ru/data/2025/12/26/201211494/978-3-030-58219-7_1.pdf).
The validation Parquet file has SHA-256
`6a2617d1212cb32e26e5a19f95a3e36a9c89fca8e60f6bcc9fe363ea78610d6f`.
Read only the decimal ID, question and context. Strip surrounding whitespace.
The 5,036 questions and 3,971 distinct paragraphs have no exact matches
in the Russian TyDi and XQuAD checks. Topics can still overlap.

Compare `aec5c690` (binary SHA-256
`b4a90985c73f7eee4784381f8670f1956971b90141ded70db68ddf0abd476e69`)
with a build frozen before the first question. Follow the
[paired first-page protocol](RECALL_TYDI_TRANSFER.md#protocol-fixed-before-retrieval)
on fresh copies of the same isolated store. Hash decimal IDs as UTF-8.
Use original questions, one attempt, no external model and no change to
the corpus, prompts or scorer. Keep failures in the denominator. Record
any rejected paragraph as unavailable for both builds.

## Measures

* Primary measure is presence of the listed paragraph in the first five
  primary items across all questions. Report gains and losses separately.
  Also count first rank, full text, partial matches, empty responses and
  nonempty primary lists without the target.
* Repeat each search on the same snapshot with only the opposite observation
  date allowed. Count results and partial-only results under this control.
  No excluded item or preview may appear.
* Require the controlled cases for declared subjects, numbers, negation
  and literal searches to pass. Report losses even if total coverage improves.
  Another relevant paragraph may exist, and a user may answer incorrectly
  even after seeing the listed source. These measures cannot establish
  agent task accuracy.

## Frozen builds and additional historical comparison

The new build is `092aa025`, SHA-256
`a399b2e57a07c0bb0d397f9b7edc85d303b43150011df403e6a93cc26c9ae8e3`.
Before any question was run, add the [earlier server](DOLPHINBENCH_RECALL_TRIAL.md#frozen-build)
`8f95994c` through migration 074 as a secondary comparison. The primary
pair above isolates the question change. The historical comparison
measures the combined change from the version used in the agent trial.

All three servers must open independent copies of one store written by
the oldest binary. This lets both newer builds upgrade the same postings
and retain the same source IDs. The initial ingestion check on 075 stored
all 3,971 paragraphs. Keep that store separate from scoring. Verify all IDs,
timestamps and texts on all three copies before asking questions. Use
A for `aec5c690`, B for `092aa025` and C for `8f95994c`. Repeat the order
ABC, BCA, CAB, CBA, ACB, BAC so the primary pair alternates as specified
and each build runs in each position. Keep all 5,036 assignments.

## Results

The original server stored all 3,971 distinct paragraphs, 1,975 on the
first date and 1,996 on the second. All three copies returned every ID
with its original timestamp and exact text. The 15,108 ordinary requests
and 15,108 exclusion requests completed without error. No excluded ID
appeared in a primary list or preview. Each executable wrote a new
synthetic fixture and passed all [192 separate controls](RECALL_SEARCH_TRANSFER.md#separate-controlled-checks),
including 24 strict matches, 36 labelled partial matches and 132
correctly empty responses.

**Recognizing inflected questions** put the listed paragraph in the first
five on 2,448 of 5,036 questions (48.6%), up from 1,964 (39.0%). This
primary comparison gained 485 results and lost one, a net increase of
9.61 percentage points. Both versions found the paragraph in 1,963 cases
and missed it in 2,587. The lost result was a partial match. Of the gains,
466 replaced an empty page, 18 replaced a page with other results and one
promoted a preview. Of the new hits, 336 had no partial-match flag.

**The combined change** from the server used in the earlier agent trial
raised first-five coverage from 26.6% to 48.6%, a factor of 1.82. This
comparison includes the analyzer, spelling probes, query processing and
intervening changes. It cannot isolate the effect of migration 075 alone.
Of the ten lost first-five results, five moved into previews, one moved
below fifth place on the primary page and four were absent from the whole
response. All ten count as losses.

| Of 5,036 questions | Through 074 | Before question change | Final | Gained / lost vs before | Gained / lost vs 074 |
|---|---:|---:|---:|---:|---:|
| First | 1,332 | 1,935 | 2,408 | 475 / 2 | 1,095 / 19 |
| **First five** | **1,342** | **1,964** | **2,448** | **485 / 1** | **1,116 / 10** |
| First five without a partial flag on the target | 883 | 1,494 | 1,830 | 336 / 0 | 953 / 6 |
| Primary page | 1,342 | 1,966 | 2,452 | 488 / 2 | 1,119 / 9 |
| Including previews | 1,342 | 1,975 | 2,461 | 488 / 2 | 1,123 / 4 |
| Full listed text | 1,258 | 1,846 | 2,309 | 465 / 2 | 1,057 / 6 |
| Listed item marked partial | 459 | 471 | 621 | 152 / 2 | 292 / 130 |
| Empty | 3,604 | 2,773 | 2,225 | 4 / 552 | 0 / 1,379 |
| Nonempty primary list without the target | 90 | 297 | 359 | 83 / 21 | 297 / 28 |
| Alternative when the target is excluded | 130 | 665 | 944 | 293 / 14 | 815 / 1 |
| Of these, partial matches only | 111 | 584 | 848 | 280 / 16 | 740 / 3 |

Gains and losses refer to membership in each row. An additional empty
response is a cost. A partial match concerns which search conditions the
item met. A full text concerns how much of the item was returned. One
item can have both properties.

### Cost of returning more alternatives

When the target was available, the share of nonempty primary lists
containing it was 93.7% (1,342/1,432), 86.9% (1,966/2,263) and 87.2%
(2,452/2,811) in chronological order. In the final build this was
1,833/1,893 (96.8%) for lists with at least one strict match and 619/918
(67.4%) for lists marked `partial_matches_only`. The latter accounted
for 299 of 359 nonempty lists missing the target.

With the target excluded, the proportion of requests returning an
alternative grew from 2.6% through 074 to 13.2% before the question
change and 18.7% after it. Of 944 final responses with alternatives,
848 had only partial matches. Another paragraph can be useful. These
controls cannot tell whether a different source answers the question.
The [recall guide](../../skills/memory-recall/SKILL.md) calls for checking
the evidence before using a partial match.

The average structured size of ordinary responses grew from 888 to 1,429
to 1,723 UTF-8 bytes. The final maximum was 32,674 bytes. Local median
call times were 60, 64 and 67 ms, with 95th percentiles of 93, 103 and
112 ms. These include client decoding on a shared development machine
and a changing share of empty pages. They do not predict production latency.

### Sensitivity to repeated paragraphs

This additional check gives every paragraph the same weight. There
were 5,036 distinct questions, but 887 paragraphs had two to six
questions each. Average first-five indicators within each paragraph
and then across paragraphs. The rates are 26.23%, 38.69% and 48.41%.

Alternatively, choose exactly one question per paragraph and keep that
choice fixed across versions. For each paragraph take the minimum and
maximum paired difference in first-five indicators across its questions,
then sum each bound. Every possible selection gains between 318 and 469
net hits out of 3,971 from the question change and between 734 and 1,045
from the combined change. These ranges describe this finite set. They
are not confidence intervals or predictions for another task.

### Audit trail

The [per-question table](recall-sberquad-2026-12-15.csv) uses the one-based
position in the SHA-256 order of decimal IDs and the [TyDi column definitions](RECALL_TYDI_TRANSFER.md#reading-the-table).
The prefixes `old`, `base` and `new` identify `8f95994c`, `aec5c690` and
`092aa025`. A separate pass verified all 40 columns against the call
records, reproduced the gains and losses and checked the identity, text
and paragraph of each question against the frozen input. No answer text
or model output was scored. This is a retrieval check, separate from the
[agent trial](DOLPHINBENCH_RECALL_TRIAL.md#results).
