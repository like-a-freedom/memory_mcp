# DolphinBench long-history retrieval check

2026-12-15 · Local MCP diagnostic on the [pinned release](DOLPHINBENCH_RELEASE.json). This measures retrieval of an annotated source. It does not measure whether an agent used it correctly. MCP replay uses no model. Offline comparisons use local embeddings. No judge, submission or official score.

## Scope

Compare default debug builds of `2504d6d1` and `2945081c`. Both have strict and partial lexical search. The latter narrows candidates with indexed topic and descriptor matches, checks coverage before source lookups, and breaks coverage ties using the opening 16 words and note length. Queries with more than eight descriptors still use the topic scan.

The [72 fixed probes and paired observations](dolphinbench-retrieval-2026-12-15.csv) were collected after the change. These queries are now public development cases. Use a fresh sample for the next independent evaluation.

## Correction to the first run

The first run at `a84d11aa` omitted `valid_at`. Query search defaulted to the host clock on 2026-12-15. All 17 cases with future targets missed even though direct ID reads returned those records. The target IDs alone could not establish search visibility. Setting the narrative date recovered nine top-five hits on each build. The other eight still missed. The results and CSV below replace that run. No server time policy changed.

## Procedure

1. Use the [local setup](DOLPHINBENCH_P0.md) and verify the release before loading it. Read the ordered facts from each pinned `registry/personas/<persona>/facts.yaml`. For Morgan, exclude all facts sharing any source session with the earlier panel (IDs 1 through 323 in steps of 14, plus 322). This leaves 290 Morgan, 299 Alex and 423 Riley facts.
2. With Python 3.13.18, restart `random.Random(20261215)` for each persona, sample 24 facts without replacement and sort by numeric ID. Write one English keyword query per fact from its statement before observing results. The CSV case key combines persona and fact ID. No queries were changed after inspecting results.
3. Use separate embedded stores with regex extraction. Send raw user messages in release order through `remember` in batches of 32 with their narrative dates and user-statement origin. Map accepted public IDs to session IDs. Reuse the earlier frozen Morgan store. Alex and Riley were ingested with the baseline build. The histories contain 3,399 of 3,400 Morgan messages, 5,010 of 5,011 Alex messages and all 5,128 Riley messages. Content validation rejected Morgan 000828 and Alex 002858. All 71 distinct persona/session targets were present.
4. Open independent inventory-checked [read-only clones](../../crates/eval-harness/participants/dolphinbench/checkpoint.py) of each store. Shuffle the sorted case IDs with seeds 20261215 and 20261216. Alternate version order by original case index, reversing it in round two. Measure the first stdio MCP response to `recall` with `query` and `valid_at` set to midnight UTC on the shared test anchor (Morgan 2026-09-14, Alex and Riley 2028-01-01). Verify that first-page IDs repeat in order within each build. In round two follow cursors until five distinct IDs or exhaustion. Ignore repeated chunks of the same source.
5. Score the first occurrence of any annotated source within those five IDs. A blank rank is a miss. The empty flag separately identifies an empty first page. Count each case once for quality. Pool both rounds for latency in milliseconds, using the median and nearest-rank p95. Exclude startup and cursor calls. Local runs overlapped with other local work, so timings describe this workload only.

## Results

Each pair lists the baseline followed by the candidate.

| Persona | Queries | Rank 1 | Ranks 1–5 | Empty | Median ms | P95 ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Morgan | 24 | 8 → 9 | 16 → 16 | 2 → 2 | 71 → 69 | 1,015 → 154 |
| Alex | 24 | 6 → 7 | 14 → 15 | 1 → 1 | 84 → 80 | 1,127 → 348 |
| Riley | 24 | 5 → 6 | 16 → 16 | 0 → 0 | 90 → 86 | 1,461 → 258 |
| All | 72 | 19 → 22 | 46 → 47 | 3 → 3 | 79 → 77 | 1,135 → 268 |

