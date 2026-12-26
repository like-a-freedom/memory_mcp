# Broad recall on SurrealDB 4.1.0

For the newer engine and short-record stress workload, see the
[4.1.5 investigation](RECALL_PRESSURE_4_1_5.md).

Local experiment, 2026-12-16. Compare `897017af` with `685b6284`.
Use the [pressure check](../operations/RETRIEVAL_QUALITY.md#database-pressure)
with the same debug build and `test-fixtures` feature on both revisions.
Each run creates a fresh SurrealKV database with 576 synthetic observations
of about 48 KiB, then restarts it with two CPUs, 512 MiB and no swap.
The first read is broad. The 512-row ranking pool must retain the strongest
source even though it predates every other match.

## What the planner did

These are isolated **candidate projections**, not full recall latencies.
On the seeded database, append `EXPLAIN FULL` to the inner
`SELECT … FROM episode WHERE …` in
[the hints query](../../crates/memory-mcp/src/memory/episode_store/observations/hints.rs).
Use the six synthetic topic words, the same visibility predicate, a revision
after seeding and no origin restriction. Inspect the operator tree and root
time. Parent and child timings overlap. Avoid copying plans containing
real bindings into diagnostics.

| Projection | Access path | Output rows | One run |
| --- | --- | ---: | ---: |
| IDs before visibility filters | BitmapScan | 576 | 7 ms |
| IDs and revision with filters | UnionIndexScan over FullTextScan | 576 | 23 ms |
| Analyze content and intersect terms with filters | UnionIndexScan over FullTextScan | 576 | 2,036 ms |
| Project matching stems with filters | BitmapScan with BitmapAnd and BitmapOr | 576 | 15 ms |

All four used `episode_content_search`. The expensive step was expanding
long text before shortlisting. In this first iteration, for unbound hints with up to eight words
and no numeric values, the projection reused each full-text match
slot from the predicate. Distinct stems determine support. Codes, required
subjects and larger queries keep the text-based check. No index change.

After authorization and ordering, a second indexed scan checks membership
in the pool by record ID. Only those records supply lengths, frequencies
and adjacent pairs for BM25. This bounds the number of texts analyzed
at this stage, while the index may revisit more than 512 matches.
The whole search remains one statement. The second scan can cost more on
very large posting lists. Test that distribution before extrapolating.

## Eight readers and memory

The original query and the first indexed projection with `id.content`
both lost the database to OOM. Changing only the decoded scan target to
128 KiB also failed. With the projection and a 32-entry transaction cache
instead of the default 512, all four waves completed. The cache experiment
is consistent with retained point reads contributing to pressure. It does
not measure allocator peaks or establish a universal cache setting.

`FROM $pool.id` (Values) and `WHERE id IN $pool.id` (RecordIdScan) also
failed under the default settings. Repeating the indexed predicate with a
pool membership check passed without server tuning. No deployed settings
were changed.

## End-to-end results

Maximum response time in ms across each simultaneous wave. The eight-reader
repeat used a fresh database. OOM ended the original run during its first
wave, so there are no later measurements for it.

| Build | Readers | Broad | Fallback | Required ID | Absent |
| --- | ---: | ---: | ---: | ---: | ---: |
| Original | 1 | 4,407 | 2,084 | 56 | 27 |
| Revised | 1 | 2,621 | 2,074 | 98 | 50 |
| Original | 4 | 8,627 | 3,963 | 94 | 57 |
| Revised | 4 | 5,549 | 4,068 | 66 | 37 |
| Original | 8 | OOM | — | — | — |
| Revised | 8 | 12,489 | 8,918 | 218 | 109 |
| Revised repeat | 8 | 10,892 | 8,472 | 209 | 90 |

All 84 revised calls passed. Ordered content hashes matched the four-reader
control. Positive checks all returned the same strongest source. The fixture
does not measure ranking quality on a diverse corpus. Fallback did not
materially improve. Small selective reads varied in both directions.

Readers initialized sequentially. An earlier simultaneous launch lost two
clients before recall and was excluded. See the follow-up below. These are
short local waves, not percentiles, a sustained soak or production sizing.
Other local builds and diagnostic containers shared the host during some
runs. Repeat with mixed requests, larger matching sets and peak memory
instrumentation before setting operational limits.

## Concurrent startup and fallback follow-up

Three six-process launches against a disposable server (one fresh catalog,
then two restarts) reproduced 13 startup failures in 18 attempts. Ten saw
an active maintenance claim, two encountered the catalog lock and one hit
a transaction conflict during namespace/database selection.

The remote binding now uses the existing transient retry policy. Remote
startup polls same-role active claims and retries only a rejected lock
acquisition. Each contention loop has 5.375 s of scheduled backoff at most,
plus database time. Expiry never confers ownership. A crashed owner still
requires explicit recovery. A shorter 2.275 s backoff lost one of 18 starts.
The revised run completed 18/18 and a separate eight-process check
completed 24/24. These probes initialized each process and issued a read.

On 576 rows, fallback candidate selection with visibility filters used
`UnionIndexScan` over six full-text scans. Isolated `EXPLAIN FULL` probes
took 20 ms for IDs, 186 ms for the 16-word opening and 2,218 ms for
analyzed token counts. A 256-character prefix probe took 23 ms for the
opening alone. The implementation uses it only when a seventeenth word
proves the sixteenth is complete. Otherwise it splits the full source.
This preserves phrase and identifier boundaries. Exact analyzed length
was the dominant cost because it breaks ties in ranking.

### Mixed load on twice the history

The control used `20b2caef` with sequential startup. The candidate used
concurrent startup. Both ran eight clients, rotating two readers per case
on 1,152 rows, two CPUs, 512 MiB and no swap. Each wave completed before
the next one started. Only reads were timed.

| Case | Control median, 4 waves | Candidate median, 8 waves | Candidate max |
| --- | ---: | ---: | ---: |
| Broad | 9,988 ms | 7,879 ms | 10,927 ms |
| Fallback | 12,903 ms | 9,617 ms | 13,160 ms |
| Required ID | 442 ms | 381 ms | 524 ms |
| Absent | 163 ms | 133 ms | 219 ms |

The control completed 32/32 calls and the candidate completed 64/64.
Ordered content hashes matched. Neither container was OOM-killed.
Host build and test load varied and the wave counts differed. These are
observations of concurrent correctness and latency, not a causal speedup
estimate or a sustained production capacity test.

## Descriptive fallback and schema 076

The two changes address different distributions.

* When explicit descriptor pairs exceed the match-slot budget, split
  positions by each bit and intersect the postings of the two groups.
  Any two positions differ in at least one bit. This eliminates single-clue
  rows before text analysis. Distinct stems still determine admission.
* For up to eight alphabetic descriptors, reuse indexed matches to count
  distinct stems and use the exact token count for ties. Longer queries
  keep row-local analysis. Broad hints still need frequencies and adjacent
  pairs, so a length alone cannot replace their second pass.

The existing full-text index can identify hits. Its public score and match
offsets do not supply the exact document token count. Character counts or
whitespace splits can reverse ties. A second index on length would not
resolve query-dependent scores. A stored SurrealDB `VALUE` keeps all writers
consistent at the cost of one additional analysis per write. A virtual
calculation would repeat that work on every read. Version the field whenever
the analyzer changes token counts. See [upgrade behavior](../operations/RETRIEVAL_QUALITY.md#database-pressure).

On 576 rows the isolated projection returned identical IDs, sizes and scores.
`EXPLAIN FULL` changed from `UnionIndexScan` (1,885 ms) to `BitmapScan`
(15 ms). End-to-end single-reader times in milliseconds follow.

| Build and history | Dense fallback | Sparse long query |
| --- | ---: | ---: |
| Before grouped predicates | 2,044 | 2,253 |
| Grouped predicates only (`dcf5d66f`) | 2,002 | 80 |
| Both changes, fresh writes | 272 | 80 |
| Both changes, history written by `dcf5d66f` | 2,412 | 81 |

The same ordered content hashes passed in all five cases, including broad
hints, required ID and absent topic. These single runs shared the build host.
The older history still incurs on-read analysis. Do not infer a write cost
or an old-history regression from one timing.

### Concurrent reads with fresh writes

Repeated the 1,152-row mixed run above at `08d11445` with eight concurrent
starts and eight waves. Each case had 16 observations. Both runs completed
64/64 reads with identical ordered content hashes and no OOM kill.

| Case | Previous median, ms | New median, ms | New max, ms |
| --- | ---: | ---: | ---: |
| Broad | 7,878.5 | 2,960.5 | 3,490 |
| Fallback | 9,617 | 493.5 | 522 |
| Required ID | 381 | 293 | 332 |
| Absent | 132.5 | 90 | 203 |

The broad hints query did not gain a new scoring strategy. It competed
with cheaper fallback reads, and host load varied. Isolate that query
before attributing any gain to it. These measurements do not establish
a production latency target or a change in retrieval accuracy.

## Hints with a required subject or numeric literal

The first projection now uses indexed word matches for up to eight terms
even with a required query, a resolved name or plain numeric hints. Reserve
separate match slots for both subject spellings. Exclude their stems before
counting evidence and check numeric boundaries on the source. An optional
alphanumeric code still needs masking to avoid counting fragments of that
code as independent evidence. Larger queries retain the analyzer path.

With one reader on 576 rows, the common subject case took 3,903 ms before
and 2,222 ms after. The optional number case took 4,362 and 2,961 ms.
Unconstrained hints were effectively unchanged (2,686 and 2,697 ms).
All seven ordered hashes matched. These are individual runs on a shared
host. Use the same pressure script on both binaries.

BM25 still analyzes the authorized pool. Length and term membership alone
cannot supply term frequencies or adjacency. Replacing the custom score
with index-wide relevance would also change the population used for IDF.

At `5d5c1830`, eight simultaneous clients on the same fixture completed
56/56 calls with matching hashes and no OOM kill. Unlike mixed waves,
all clients ran the same case at once. Maximum times were 12,876 ms for
broad hints, 9,450 ms for a common subject and 12,436 ms for the number.
The post-subject sample reached 478.1 MiB of 512 MiB. Cumulative block
reads rose from 49.7 MB to 2.21 GB during the numeric wave. Repeat that
case in isolation to separate numeric matching from preceding cache
pressure. These samples do not establish peak memory or the cause of I/O.

## Numeric hints and index offsets

In a disposable 4.1.0 database the current index returned `NONE` for
`search::offsets(1)`. Recreating it with `BM25 HIGHLIGHTS` returned one
span per occurrence for a single search term. Two records illustrate why
these spans cannot replace the analyzer's pair check.

| Source | Start of workshop | Analyzed terms |
| --- | ---: | --- |
| `archive, workshop` | 9 | archiv, comma, workshop |
| `archive  workshop` (two spaces) | 9 | archiv, workshop |

The offsets agree, but only the second record earns the phrase bonus.
Exact adjacency would require checking intervening text or storing token
positions separately. No index change was made.

Use `--clients 8 --concurrent-start --cases number number broad subject number`
on 576 rows. Before the single-literal change, cumulative block reads at
512 MiB reached 25.2 MB after both the first and second waves and 47.4 MB
after the last. At 1 GiB the final sample was 53.4 MB. With the new query
at 512 MiB it was 119 MB. All three runs completed 40/40 reads each with
matching ordered hashes and no OOM kill. The original 2.21 GB spike did
not recur in this order. Its cause remains unknown. Some runs overlapped
on the host, so these numbers do not isolate the effect of memory size.

For a single ASCII numeric spelling without letters, check containment
and the original boundary regex directly. This avoids lowercasing and
extracting all digit runs. With two MCP binaries sharing one disposable
database and taking turns in ABBA order twice, the four paired single-reader
times in ms were 3128/2963, 3041/2874, 3029/2933 and 2877/2824 (old/new).
The observed median fell from 3035 to 2903.5 ms. This small sample does
not establish a concurrent speedup. The second BM25 pass is unchanged.
