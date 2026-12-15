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