The candidate was faster in 111 of 144 paired calls. First-response p95 fell for all three personas. The evidence for a quality gain is weaker. Only three queries crossed the top-five boundary. Alex 24 and 62 gained a hit. Alex 183 dropped from rank 3 to 6. The query about a November family dinner favored earlier planning messages over the later account of the event. The query did not explicitly distinguish planning from completion. Prefer testing that distinction on new paired queries before changing the tie-breaker.

Four sources reached rank 1 and one fell from rank 1 to 2 (Morgan 157). Neither build found anything for Morgan 38, Morgan 335 or Alex 299. Of the candidate's 25 top-five misses, 22 returned other sources. A nonempty answer alone is a poor proxy for a hit. A different source can also contain relevant evidence, and one annotated source does not establish that every requested detail was recovered.

## Replay quality on an existing checkpoint

The [replay command](../../crates/eval-harness/participants/dolphinbench/retrieval.py) verifies the upstream pin, requires one test date per persona, checks that the history fits the anchor and checks every returned page's clock. Only the initial query carries the anchor. It rejects missing targets, MCP errors and incomplete traversals. It reproduced all 72 candidate ranks and empty flags.

Use a trusted private directory per persona containing `store/db`, `mapping.json` (public ID to six-digit session ID) and `freeze.json` (`stored` count and `files` from the checkpoint inventory). Keep these together outside Git. The map is trusted input. Use the local setup variables and set `STORE` to that directory.

