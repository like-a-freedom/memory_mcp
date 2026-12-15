# Can recall find the source of a question in Russian?

15 December 2026 · Independent retrieval check after migration 075

## Protocol fixed before retrieval

Use the [TyDi QA Gold Passage validation set](https://github.com/google-research-datasets/tydiqa)
from [this dataset revision](https://huggingface.co/datasets/google-research-datasets/tydiqa/tree/da78f23f9119363459acbaf46bf89426ff26c259/secondary_task).
The [authors](https://aclanthology.org/2020.tacl-1.30/) describe native
questions written independently of the answer text. This study asks which
passage a memory system returns. It has no answer generator or judge and
does not compute a TyDi QA score.

* Pin `secondary_task/validation-00000-of-00001.parquet`, SHA-256
  `38760fbfc8fa4d0765026d56cfbb65a39231ad8cf5afef40f9c962a26bd3f94d`.
  Use every row with an ID starting with `russian-` (812) or `english-`
  (440). Read only ID, question and context. Exclude titles and answers.
  Keep the original question intact. Each distinct context is one source.
* Use one mixed-language store. Sort the distinct contexts by SHA-256
  of UTF-8 bytes. Assign them to two observation dates by parity of the
  last digest byte, even on January 1 and odd on January 2, 2020, at
  midnight UTC. Ingest as tool observations in batches of 16 on the older
  build. Require every source to round-trip by ID with exact time and
  content on both builds. Work on independent copies of that same store.
* Compare the frozen [trial candidate](DOLPHINBENCH_RECALL_TRIAL.md#frozen-build)
  `8f95994c` through migration 074 with `802353a7` through 075. Executable
  hashes are `c2bb85b98985f25aa71885af2d58eb2af763e0b6975edb558f1c8b85695deae9`
  and `61134cfe1bb3eff404127def5c8514d84fc9e15a09a18473c31b37fe7ca894c2`.
  This measures the complete change, including the query alternative and
  intervening optimizations. No tuning on this set.
* Order queries by SHA-256 of their original ID. Alternate which server
  runs first. Give each server the same user question and `valid_at` on
  January 3, 2020 at midnight UTC. Use default detail, the first response
  only and no query rewrites by the client. Include errors in denominators
  and report them separately. Only the scorer uses the question–passage
  association.
* **Primary measure** is the number of Russian questions with the listed
  source among the first five primary items. Record paired gains and losses,
  first position, primary page, full passage, presence including previews,
  empty responses and nonempty pages without the listed passage. Report
  English separately. The languages have different topics and distractors.
* **Exclusion control** repeats each query on the same snapshot with an
  explicit observation window for the opposite date. Check all returned
  IDs and previews against the allowed half. Record how often some other
  passage is returned. The excluded source must never appear. The dates are
  synthetic. Another passage could still supply useful evidence, so these
  results measure how often search returns alternatives when the indexed
  target is absent. They cannot establish semantic precision.

The original validation file, source text and prompts remain outside this
repository. No output of this study can change an earlier trial grade.

## Results

The [paired table](recall-tydi-transfer-2026-12-15.csv) contains all 1,252
questions. Both stores returned all 1,207 distinct passages by ID with
matching timestamps and text. The two date groups held 613 and 594
passages. All 5,008 first-page requests completed. No excluded passage,
including any preview, escaped the observation window.

| Russian, 812 questions | Through 074 | With 075 | Gained | Lost |
|---|---:|---:|---:|---:|
| First | 81 | 158 | 78 | 1 |
| **First five** | **83** | **162** | **80** | **1** |
| Primary page | 83 | 162 | 80 | 1 |
| Including previews | 83 | 162 | 80 | 1 |
| Full listed passage | 76 | 149 | 74 | 1 |
| Empty | 703 | 600 | 1 | 104 |
| Nonempty primary page without the target | 26 | 50 | 28 | 4 |
| Any result with the target excluded | 17 | 59 | 42 | 0 |

First-five coverage increased from 10.2% to 20.0%, or 1.95 times the
original rate. Both builds found the target in 82 cases and both missed
it in 649. Of nonempty primary pages, 83/109 (76.1%) and 162/212 (76.4%)
respectively contained the target. On exclusion controls, 16 of 17 and
53 of 59 nonempty responses contained only partial matches. The rate of
returning an alternative rose from 2.1% to 7.3%. Evaluate this cost when
using partial leads. None of these figures measures correctness of an
answer generated from a page.

| English, 440 questions | Through 074 | With 075 |
|---|---:|---:|
| First | 165 | 165 |
| First five and primary page | 175 | 175 |
| Including previews | 177 | 177 |
| Full listed passage | 163 | 163 |
| Empty | 238 | 238 |
| Nonempty primary page without the target | 27 | 27 |
| Any result with the target excluded | 46 | 46 |

All English questions retained their recorded ranks and control counts.
Empty responses grew with the change in guidance. Neither language uses
a second attempt, a generated summary or a model decision.

### Reading the table

`number` is one-based in the merged question order. `pre` and `post`
identify builds. `n` counts primary items, blank `rank` indicates an absent
target, and `full`, `preview` and `partial` describe the listed passage.
`only` marks a selection containing only partial matches. `cursor` records
presence. `size` counts compact UTF-8 bytes of the structured response.
`control` records any returned item or preview on the restricted query.
`control_items` counts primary items, and `control_partial` indicates a
selection of only partial matches on that query. The two error flags count
failed calls. A separate recount checked every exported field against
the local measurements and reproduced the paired totals.

### Post-run diagnosis

The sole lost hit was a strict first result. In one noun pair the old
transliteration and English stemmer happened to produce equal tokens. The
new analyzer preserved the noun in an oblique form but shortened its
dictionary form. The query alternative in this build works in the other
direction. Preserve these results as recorded. Investigate morphology on
independent text and use fresh data for any later comparison.
