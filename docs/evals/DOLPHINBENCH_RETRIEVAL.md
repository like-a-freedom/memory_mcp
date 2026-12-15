# DolphinBench long-history retrieval check

2026-12-15 · Local MCP diagnostic on the [pinned release](DOLPHINBENCH_RELEASE.json). This measures retrieval of an annotated source. It does not measure whether an agent used it correctly. No model, embeddings, judge, submission or official score.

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

```sh
"$PY" -I -B "$P/retrieval.py" --binary "$MEMORY_MCP_BINARY" \
  --panel docs/evals/dolphinbench-retrieval-2026-12-15.csv \
  --persona alex --store "$STORE"
```
