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
