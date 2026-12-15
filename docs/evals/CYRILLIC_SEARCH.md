# Does the index match Russian inflections?

15 December 2026 · Local storage and retrieval checks

The old full-text analyzer converted Cyrillic to Latin characters before
the Russian stemmer could process endings. In a real database through
migration 074, `датчик` missed `датчиков` in episode text, facts, fact keys
and community summaries. [Migration 075](../../crates/memory-mcp/migrations/075_cyrillic_stemming.surql)
runs the Russian stemmer first and rewrites existing index postings. See the
[operator procedure](../operations/CYRILLIC_FTS_UPGRADE.md), the SurrealDB
[analyzer](https://surrealdb.com/docs/reference/query-language/statements/define/analyzer)
and [rebuild](https://surrealdb.com/docs/reference/query-language/statements/rebuild)
references.

## Independent vocabulary checks

For each dictionary form, use the lemma as a one-word query. Count the
distinct other spellings of that lemma whose indexed token matches. The
final column allows the same optional second spelling as the query builder.
This tests token compatibility. It excludes ranking, authorization, page
limits and the decisions of an agent.

| Corpus | Other spellings | Through 074 | 075 analyzer | With query alternative |
|---|---:|---:|---:|---:|
| SynTagRus dev | 25,236 | 510 (2.02%) | 21,184 (83.94%) | 21,492 (85.16%) |
| GSD test | 3,417 | 110 (3.22%) | 2,952 (86.39%) | 2,992 (87.56%) |

### Collisions

Every distinct spelling can also be the query. For each ordered pair of
different spellings in one corpus, label the pair positive if it has the
same lemma. Count a hit if either query token matches the document token.
The query alternative is directional, so reversing a pair can change the
outcome. SynTagRus has 118,666 positive pairs and GSD has 9,340.

| Corpus | Configuration | Same lemma hits | Other lemma hits | Precision | Recall | F1 |
|---|---|---:|---:|---:|---:|---:|
| SynTagRus | Through 074 | 1,566 | 908 | 63.30% | 1.32% | 2.59% |
| SynTagRus | 075 analyzer | 96,250 | 34,668 | 73.52% | 81.11% | 77.13% |
| SynTagRus | 075 with query alternative | 96,691 | 34,856 | 73.50% | 81.48% | 77.29% |
| SynTagRus | Stem Russian twice | 101,098 | 72,586 | 58.21% | 85.20% | 69.16% |
| GSD | Through 074 | 240 | 64 | 78.95% | 2.57% | 4.98% |
| GSD | 075 analyzer | 7,980 | 1,716 | 82.30% | 85.44% | 83.84% |
| GSD | 075 with query alternative | 8,028 | 1,725 | 82.31% | 85.95% | 84.09% |
| GSD | Stem Russian twice | 8,258 | 3,436 | 70.62% | 88.42% | 78.52% |

Stemming twice conflated more unrelated forms, including `стол` and
`столовый`. A single pass can also strip part of a word such as `альбом`
while leaving `альбом` as the stem of `альбоме`. For one candidate word,
the query builder preserves the original and may additionally probe its
entire spelling as a stem. It checks the candidate with the existing
[Russian stemmer](https://snowballstem.org/algorithms/russian/stemmer.html)
and keeps other terms and code constraints. The second probe added 441
same-lemma hits and 188 different-lemma hits on SynTagRus, and 48 and 9
respectively on GSD. Stemming cannot resolve word sense. Different lemmas
can also express related concepts. Neither the hit counts nor the collision
rates are estimates of answer accuracy.

### Reproduction

Use the [SynTagRus](https://universaldependencies.org/treebanks/ru_syntagrus/index.html)
and [GSD](https://universaldependencies.org/treebanks/ru_gsd/index.html)
annotations from Universal Dependencies r2.17. The source files stay outside
the repository.

| File | SHA-256 |
|---|---|
| [ru_syntagrus-ud-dev.conllu](https://github.com/UniversalDependencies/UD_Russian-SynTagRus/blob/r2.17/ru_syntagrus-ud-dev.conllu) | `0bde121e58b7daebe7510d52b61154decadb6a42579cbd9abe66fb549fe6cc87` |
| [ru_gsd-ud-test.conllu](https://github.com/UniversalDependencies/UD_Russian-GSD/blob/r2.17/ru_gsd-ud-test.conllu) | `f26e022329162a1c6306f76644d06f770f1572501755421165387137fe63138d` |

1. Process each file separately. Use integer token IDs and UPOS in
   `ADJ NOUN PROPN VERB AUX ADV`. Lowercase both FORM and LEMMA. Keep pairs
   where both fully match `[а-яё]{3,}`. Add each lemma as its own spelling.
   Remove spellings assigned to multiple lemmas, then rows whose lemma
   dropped out. Give each spelling one vote. This yields 40,857 and 6,996
   spellings, with 44,041 distinct across the two inputs.
2. In an isolated embedded SurrealDB 4.1 engine, run `search::analyze` over
   each spelling with the filters of [026](../../crates/memory-mcp/migrations/026_cyrillic_fts_active.surql)
   and 075. For the double-stemming comparison only, repeat
   `snowball(russian)` immediately after its first occurrence in 075.
   Every retained spelling produced one token per configuration.
3. For the additional query probe, use the optional second operand emitted
   by [the fact query builder](../../crates/memory-mcp/src/knowledge/queries.rs)
   and analyze it with 075. Index document spellings once, using their
   original form. Count the union of matches for each query, excluding the
   query spelling itself. Divide same-lemma hits by all hits for precision
   and by the number of positive pairs for recall.

## Upgrade and restart

* The [storage tests](../../crates/memory-mcp/tests/fts_upgrade.rs) cover
  pre-existing postings, English folding, missing indexes, drift after
  ledger commit and an earlier interrupted migration. All four indexes
  changed from zero to one expected hit in the upgrade fixture on embedded
  storage and dedicated loopback SurrealDB 4.0.1 and 4.1.0.
* The [HTTP tests](../../crates/memory-mcp/tests/http_ready_schema_upgrade.rs)
  cover both an older tenant missing several migrations and a ready v3
  tenant already at registry version 47 with only 075 pending. Both found
  the pre-existing source on admission. The [registry test](../../crates/memory-mcp/tests/http_registry_storage.rs)
  verifies that long provisioning can persist renewal timestamps.
* A CPU-limited disposable 4.1.0 server with 12,000 synthetic episodes
  reproduced a client timeout at 30 seconds and a second submission of
  the script. With single submission and a maintenance deadline, startup
  took 215 seconds under deliberate throttling. The ledger kept one owner
  through 20 observed renewals. A concurrent startup was refused. The
  search found all 12,000 episodes after upgrade and restart, up from zero.
* A separate on-disk server with 4,000 episodes and a one-second script
  budget recorded one timed-out attempt. Normal restart refused admission.
  After the previous client exited and the database server was restarted,
  explicit maintenance recovery completed. All 4,000 episodes matched on
  both subsequent starts. These timings describe fault injection only.

### Checks through the stdio agent interface

On a seven-source disk fixture, the old server missed three Russian
lookups. Upgrade, restart and a fresh database all found the three sources
and agreed on all ten checks, including negative code matches and English
accent folding. Startup took 0.45 seconds for upgrade and 0.18 seconds for
restart on this fixture.

On a disposable copy of each [trial history](DOLPHINBENCH_RECALL_TRIAL.md),
read every accepted source by ID, following continuations. Compare text
and timestamp to the original input. Repeat after shutting down and
reopening the upgraded store. Check the original file inventories again.

| History | Sources | Matched on upgrade | Matched on restart |
|---|---:|---:|---:|
| Alex | 5,010 | 5,010 | 5,010 |
| Morgan | 3,399 | 3,399 | 3,399 |
| Riley | 5,128 | 5,128 | 5,128 |
| Total | 13,537 | 13,537 | 13,537 |

Replay the [300 history controls and 1,204 paragraph questions](RECALL_SEARCH_TRANSFER.md)
on independent copies before and after the storage changes. Each query
ran once per binary in alternating order. All 1,504 pairs agreed on the
first page. There were zero errors. Compare the ordered items, secondary
previews, coverage, limitations and window by digest. Also compare the
target rank, completeness, partial flag, cursor presence and serialized
byte count. Exclude opaque cursor values, timing and later pages. These
controls measure stability outside the Russian vocabulary test.

| Local executable | SHA-256 |
|---|---|
| Pre-upgrade | `c2bb85b98985f25aa71885af2d58eb2af763e0b6975edb558f1c8b85695deae9` |
| With 075 | `eb4d9fd4f20dc3adb166256ed9898938591a1830e9e135448541c1d5393683a2` |

On [independent questions](RECALL_TYDI_TRANSFER.md#results) the listed
passage reached the first five on 83 → 162 of 812 Russian questions.
Alternatives when the target was excluded rose from 17 to 59. English
first-five presence stayed at 175 of 440.

The [reverse spelling check](RECALL_RUSSIAN_FORMS.md) separates
dictionary matches from passage retrieval. The [Russian question
comparison](RECALL_RUSSIAN_QUESTIONS.md) distinguishes the effect of
recognizing inflected question words from the combined server changes.

The [paired agent trial](DOLPHINBENCH_RECALL_TRIAL.md) used the earlier
frozen build. No new task grade is attributable to this migration.

## Verification after the question changes

The [later executable](RECALL_RUSSIAN_QUESTIONS.md#frozen-builds-and-additional-historical-comparison)
`092aa025` also ran the four-index upgrade against isolated SurrealDB
4.0.1 and 4.1.0 servers. A second throttled 4.1.0 run with 12,000 episodes
took 234 seconds. One owner held the reservation through 22 observed
renewals. A second client could not start during the rebuild. The search
returned all 12,000 matches on completion and after restart. A separate
[ledger regression](../../crates/memory-mcp/src/storage/migrations/tests.rs)
reproduced a delayed contender reclaiming a script after completion. The
conditional write now leaves the completed record intact. With this fix the
4,000-episode timeout and operator recovery check passed again.

* On both remote versions, the old stdio server wrote the same 12 control
  observations and missed `датчиков` for `датчик`. The new server read all
  observations by ID and passed 12 searches after upgrade and again after
  restart on each version. The 48 checks cover exact code boundaries,
  inflection in both directions, near spellings, case questions, negation
  and English folding.
* The disk rehearsal used disposable copies of all three histories.
  The new binary returned 5,010 Alex, 5,128 Riley and 3,399 Morgan
  observations with exact IDs, timestamps and full text both after
  migration and after restart. All three original inventories matched.
* Compared with `8f95994c`, every one of the [1,504 paired openings](RECALL_SEARCH_TRANSFER.md#transfer)
  kept its result digest, target rank, completeness, partial flag and
  cursor presence. Both builds put 232 of 300 note targets and 484 of
  1,204 English passage targets in the first five. No request failed.
  The only recorded difference outside timing was 71 additional bytes
  on each of the 571 empty responses, consistent with the
  [new guidance](RECALL_QUERY_EVIDENCE.md#product-change-and-verification).
* Compared with `802353a7`, all 119 successful archived query openings
  returned the same structured fields including guidance. This comparison
  ignores opaque handle values and checks cursor presence. Each executable
  also passed the 60 positive and 132 negative controls.
* After a write and restart on a separate disk fixture, a read-only stdio
  client read `skill://memory-recall/SKILL.md`. Its 7,088 UTF-8 bytes
  matched the [embedded guide](../../skills/memory-recall/SKILL.md) at
  that revision. The example question retrieved the item with code `К-8`
  and excluded the one with `К-80`.

### Integration checks

The final production revision above passed 3,401 tests with
`test-fixtures` and one test thread. The standard run skipped 72 marked
tests. The four HTTP targets for crash recovery, ready tenants, registry
storage and maintenance passed 54 tests. All six skipped remote scenarios
in those targets passed separately on disposable servers. These counts
belong to different feature sets and must not be added together.

On each of 4.0.1 and 4.1.0, all nine [remote compatibility tests](../../crates/memory-mcp/tests/surrealdb_remote_compat.rs)
passed, including primary maintenance, HTTP registry and tenant upgrades,
and recovery of a missing vector index. The separate [remote re-embedding
test](../../crates/memory-mcp/src/service/reembed/tests.rs) verified that
catalog work excludes re-embedding and that a failed vector update can
resume. Each run used a fresh loopback server and throwaway databases.

The [isolated evaluator](ADDING_A_SUITE.md#run-locally) passed 143 tests
without default features. With `MEMORY_MCP_BINARY` pointing to the same
frozen executable, the lifecycle profile passed one trial and the scripted
agent profile passed two. Offline rescoring reproduced the outcomes,
counts, gates, budget verdicts and summaries for both profiles. No model
was called. Formatting and Clippy passed for the product, and Clippy
passed separately for the evaluator without default features.