The current command checks every returned primary fragment and preview
against the raw message in the pinned release at its Unicode scalar offset.
It rejects a changed snapshot or clock during paging and expansion, an
unexpected date filter and a binary whose SHA-256 changes during replay.
The [graded panel report](DOLPHINBENCH_LOCAL.md#replay-search-on-recorded-queries)
uses the same evidence checks. Keep the map with its original checkpoint.
Identical text in different sessions cannot establish an ID by itself.

```sh
"$PY" -I -B "$P/retrieval.py" --binary "$MEMORY_MCP_BINARY" \
  --panel docs/evals/dolphinbench-retrieval-2026-12-15.csv \
  --persona alex --store "$STORE"
```

## Why the candidate missed

The [case ledger](dolphinbench-search-variants-2026-12-15.csv) traces the original 34 misses through the time correction and the following offline experiments. The earlier and corrected runs use the same search binary. Of 17 future cases, 9 were recovered and 8 still missed. All 17 other misses persisted.

| First barrier after clock correction | Cases | Evidence |
| --- | ---: | --- |
| Strict results suppress partial results | 9 | The source passed descriptive coverage, but other records matched all terms. |
| Ranking | 9 | Eight targets appeared at ranks 6–11 and Alex 247 at rank 29. |
| Descriptor coverage | 5 | The topic matched, but too few distinct descriptors matched. |
| Required topic | 2 | The first query term was missing from the source. |

Replayed the candidate to 20 distinct IDs or exhaustion and continued Alex 247 to the target. For each persona, analyzed the stored session texts and queries with the migrated SurrealDB `memory_fts` analyzer. For the unbound descriptive probes, reproduced descriptor normalization using `preprocess_search_query` and required at least two distinct descriptor stems and at least half the set. Used strict matches whenever available. On all 72 queries, every observed top-20 ID belonged to the reconstructed set and its size capped at 20 matched the observed count. The first barrier is a diagnostic inference from these sets. Reducing the 25 missed queries to their first three whitespace-separated words recovered only three in the first five.

## Offline search experiments

The following experiments use the same 72 queries and the accepted messages within each persona. Only the MCP row uses the product search end to end. These comparisons do not measure production latency, authorization, cursor stability or agent task success. Gains and losses count cases crossing the rank-five boundary relative to MCP.

| Method | Rank 1 | Ranks 1–5 | Gains | Losses |
| --- | ---: | ---: | ---: | ---: |
| MCP at narrative time | 22 | 47 | — | — |
| BM25 on eligible records | 31 | 51 | 6 | 2 |
| BM25 on all records | 30 | 55 | 13 | 5 |
| Multilingual E5 small | 19 | 38 | 12 | 21 |
| MCP + E5 rank fusion | 27 | 54 | 12 | 5 |
| BM25 + E5 rank fusion | 23 | 50 | 16 | 13 |

- BM25 used unique full-query stems, session token counts including punctuation, k1 = 1.2, b = 0.75 and IDF = ln(1 + (N − df + 0.5)/(df + 0.5)). Statistics cover all accepted sessions for the persona in both variants. The broad variant permits any overlapping stem, including a match without the requested subject. Neither variant is a drop-in replacement for snapshot-aware scoring.
- Local `intfloat/multilingual-e5-small` revision `614241f622f53c4eeff9890bdc4f31cfecc418b3`, Transformers 5.27.0, PyTorch 2.15.0 on MPS. One vector per query and per message with the standard `query: ` and `passage: ` prefixes, right truncation at 512 tokens, masked mean pooling, L2 normalization and cosine similarity. No provider requests.
- Reciprocal rank fusion sums 1/(60 + one-based rank) from the first 20 results of each input. A missing input contributes zero. Break score ties by ascending session ID.
- CSV fields `previous` and `mcp` give original top-five and corrected source ranks. `future` indicates all targets postdated the original query clock. `cause` is the corrected classification. `eligible` counts reconstructed candidates. `retry` records top-five results for shortened misses only. `rerank`, `bm25`, `dense`, `fusion` and `bm_dense` give the first target rank for each variant. Blank means outside the evaluated list or no retry.

## Initial engineering decision

First test a stable relevance tie-breaker within the existing eligible set. BM25 reranking recovered six of nine ranking misses, but displaced two existing hits. Corpus-wide statistics can change when later records arrive. Preserve pinned ordering, direct evidence priority, subject bindings and policy checks. Next test an explicitly bounded second search when strict hits omit requested details. Mixing partial results into a successful strict response would change the current contract. Keep dense retrieval experimental until a fresh panel shows gains over lexical alternatives with acceptable losses. Include unrelated subjects, future records and planning versus completed events in that panel.

## Follow-up on ranking and partial recall

2026-12-15 · [Fixed queries and top-five source ranks](dolphinbench-ranking-2026-12-15.csv). The 72 development cases are labeled `sample`. For `fresh`, exclude every fact sharing a target session with those cases or the earlier Morgan panel. This leaves 236 Morgan, 246 Alex and 340 Riley facts. Restart Python 3.13.18 `random.Random(20261216)` per persona and sample 12 in registry order without replacement. Sort by ID and write keyword queries from statements before inspecting results. All targets exist in the same frozen histories. The sources are held out, but topics and personas can overlap. Both panels are now development data.

| Method | Development rank 1 / 72 | Development top 5 / 72 | Fresh rank 1 / 36 | Fresh top 5 / 36 |
| --- | ---: | ---: | ---: | ---: |
| Default | 22 | 47 | 11 | 17 |
| Local frequency ranking | 31 | 51 | 8 | 15 |
| Local ranking with retry | 31 | 56 | 8 | 17 |
| Default with retry | 22 | 52 | 11 | 19 |
| E5 alone | — | — | 5 | 15 |
| Default + E5 fusion | — | — | 10 | 19 |

- `default` uses the ordering from `2945081c`. With the flag omitted, `064b35e0` returned the same ordered top-five source IDs on every case.
- `local` uses the experimental strict ranking from `3e3b46bf`. It sums tf / (tf + 0.3 + 0.009 × document length) over distinct query stems on eligible short descriptive queries. It gained five development hits and lost Riley 273. On fresh queries it lost Alex 219 and 287 from rank 3 and gained none. We reverted it in `064b35e0`.
- `expanded` and `local_retry` apply the same rule to the default and experimental orderings respectively. After exhausting a result with one to four distinct sources, repeat the query once with its snapshot and `include_partial: true`. No gold labels enter this decision. Keep the original prefix. Zero-hit queries already have automatic fallback where eligible. The `retry` flag and `added` count describe the default ordering. Of 37 development retries, 29 added sources and five found a target. Of 22 fresh retries, 19 added sources and two found a target (Morgan 142 and 291). All existing hits retained their ranks. This many extra calls warrants keeping refinement optional. The diagnostic does not measure whether an agent recognizes when to retry.
- `dense` and `fusion` repeat the offline E5 and reciprocal rank fusion procedures above on fresh cases only, using the first 20 distinct default MCP sources before any retry. Fusion gained Morgan 271, Morgan 291 and Riley 356 but displaced Alex 287. It matched the retry total with fewer first-place hits. Keep E5 offline. Blank rank fields indicate no top-five hit or an unevaluated method.

### Replay the final MCP behavior

Use the pinned Python environment and one private checkpoint per persona from the procedure above. Run once without the last flag for the default and once with it for the expanded result. Repeat for Alex and Riley with their own stores. The adapter verifies the release, inventory, target mapping, narrative clock and retry prefix. It returns per-case ranks and hashes without source text.

```sh
python crates/eval-harness/participants/dolphinbench/retrieval.py \
  --binary target/debug/memory_mcp --store "$MORGAN_CHECKPOINT" \
  --panel docs/evals/dolphinbench-ranking-2026-12-15.csv \
  --persona morgan --retry-partial
```

The fresh panel is small and both retry gains came from one persona. A subsequent evaluation should separately test unrelated subjects, future records and planned versus completed events. These random samples do not establish precision on those controls.

## First response on long records

2026-12-15 · [Per-query source visibility and payload sizes](dolphinbench-first-page-2026-12-15.csv).

Use all 108 existing probes as development data. On the [raw read-only
checkpoints](DOLPHINBENCH_LOCAL.md), replay each query once at its narrative
date and inspect only the first response. No retry or cursor is allowed in
this measurement. A returned source ID can represent a fragment. It does
not prove that the target statement appeared in that fragment.

| First response | Target from the 64 top-five hits visible | Target anywhere in the page, of 108 | Has cursor | Cursor continues the same source | Mean UTF-8 bytes |
| --- | ---: | ---: | ---: | ---: | ---: |
| Standard | 52 | 58 | 49 | 22 | 4,012 |
| Full | 63 | 76 | 20 | 4 | 8,302 |

A long source can occupy the first response and prevent later hits from
appearing until the reader continues. Full detail raised first-page visibility
at about twice the mean payload size. Keep standard as the server default.
Use full when the additional evidence is worth the context. The payload
measurement serializes structured content as compact UTF-8 JSON. It excludes
the MCP envelope and any additional encoding by the client.

```sh
for persona in alex morgan riley
do
  for detail in standard full
  do
    "$PY" -I -B "$P/retrieval.py" --store "$D/raw-2/$persona" \
      --binary "$MEMORY_MCP_BINARY" --persona "$persona" \
      --panel docs/evals/dolphinbench-ranking-2026-12-15.csv \
      --first-page "$detail" > "$D/$persona-$detail.json"
  done
done
```

For builds from `746a01f0` onward, add `overview` to the detail loop to
reproduce the [navigation comparison](DOLPHINBENCH_DIAGNOSIS.md).
An overview hit may expose only the source ID and a prefix.

The same trials on debug builds of `4671e9a6` and `4a5a2101` agreed on
first-page target rank, source count and cursor presence. Separate complete
top-five reads on both builds reproduced all 108 target ranks and empty
indicators for the default and expanded variants. Those totals were 64 and
71 respectively. This compares target positions, not every non-target ID.

## Numeric search regression control

The [paired trial replay](DOLPHINBENCH_RESULTS.md) exposed false matches
on numeric fragments. The search change in `f9bddfeb` requires complete
numeric spellings before limiting either alias or canonical matches.
Replay of the 57 recorded agent queries preserved the original clock
cutoffs and raised first-page source coverage from 33 to 37 of 61 facts.
This is a retrieval measurement on fixed queries. The task scores predate
the change.

On the existing 108 probes the updated build matched `bbcb3314` on all
432 comparisons. Default and expanded searches reproduced the target
ranks and empty flags. Standard and full first pages reproduced the target
positions, source counts, cursor presence and same-source continuation.
Byte sizes and non-target identities were outside the comparison. None of
these 108 queries contains a digit. The control checks unaffected searches.
The [storage tests](../../crates/memory-mcp/tests/agent_storage.rs) exercise
numeric signs, ranges, fractions, identifiers and limits on synthetic notes.

## Query passages and local rank fusion · 15 December 2026

The [earlier overview analysis](DOLPHINBENCH_DIAGNOSIS.md) used prefixes.
Here the server at `16445d83` selected passages near matching terms.
Its local debug SHA-256 was
`38d87d5d8bdaee84611feb9d12549644f67b4f4f5d364c749b3c78c9399a4b4c`.
This experiment did not invoke an actor or a judge.

Use the 57 successful recorded openings on the three frozen histories,
preserving both cutoffs and all search options except detail. Separately
use the 108 nonnumeric control queries at their persona anchors. Request
`overview` once per query. Check every ID against the accepted mapping and
each excerpt against its original message at the returned Unicode scalar
offset. The 369 and 953 returned positions all passed. Four control pages
moved nine positions to a second page under the byte limit. Following the
cursor recovered each of those positions. First-page coverage remained
41 of 61 task-fact references and 77 of 108 control queries.

### Reading a source

For each returned position, count distinct case-folded Unicode word tokens
(Python `re.findall(r"\w+", text.casefold())`) shared with the query.
Compare the same message's first 300 scalars with the returned passage.
The counts include repeated sources across queries. The listed-source
subset uses annotations only after the responses are fixed.

| Panel | Positions | Nonzero offsets | Shared tokens, prefix → excerpt | Shared tokens on listed sources |
| --- | ---: | ---: | ---: | ---: |
| Historical openings | 369 | 236 | 702 → 1,060 | 104 → 120 of 190 |
| Control probes | 953 | 483 | 2,250 → 2,849 | 278 → 321 of 420 |

This is a lexical alignment check. It cannot establish that the answer,
an exception or a correction fits the excerpt. Full verification remains
necessary. The compound literal change reduced empty historical openings
from 18 to 17 without increasing the count of represented facts.

### Reordering the same sources

Use the pinned local [E5 model](../../evals/models/multilingual-e5-small.json)
with the prefix, pooling and normalization procedure above. Encode the
returned excerpt instead of the full session. Within each query rank
passages by descending cosine similarity. Preserve server order for ties.
Compute reciprocal rank fusion with constant 60 over every returned
candidate, separately within strict and partial groups. Keep strict
matches first. No additional source enters the candidate pool.

| Panel | First place, server → fusion | Top three | Top five | Top-five gains / losses |
| --- | ---: | ---: | ---: | ---: |
| 57 historical openings | 10 → 12 | 15 → 15 | 19 → 16 | 0 / 3 |
| 108 controls | 33 → 35 | 56 → 57 | 64 → 63 | 2 / 3 |

Each count is the number of openings with at least one annotated source
in range. Multiple queries can concern the same task. The first-place
gains came with top-five losses on both panels. Keep server ranking
unchanged. This comparison only tests reranking already visible excerpts.

The [ordinal data](dolphinbench-passage-orders-2026-12-15.jsonl) omit
text, IDs and raw vectors. Each row gives the strict group length,
descending preference scores (higher is better) in original order and
one-based target positions joined after ranking. Two local embedding
runs produced identical measured ranks. Reproduce the rank comparison
using only the Python standard library from the repository root.

```sh
python3 -I -B crates/eval-harness/participants/dolphinbench/passage_ranking.py \
  < docs/evals/dolphinbench-passage-orders-2026-12-15.jsonl
```

Blank ranks mean there was no listed target in the returned pool.
The original private histories are required to regenerate the embeddings.

## Searching the whole history · 15 December 2026

This separate development check asks whether a missing source can enter the
first five positions. Start from the first `overview` response of
`7997e0f3` on 57 recorded searches and 108 existing single-target
controls. Use each search's original cutoffs and options. The recorded
searches have no explicit window. Count a listed fact once per task if
any of its annotated sources appears in the first five on any opening for
that task. This counts 57 distinct task–fact pairs on tasks with reads,
plus four unreachable pairs on tasks without reads, for 61 total.
The counts differ from the per-opening reranking experiment above.

Independently embed all 13,537 accepted messages in their original
persona stores using the [pinned E5 model](../../evals/models/multilingual-e5-small.json).
Use the query and passage prefixes, up to 512 tokens, attention-masked mean
pooling, L2 normalization and descending dot product with stable ties.
Filter out observations later than the query's valid time. The frozen
stores contain only the accepted raw observations. This local calculation
does not implement general permissions, transaction-time changes or
withdrawals. It cannot serve requests.

| Method | Historical / 61 | Gained / lost | Controls / 108 | Gained / lost |
| --- | ---: | ---: | ---: | ---: |
| First overview | 36 | — | 64 | — |
| Supplement full matches with `include_partial` | 36 | 0 / 0 | 71 | 7 / 0 |
| Append a shorter lexical query | 39 | 3 / 0 | 66 | 2 / 0 |
| Both lexical follow-ups | 39 | 3 / 0 | 73 | 9 / 0 |
| Replace with E5 | 33 | 3 / 6 | 53 | 17 / 28 |
| E5 with numeric constraints | 32 | 3 / 7 | 53 | 17 / 28 |
| E5 with leading term and numeric constraints | 34 | 4 / 6 | 55 | 19 / 28 |
| Append that filtered E5 result | 40 | 4 / 0 | 74 | 10 / 0 |

* Follow-ups only fill unoccupied places. A second lexical search keeps
  the first term and all digit-bearing terms, reusing the snapshot.
  It requires an alphanumeric subject, optionally hyphenated, and a
  shorter query. Skip the partial retry on empty or already expanded
  searches. For both follow-ups, add the shorter query after the retry.
* The numeric check requires every digit-bearing word as a case-insensitive
  whole literal after trimming surrounding prose punctuation. The leading
  term check also requires the first whitespace-delimited term. Skip
  shortening and leading-term expansion on detected quotations or
  negation. Appending preserves first occurrences and original order.
* On the 57 historical searches, 100 of 285 unfiltered E5 positions
  lacked a required numeric literal and 83 lacked the literal leading term.
  These sets may overlap. The leading term is a diagnostic proxy and
  absence alone cannot disprove relevance.

Keep the production ranking and constraints. Appending candidates cannot
displace an existing top-five result by construction. It can introduce
unrelated material, conceal a missing condition and consume another read.
Even the guarded E5 extension added only one more historical fact and one
more control than the two lexical follow-ups. Shortening a query may
remove required words. These experiments establish neither precision nor
action success. The submitted queries, labels and scores stay out of the
production selector.

The [ordinal data](dolphinbench-expansion-2026-12-15.jsonl) omit raw
messages, queries, source IDs and embeddings. Each row gives the task or
control, within-persona index, capped first-page size `n`, counts of
numeric and leading-term misses and first ranks per reference. Null
means absent from the first five. Recount from the repository root.

```python
import json
with open("docs/evals/dolphinbench-expansion-2026-12-15.jsonl") as stream:
    rows = list(map(json.loads, stream))
for controls in (False, True):
    panel = [r for r in rows if r["control"] == controls]
    def hits(method):
        return {(r["case"], j) for r in panel
                for j, rank in enumerate(r[method]) if rank is not None}
    base = hits("first")
    print("controls", controls, len(panel), sum(r["unsafe"] for r in panel),
          sum(r["loses_topic"] for r in panel))
    for method in ("first", "expanded", "lexical", "two_stage",
                   "dense", "numeric", "anchor", "append"):
        found = hits(method)
        print(method, len(found), len(found - base), len(base - found))
```

### Frozen server check

Replay the same 165 overview openings with `02d311b1`. All 165 retain
their first five IDs in order. Relative to `7997e0f3`, one historical
opening and one control each fit one fewer source beyond position 60 on
the first page. The response budget includes the new guidance. Across
the historical openings the number of sources on the first pages fell
from 368 to 367 and across the controls from 953 to 952. The number of
distinct targets on those pages stayed at 41 and 77 respectively, with
no gains or losses. These are counts of source IDs. A preview can omit
the evidence needed to answer a question.
