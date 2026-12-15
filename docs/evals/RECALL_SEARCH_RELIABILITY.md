# Reliable search over long and frequent observations

15 December 2026 · Corrective replays after the [Android transfer test](RECALL_COMPOSITE_TERMS.md#independent-android-result)

**The original topical searches failed on 430 of 699 questions.**
On the local v3.2.0 build all 699 completed. Of the 286 questions with
a listed source in the first five, 196 came from recovering failures.
The other 90 were already hits. The 269 previously successful responses
retained their ordered primary source IDs. This is a recovery result on
known questions. It leaves the original transfer result in place.

## Failure analysis

1. **Long sources.** A diagnostic adapter exposed the underlying storage
   error on six of eight sampled requests. Building every adjacent token
   pair with `array::windows` exceeded the 1 MiB function output limit.
   A synthetic long prefix followed by two short endings reproduced the
   failure without any benchmark text. `9480100b` checks the next token
   by offset. An adjacent match still outranks separated words.
2. **Authorization and scoring.** A broad match could scan the source
   catalog repeatedly. The query also computed term frequencies and
   adjacency on rows outside the final scoring pool. `866ce0cc` resolves
   eligible sources by indexed key, binds the revision IDs before the
   ledger check and defers those two features to the bounded pool.
   Visibility and dependency checks precede selection. The scoring pool
   remains limited to 512 qualifying sources.
3. **Ordinary search.** The same storage engine could lose its indexed
   plan when analyzer variables lived inside a nested selection. A local
   debug probe over 8,192 synthetic observations took 16,317 ms for one
   broad case, with 4,096 matching sources. Moving those declarations
   outside the selection returned the same 65 rows in 819 ms.
   `98ff9eae` does this for focused and partial text searches. Plan
   regressions exercise the real database in
   [retrieval_query_projection.rs](../../crates/memory-mcp/tests/retrieval_query_projection.rs).
   The single probe illustrates the cause. It cannot estimate a general
   speedup.

None of the changes reads a dataset identifier, a relevance label or
the caller's task. No evaluator, prompt or model changed. The replays
used local stdio processes, isolated copies of the original store, the
same clock cutoff and the same 699 verbatim questions as the frozen test.
No new model calls were made.

## Error recovery

The [replay rows](recall-android-reliability-2026-12-15.csv) use the
[original counters](RECALL_COMPOSITE_TERMS.md#independent-android-result).
Each row identifies the original question by its one-based order.
Failures contribute zero to all hit counts and MRR. Wall times and
median bytes use successful responses. These are local observations
on one machine. Parallelism, background work and the set of successes
differ across runs.

| Debug build and CSV arm | First | First five | MRR@5 | Empty | Errors | Median / p95 ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `9482a513` · `first` | 61 | 90 | .1037 | 66 | 430 | 642.7 / 8,442.6 |
| `9480100b` · `offset` | 163 | 244 | .2786 | 66 | 93 | 4,488.1 / 24,608.7 |
| `866ce0cc` · `lookup` | 191 | 286 | .3265 | 66 | 0 | 1,590.6 / 3,014.1 |
| `866ce0cc` · `lookup_query` | 144 | 180 | .2268 | 260 | 2 | 167.8 / 4,731.6 |
| `98ff9eae` · `lifted_query` | 144 | 180 | .2268 | 260 | 0 | 118.9 / 520.6 |

The first two runs alternated arms in six parallel shards. The third
used three shards. The first fix recovered 337 requests, including 154
hits. The next build completed the remaining 93, including 42 hits.
On common successes the ordered IDs and normalized bodies agreed across
both transitions (269 and 606 pairs). The two ordinary runs also agreed
on all 697 common successes. We strip only generated values of the
snapshot, cursor and ingestion cutoff for these body comparisons, retaining
their presence. The earlier frozen traces preserve ordered IDs only.

## Local release builds

Build the macOS ARM64 binaries with the release profile and
`fs-watch,mcp-apps,streamable-http`. Rotate the order of ordinary and
topical openings on each question for each of the last two builds.
The earlier offset build ran by itself.

| Build and CSV arm | First | First five | Empty | Errors | Median bytes | Median / p95 ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `9480100b` · `packaged_offset` | 174 | 260 | 66 | 58 | 4,891 | 3,947.8 / 24,847.8 |
| `866ce0cc` · `packaged_lookup` | 191 | 286 | 66 | 0 | 4,900 | 1,398.5 / 2,972.5 |
| `866ce0cc` · `packaged_query` | 144 | 180 | 260 | 0 | 844 | 93.7 / 3,337.5 |
| `98ff9eae` · `release_hints` | 191 | 286 | 66 | 0 | 4,900 | 1,151.0 / 2,150.8 |
| `98ff9eae` · `release_query` | 144 | 180 | 260 | 0 | 844 | 64.0 / 353.5 |

On `98ff9eae`, discovery gained 116 hits and lost 10 against ordinary
search at five. In the 59 mixed questions it gained 14 and lost none
(12 to 26). This coverage costs more time and bytes. Most returned
positions have no listed match. Of 3,014 positions inspected through
rank five, 334 had a listed duplicate. Incomplete judgments do not
establish that every other excerpt was irrelevant.

Normalized bodies reproduced across both modes on the last two builds
(1,398 calls per build). Against the much earlier `65cde6e6`, five
ordinary pages near the byte cap ended one source earlier at positions
59–62. All retained the original prefix. No first-five result changed.

### Does the code rule explain the increase?

Disable only the one-word-plus-code admission path in a private copy
of `866ce0cc`. Keep literal scoring. In the debug replay (`word_floor`
versus `lookup`) nine pages changed, all in the mixed subset. Both
variants had 191 first hits, 286 hits at five and MRR@5 of .3265.
The number of listed positions through rank five went from 335 to 334
when enabling the rule. The exact-code controls establish a correctness
case. The transfer data shows no net gain in hit rate from that rule.

### Trace identity

* Local `98ff9eae` ARM64 executable SHA-256
  `24d06b341c960a21d20d9cbe589f63fad54da9bef6a79400e1eea98bf978df2c`.
* Private paired trace SHA-256
  `6497f5a658148fc001edcbbeb71d88906f09e5946f07baced4428793335b8012`.
* Word-only admission control executable SHA-256
  `59ca6d0504f1437117192483f908385c61d74175a6b24b5a93feb5879a738f27`.

## Checks on three closed agent histories

Using the [earlier reading protocol](DOLPHINBENCH_DISCOVERY.md#cost-of-reading-the-remaining-evidence),
compare `9480100b` with `866ce0cc` in 102 pairs on private copies of
the three histories. The [cost rows](recall-source-lookup-2026-12-15.csv)
use arm 0 for the earlier build. All 202 pages on each side matched
field by field, retaining the presence of opaque snapshot and cursor
values. In 18 topical traversals the median opening took 488.4 then
370.6 ms. The median full traversal took 1,472.6 then 953.2 ms, with
17 of 18 faster. A 64-ID read took 85.7 then 52.6 ms at the median.

Separately replay [234 recorded openings](recall-indexed-query-2026-12-15.csv)
at their original settings on `866ce0cc` and `98ff9eae`. Both versions
received the same cutoffs. Only opaque snapshot and cursor values were
replaced by their presence. All responses matched. The 218 ordinary
searches went from 146 to 130 ms at the median and 527 to 279 ms at p95.
The 16 topical searches went from 362 to 394 ms at the median. This
last change targets ordinary search.

These measurements cannot update the [agent scores](DOLPHINBENCH_DISCOVERY.md#agent-results).
The agent still has to choose a search, check the source and act on it.

The [identifier and index checks](RECALL_LITERAL_BOUNDARIES.md) cover
the next changes on top of v3.2.0, including the cost of common words.
