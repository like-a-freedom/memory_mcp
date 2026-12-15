# Does the order of two Russian word forms change the match?

15 December 2026 · Follow-up to the [vocabulary study](CYRILLIC_SEARCH.md)

## Development diagnosis

A Russian noun can lose part of its root in the nominative while another
case retains the root. The query `альбом` can find `альбоме` with the
extra query spelling. In the reverse direction the initial implementation
missed the source. Three storage tests reproduced this independently for
observations, fact keys and community summaries. The earlier
[question study](RECALL_TYDI_TRANSFER.md) also recorded one lost strict
result with the same pattern. Its binaries and results stay frozen.

On the two development vocabularies, consider the case where the stem of
the query is itself eligible for the existing noun probe. Compare probing
this stem as another full-text operand to requiring the actual spelling
in the matching field as well. Count only incremental directed pairs. A
different lemma is a collision under this test even if meanings are related.

| Corpus | Extra same lemma, index only | Extra collisions | Extra same lemma, whole word | Extra collisions |
|---|---:|---:|---:|---:|
| SynTagRus | 374 | 1,240 | 337 | 152 |
| GSD | 47 | 28 | 45 | 9 |

These are simulations using the previously measured analyzer outputs
for spellings in the two vocabularies. Existing forward probes have
priority. The whole-word condition eliminates most new collisions. It
cannot disambiguate actual words shared by different senses.

## Validation protocol fixed before scoring

* Preserve the native lookup and the current forward probe. Check the
  reverse direction only for a single possible word. Require that word
  in the same field before the selection limit. Keep declared identity,
  numeric checks and historical ordering. A shared stem alone cannot
  justify another match.
* Use the [Russian PUD test file](https://github.com/UniversalDependencies/UD_Russian-PUD/blob/r2.17/ru_pud-ud-test.conllu)
  from [Universal Dependencies](https://universaldependencies.org/treebanks/ru_pud/index.html),
  SHA-256 `91a755eb4296451472cc9dd54fcb3b77e33d91378a50a2fd29360b8c94bc4c33`.
  Apply the [same vocabulary recipe](CYRILLIC_SEARCH.md#reproduction).
  Count every ordered pair of distinct spellings and check that all old
  matches survive, same-lemma hits increase and F1 improves. Check the
  actual predicates through a fresh database as well as controlled tests.
  Spelling overlap across treebanks is possible.
* Check all 1,190 Russian question IDs from
  [XQuAD](https://github.com/google-deepmind/xquad/blob/7d30520c717524000f0d9d2f9c10a069acd9d285/xquad.ru.json),
  SHA-256 `208d5b1aa154c52b1b5c5eda16281e455e8fd198cdb9af3f469f0d6037d973bf`.
  Use the 240 distinct paragraphs and questions with surrounding whitespace
  trimmed. Keep repeated questions with separate IDs. Follow the
  [paired first-page and exclusion method](RECALL_TYDI_TRANSFER.md#protocol-fixed-before-retrieval)
  on a new store with just these paragraphs. Compare `802353a7` with
  the frozen change. Record top-five gains and losses and all controls
  even if nothing changes. XQuAD translates a subset of SQuAD. Earlier
  checks used English SQuAD text, so topic overlap is possible.

Neither corpus supplies vocabulary, exceptions or rules to the server.
These checks do not evaluate a language model or a completed user task.

## Frozen executables

| Arm | Revision | SHA-256 |
|---|---|---|
| Before | `802353a7` | `61134cfe1bb3eff404127def5c8514d84fc9e15a09a18473c31b37fe7ca894c2` |
| After | `725c4246` | `2ce0cca4b887c12ea7b4ecd2f7bbce2b9e55359290ae8a5a72793aac90de3436` |

Both use migration 075. Each corpus has its own SurrealKV store. Each
server works on its own copy. The harness verifies the original file
inventory and the ID, timestamp and complete content of each stored item.
Both builds also passed all [192 controls](RECALL_SEARCH_TRANSFER.md#separate-controlled-checks)
for exact terms, partial evidence and missing sources.

## XQuAD results

All 240 paragraphs were stored, 125 on the first observation date and
115 on the second. Both copies passed readback. The [paired rows](recall-xquad-2026-12-15.csv)
use the question position in SHA-256 order, with `pre` and `post` fields
as in the [TyDi table](RECALL_TYDI_TRANSFER.md#reading-the-table).
All 4,760 calls completed. No excluded source appeared.

| Of 1,190 questions | Before | After |
|---|---:|---:|
| First | 319 | 319 |
| **First five** | **326** | **326** |
| Listed source in full | 264 | 264 |
| Listed source marked partial | 193 | 193 |
| Empty | 833 | 833 |
| Nonempty primary list without the target | 31 | 31 |
| Alternative returned with target excluded | 49 | 49 |
| Of these, partial matches only | 47 | 47 |

No question gained or lost a top-five hit. All recorded columns agreed
per question, including target rank, response size and control counts.
The source was in the first five on 27.4% of questions. These data show
no gain in passage coverage from the reverse spelling rule. They do not
identify which unrelated passages were returned or establish that a
question would be answered correctly.

## PUD results

Store one observation per retained spelling on the earlier build, ordered
by SHA-256 of lowercase UTF-8 bytes. The last digest byte assigns the
date, even for 1 January 2020 (4,781 observations) and odd for 2 January
(4,771), at midnight UTC. Both copies returned all 9,552 observations by
ID. Query each spelling in the same order with default detail and
`valid_at` set to midnight UTC on 3 January. Alternate the first server.
Check every returned ID and word, and follow any continuations.

All 19,104 lookups finished on one page, with at most 16 items and no
partial matches, previews or selection limits. Both servers found every
query's own spelling. Exclude these self matches. Of 91,231,152 ordered
pairs, 16,710 share a lemma. Precision divides same-lemma hits by all
returned pairs. Recall divides them by 16,710.

| Metric | Before | After |
|---|---:|---:|
| Same-lemma hits | 14,243 | 14,289 |
| Different-lemma hits | 3,744 | 3,770 |
| Precision | 79.185% | 79.124% |
| Recall | 85.236% | 85.512% |
| F1 | 82.099% | 82.194% |

No existing match disappeared. Each of 72 queries gained one spelling
that already matched in the opposite direction. Of these, 46 shared the
lemma and 26 were collisions. The gain in F1 is small, at 0.095 percentage
points. Of the 2,421 same-lemma pairs still missed, 2,406 lack a match in
either direction. Reversing an existing match cannot recover those.

In the [per-query counts](recall-pud-2026-12-15.csv), `number` is the
one-based hash position and `expected` counts other spellings sharing
the lemma. The `pre` and `post` fields count same-lemma hits (`tp`),
collisions (`fp`), self hits and pages. `lost` and `gained` include both
classes. An independent recount reconstructed the lemma groups from the
annotations and checked each exported field against the returned IDs.
