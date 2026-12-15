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
