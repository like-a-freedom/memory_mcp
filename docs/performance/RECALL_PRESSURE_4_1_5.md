# Recall under a 512 MiB database limit

Local investigation, 25–26 December 2026. A 29.886 s database wait during
a 30 s recall coincided with 2.29 GB of host reads in one minute, up
from 651 KB. SurrealDB had a 512 MiB limit, swap activity and no
reported restart. The incident had neither per-stage logs nor cAdvisor
samples. We cannot identify the original statement, assign host I/O
to one container or infer an OOM kill. The experiments below used only
synthetic data. No production query was repeated.

**Decision.** Bound the data carried through ranking and limit the number
of ordinary requests sharing a small database. Use [indexed scalar
lookups](#large-lookup-tables) for source checks. Keep the 20 s statement
and 30 s shared database deadlines. Use the
[diagnostic procedure](../operations/RETRIEVAL_QUALITY.md#database-pressure)
to check the first slow stage and the database cgroup together.

We paused a disposable 4.1.5 container after a successful stdio read.
The next request returned `database_timeout`, `retryable=false`, in
30.004 s. A repeat with migration 077 took 30.005 s. At WARN the second
run logged one `db.execute_query.error` with a request ID,
`duration_ms=30000` and `recall_stage=snapshot`. The search text and
database password were absent from the log. A different read succeeded
after the database resumed. This tests attribution when the whole
database stops responding. The production stage remains unknown.

## What failed and what fixed it

We used the 4.1.5 Linux image, SurrealKV on a local Docker volume,
two CPUs, 512 MiB of RAM and no container swap. The clients ran default
debug stdio builds on macOS ARM64. Each reader had its own process and
connection. After seeding through `remember`, we restarted the database
for each row below. Host caches can survive a restart.

The same 12,288 observations had a shared prefix, 228 additional words,
a dated revision and a mix of common and rare terms. Each wave started
one of [11 searches](../../scripts/check_recall_pressure.py) concurrently
on every reader. We stopped on failure. Counts show successful requests
out of the scheduled number. Docker reported `OOMKilled=true` and exit
137 in all three aborted runs. Missing waves have no latency measurement.

| Search build | DB settings | Four readers, 44 planned | Eight readers, 88 planned |
|---|---|---:|---:|
| `6e39ea58` | Engine defaults | 28 of 32 attempted, OOM | 16 of 24 attempted, OOM |
| `6e39ea58` | Small host | 44 | 16 of 24 attempted, OOM |
| `c31e161a` | Engine defaults | 44 | 88 |
| `c31e161a` | Small host | 44 | 88 |

For every successful call we compared the ordered first-page `items`
with the original single-reader output on the same volume. All matched,
including content and source IDs. This matrix isolates the search change
from the [five database settings](../../compose.yaml). HTTP admission is
absent from these tests. Both concurrency levels deliberately exceed
the current Compose default of two.

### Why search allocated less

The earlier [query](../../crates/memory-mcp/src/memory/episode_store/observations.rs)
kept a candidate array and source information for every match before the
final sort. At `c31e161a`, the query checked the source and its dependency
chain before ranking. It kept a visibility classification in the sort,
then loaded public links for the selected rows in the same statement.
The [later revision](#bounded-replacement-after-withdrawal) moves the
costly ancestor checks to ranked batches, still before returning a
source or using it for hint statistics.
The hint path still limits its second ranking to 512 authorized matches.
It can use indexed matches for up to 16 ordinary words. Longer inputs
and codes retain the analysis path. The permission rules, number of
results, snapshot scope and indexes did not change.

The 4.1.5 planner's `BoundSortTopK` rewrite in
`surrealdb-core/src/exec/ir/phys/rewrite.rs` needs a literal count.
The SQL generator now renders a server-owned unsigned count. Search
text, identities and filters remain bound. To test that mechanism, we
alternated `LIMIT $limit` and `LIMIT 65` in blocks of four, with the
variable also set to 65. Four clients ranked the same common term over
12,288 rows. Both forms returned the same 65 IDs in the same order.

| Projection | Median sampled peak anonymous MiB with parameter | With literal |
|---|---:|---:|
| Direct sort after filtering, after restart | 209 | 77 |
| Direct sort after filtering, warm | 407 | 268 |
| Final nested ranking, after restart | 127 | 123 |
| Final nested ranking, warm | 295 | 293 |

Six waves per form in the first three rows, eight in the last. These
are projection probes, without final hydration. The large difference
depends on the shape of the query. The literal alone cannot explain
the end-to-end gain. Avoid projecting a full hit list even when the
output page is small.

## Headroom and trade-offs

The following readings use the first ranking change (`c31e161a`)
and include the client round trip. p95 uses the
nearest rank within the indicated series. Anonymous memory is a sampled
peak, taken around every 100 ms. `memory.current` also includes charged
file pages. The kernel peak can exceed both samples. Values describe a
development host with other workloads, so use them as stress tests,
not a latency promise.

| Rows | DB state | Readers | Successful calls | Anonymous peak MiB | p95 ms | Max ms |
|---:|---|---:|---:|---:|---:|---:|
| 12,288 | Restart | 4 | 44/44 | 183 | 3,783 | 3,822 |
| 12,288 | Restart | 8 | 88/88 | 345 | 4,900 | 4,960 |
| 12,288 | After writes | 4 | 44/44 | 339 | 3,426 | 3,464 |
| 12,288 | Mixed reads, same process | 4 | 72/72 | 342 | 3,958 | 4,110 |
| 12,288 | Same process | 8 | 88/88 | 446 | 4,942 | 4,980 |
| 24,576 | Restart | 4 | 44/44 | 228 | 3,361 | 3,375 |
| 24,576 | Restart | 8 | 88/88 | 393 | 8,983 | 9,032 |

The new profile also completed 11/11 single-reader searches on each
volume. For 12,288 rows the median increased from 299 to 556 ms and
the maximum fell from 2,330 to 1,678 ms. At 24,576 the medians were
527 and 521 ms and maxima 4,323 and 1,641 ms. Some common searches cost
more CPU. On 12,288 rows, the revised search with stock settings reached
a median of 755 ms at four readers against 1,531 ms in the small profile.
That profile primarily reduces memory pressure.

A separate warm run on the 24,576-row workload included the entire
write phase under the 512 MiB limit. All 44 searches on four readers
completed. Peak kernel charge was 511 MiB including file pages. The
repeat with that build completed 44/44, with p95 5,230 ms and a
maximum of 5,280 ms. Anonymous memory peaked at 344 MiB, kernel charge
at 505 MiB. The cgroup recorded 1,221 MiB of reads and 16,340 MiB of
writes over 933 s, including ingestion. Neither run swapped or saw a kill.
A copy of the large volume also handled 22 waves
of three readers racing a fourth client writing 32 new observations
each time. The 704 writes were dated after the query cutoff. All 66
reads matched the earlier items. The database still recorded reclaim
activity. Leave room for flushing and compaction.

The [older long-text test](RECALL_PRESSURE.md) alone missed the
failure. With 576 roughly 48 KiB records and eight readers, both builds
completed 56/56 calls with matching ordered content hashes. With 4,096
short records the original process died in wave six. The revised
profile completed 88/88. A warm mixed run on 1,152 long records also
completed 96/96.

### Two or four readers

We repeated a longer sequence on warmed databases. Each block used
34 waves, including clues of 6–17 words, punctuation, inflections and
repeated common searches. Reader counts were 2, 4, 4, 2 in successive
blocks without a restart. The ARM64 volume included the 704 subsequent
writes outside the observation cutoff. x86-64 ran under emulation.
Compare concurrency within each architecture only.

| Linux image | Rows in scope | Readers | Successful calls | Peak anonymous / current MiB | p95 / max ms | Increments of `memory.events.max` |
|---|---:|---:|---:|---:|---:|---:|
| ARM64 | 24,576 | 2 | 136/136 | 279 / 398 | 4,380 / 4,603 | 0 |
| ARM64 | 24,576 | 4 | 272/272 | 345 / 466 | 8,970 / 9,889 | 0 |
| x86-64 | 12,288 | 2 | 136/136 | 397 / 471 | 3,237 / 3,544 | 0 |
| x86-64 | 12,288 | 4 | 272/272 | 418 / 512 | 7,215 / 7,580 | 156 |

All 816 responses preserved the per-query item order and content within
each volume. In an earlier four-reader block immediately after the x86-64
seed and smoke reads, 136/136 also matched the original single-reader
build (p95 6,652 ms, max 7,075 ms). The kernel recorded 846 increments
of `max` in that block. This counter measures attempts to cross the
limit, including repeated reclaim attempts within a single query.
There were no kills. Peak anonymous and total memory can occur at
different times. These short runs do not establish a safe maximum.

## Linked sources and low-I/O timeouts

The memory tests above use independent records. On a second workload,
1,016 of 4,096 Russian observations each cited a distinct earlier source.
With the small profile and `c31e161a`, four readers completed 40/40
requests, but a common word took 17.55 s and a long description took
19.86 s. The direct-only phrase took 1.15 s at most. Eight readers then
hit the 20 s statement deadline on their first common-word request,
with `recall_stage=strict_search` on all eight. The database stayed up.

The [linked inspection workload](../operations/RETRIEVAL_QUALITY.md#reproduce-locally)
reproduced a timeout with **four** clients, 8,192 English records and
2,040 links. The first wave requested only derived sources. The cgroup
recorded a 365 MiB kernel peak, zero swap and no OOM. Over the last
18 seconds the sampled device reported no reads or major page faults.
Inspect CPU and the query shape even when memory is below the limit.

Two small probes on the Russian volume isolated work in the ancestry
check. They ran inside the database and excluded ranking and transport.

* Testing 39 parents in a correlated set took 289–295 ms. Looking up
  their identity and episode by a scalar key took 23–28 ms with the
  same visibility rules. Forcing the existing indexes alone took
  278–306 ms.
* Looking for links from 100 unlinked sources took 105–108 ms with
  ordered targets and 36–42 ms without ordering. Authorization needs
  the whole set up to the overflow edge. Only citations shown to the
  caller need stable ordering.

After switching to scalar reads (`c0b73248`), the same four-reader
Russian series took 2.07 s at the median instead of 15.42 s, with a
maximum of 6.88 s. A later fast path (`8cef1d14`) tries a bounded
prefix of direct sources first. The prefix is final only if the
candidate set is exhausted or there are enough direct, strong
matches in the requested order.

### What a single-column index might buy

On the same engine, temporary tables with 1,016 synthetic links
reproduced the leading fields of three compound indexes. These are
server times for a **whole batch** of scalar predicates, two repetitions
per cell. We checked hit counts before comparing elapsed times.

| Leading key | Predicates | Compound alone, ms | Also index the leading key, ms |
|---|---|---:|---:|
| `agent_source_dependency.source_id` | 89 misses | 31.8–32.0 | 0.7–1.1 |
| `agent_claim_withdrawal.source_episode_id` | 130 hits | 36.0–36.5 | 1.4–1.8 |
| Same key | 130 misses | 53.6–54.0 | 1.6–1.9 |
| `agent_assertion_projection.public_id` | 130 hits | 44.9–46.0 | 1.7–1.9 |
| Same key | 130 misses | 45.5–46.1 | 1.2–1.6 |

With the extra index, a one-element `IN` predicate still took
32.7–33.0 ms for the 89 misses. An equality on the second column
also stayed slow. These are narrow probes on scratch tables, with
no ranking, transport or ongoing writes. We later measured the
[full cost of the indexes on restored databases](#migration-077-on-restored-databases).

### Why two slots

With 24,576 inspections including 6,136 linked sources and `8cef1d14`,
four readers completed one 48-request block. Two consecutive blocks
of two readers also finished, 48/48 each. Returning to four readers
killed the same database during a common-word search (exit 137).
On a second warm volume, two and four readers each completed 192
requests. The four-reader blocks reached 459 MiB of anonymous memory
and up to 478 increments of `memory.events.max` per block. The two-reader
blocks stayed below 344 MiB with no increments. A short cold pass
cannot establish the safe concurrency of a shared database.

### Bounded replacement after withdrawal

In a separate one-reader test a withdrawn basis hid the highest-ranked
summary. Looking for a replacement took the full 20 s statement budget
in `strict_search` with no device reads. A subsequent version that
sorted all remaining matches could still kill the database with just
two readers on a dense history. One reader had completed the same
search in 5.79 s. Sorting fewer rows once would risk losing evidence
behind a withdrawn prefix.

At `7fb3745d`, each ranking keeps at most the requested count plus
up to 64 spare references. We check the parents of this batch and
seek past its last ranking tuple if necessary. Ties use the original
episode order. The statement reuses shared single-parent checks
within a batch. Multi-parent records keep the joint depth and
breadth checks. Missing, inaccessible and withdrawn sources stay
hidden. The page, its ancestry checks and its replacement rows
share a single database snapshot. The final hint rescoring still
uses up to 512 authorized references.

The work can still grow with the number of hidden candidates. A
rejected linked source consumes at least one dependency edge. That
gives an upper bound on the number of batches. The query traverses
the bound in blocks and retains one last key, avoiding an array of
all rejected IDs. Regression cases cover a withdrawn prefix longer
than a page, a partial page, equal relevance and length, a weaker
lead after hidden stronger matches, and 49,152 unrelated edges.

On one set of 1,024 candidate IDs, fetching the same links inside
a per-row `IF` took 3.21 s versus 9 ms with a direct projection.
On the dense, withdrawn workload, the slowest of 16 requests with
two readers fell from 19.18 s to 3.46 s after this rewrite. Other
processes can affect the timings. The size of intermediate results
matters. Repetition of a predicate in the SQL text alone does not
establish its execution cost.

### Final checks on the ranked batches

The result depends on both the search and the deployment profile.
On the original 12,288-row volume, `7fb3745d` completed all 22
requests at two readers and 44 at four with the engine defaults.
At eight readers it died on the fifth wave **three times**. In each
trial 32 calls succeeded, eight failed and 48 were never issued.
The earlier `c31e161a` eight-reader pass does not generalize to this
build. Restricting only the worker threads also ended in two kills.
Using only `MIMALLOC_PURGE_DELAY=0` completed 88/88 twice on this
workload. That setting changes how quickly the allocator can release
unused memory. The trial does not establish that it suffices for
longer runs, other engines or other allocators.

With all five small-host settings, the same search completed 44/44
at four readers and 88/88 at eight. The latter reached 410 MiB of
anonymous memory, 511 MiB of sampled total memory and 75 attempts to
exceed the limit. The supported starting point in Compose is two
ordinary requests across tenants per HTTP process. Reaching that
limit returns [a distinct 503](../operations/RETRIEVAL_QUALITY.md#small-host-profile)
before a write reserves quota. Background workers and other processes
can still load the database.

We then held the database open for four consecutive blocks per row,
with two readers and the small-host settings. No query timed out, no
container swapped or died, and all 760 ordered first-page item arrays
matched their references. Timings include client and transport time.
The AMD64 image ran under emulation.

| Linux image | Rows | Search mix | Completed | Max ms | Peak anonymous / current MiB | Device reads MiB | Max events |
|---|---:|---|---:|---:|---:|---:|---:|
| ARM64 | 24,576 | Sparse links | 192/192 | 3,287 | 370 / 503 | 149.3 | 0 |
| ARM64 | 24,769 | Withdrawn prefix, six broad searches | 96/96 | 5,707 | 427 / 512 | 377.2 | 142 |
| ARM64 | 24,769 | Same history, all twelve searches | 192/192 | 3,029 | 350 / 508 | 32.5 | 22 |
| AMD64 | 24,769 | Same history, all twelve searches | 192/192 | 4,988 | 396 / 503 | 100.4 | 0 |
| AMD64 | 12,288 | Direct sources | 88/88 | 1,742 | 211 / 369 | 43.3 | 0 |

The sparse history linked 6,136 inspections. The dense test added
one retired basis and 192 children to a 24,576-row history that already
contained 24,544 linked inspections. The six-search subset used
`derived`, `all`, `hints`, `desc`, `wide` and `long`. This arrangement
kept the previously readable pages as controls. The small-host profile
still hit the limit during reclaim. A deployment with frequent reclaim
or growing response times needs more headroom.

[Per-block measurements](recall-pressure-4.1.5.csv) include the
initial and final search builds. The `threads` and `purge` rows vary
only those settings from stock. `restart` counts independent trials
within a configuration. Consecutive `block` values share one process.
`matched_items` counts successful responses whose ordered items
matched a same-volume reference. The direct-source control used the
single-reader baseline on ARM and a prior reference on AMD64.
Linked histories use earlier readable pages and cross-architecture
replays on identical records. An item comparison does not cover
opaque handles, other pages or the quality of an agent decision.
Latency percentiles cover completed calls only, with nearest-rank p95.
`current_mib` and `anon_mib` are separate sampled peaks. Device reads,
major faults and `memory.events.max` are counter deltas. A killed
process can disappear before the final sample. Docker state confirms
the kills independently.

### Repeating the check with the repository script

The [two warm withdrawal commands](../operations/RETRIEVAL_QUALITY.md#reproduce-locally)
use a different layout. They repurpose the last 192 summaries **within**
24,576 rows instead of appending records. Each starts a fresh ARM64
container, seeds it under the 512 MiB limit, withdraws a shared basis
and starts two readers without restarting the database. The script
compares the two readers on each first page. Cgroup measurements
include ingestion. Timings cover just the twelve search waves.

| Linked rows | Reads completed at `16082f44` | Read p95 / max ms | Peak anonymous MiB | Limit events | Device reads MiB |
|---:|---:|---:|---:|---:|---:|
| 6,136 | 24/24 | 1,705 / 1,705 | 297 | 13 | 1,792 |
| 24,544 | 24/24 | 2,247 / 2,339 | 419 | 295 | 2,411 |

Neither container swapped or suffered an OOM. The dense run still
approached the limit. The read totals span about 25 and 28 minutes
respectively, so they cannot be compared directly to a one-minute
host counter.

With 4,096 rows and dense links, we also checked previews for withdrawn
evidence. The revised server completed all 24 reads on each of three
seeds. The `8cef1d14` reference timed out during the first subsequent
single-reader comparison. On a new seed it matched all 12 pages.
The `7fb3745d` reference also matched all 12 on a separate seed. A
timed-out comparison gives no equivalence result for that seed.

### Reading during and after a write burst

We compared two memory limits in **512, 1,024, 1,024, 512 MiB** order.
Each run used a fresh copy of the same 24,769-row volume on Linux
ARM64, two CPUs, the five Compose settings, no swap and the stdio
build at `16082f44`. In each of 96 rounds one client wrote 32 new
observations while a second read one of twelve first pages. The new
observations were dated after the query cutoff. We then stopped the
writer and ran 24 waves of two readers against the same live database.

All **12,288 writes** and **576 reads** completed. Every ordered item
array matched the pre-write reference. Neither memory limit produced
an OOM. The [eight measurement windows](recall-pressure-mixed-4.1.5.csv)
separate the overlapping traffic from the read-only phase. Ranges give
the two trial values, with read p95 calculated separately in each.

| Phase | Limit MiB | Peak anonymous MiB | Peak total MiB | Limit events | Device reads MiB | File refaults | Read p95 ms |
|---|---:|---:|---:|---:|---:|---:|---:|
| Overlap | 512 | 304–318 | 512 | 2,679–2,882 | 405–558 | 98,028–132,578 | 3,115–4,595 |
| Overlap | 1,024 | 299–320 | 608–651 | 0 | 285–399 | 68,795–97,390 | 3,452–3,660 |
| After writes | 512 | 409 | 512 | 163–279 | 65–214 | 14,793–48,509 | 2,987–3,595 |
| After writes | 1,024 | 423–454 | 585–687 | 0 | 0.1–2.7 | 34–365 | 3,566–3,937 |

With more room for file pages, both larger containers did much less
device reading after writes. Their latency did not consistently improve.
Write p95 was 1,688–2,805 ms at 512 MiB and 2,988–4,509 ms at 1,024 MiB.
Other host work varied and this was only two trials per size. The
limit events count attempts to cross the memory limit, including
repeated reclaim within one operation. They are neither request
counts nor kills. The result supports testing cache pressure on a
restored copy before changing a server's memory allocation.

### Through the HTTP request limit

We ran one debug `memory_mcp_http` at `62d0386c` against a warm
ARM64 database on the 512 MiB Compose settings, two CPUs and no
swap. A test account wrote 32 inspections per call. After the first
batch, one in four records depended on a different earlier message.
The two sizes contained 1,016 and 6,136 links. No production service,
credential or request was involved.

Each [block](recall-pressure-http-4.1.5.csv) started a fresh HTTP
process. Four solo reads established ordered item arrays for two
queries (`station`, `reassessment`) and two hints (`copper relay vibration`,
`station inspection copper relay vibration`). All used
`valid_at=2026-01-01T00:00:00Z`. For each query we started two clients together and
then eight, reversing wave size order on the second cycle. Clients
used one API key and a new connection per call. The timer covered
the request through the response body after connection setup.
Each wave finished before the next started. Paced blocks spaced
the starts at least 1.1 s apart.

**All 144 requests in two-client waves passed.** The paced eight-client
waves show the cost of the gate. Each row combines two blocks. The
p95 range covers **all accepted calls** per block, excluding the solo
references. These figures exclude rejections and time spent waiting
outside the server.

| Records | Slots | Accepted at eight | HTTP 503 at eight | Accepted p95 ms | Peak anonymous MiB | Limit events by block |
|---|---:|---:|---:|---:|---:|---:|
| 4,096 | 2 | 32/128 | 96 | 606–621 | 253 | 0, 0 |
| 4,096 | 4 | 64/128 | 64 | 1,009–1,114 | 275 | 0, 0 |
| 24,576 | 2 | 32/128 | 96 | 1,698–1,826 | 320 | 5, 0 |
| 24,576 | 4 | 64/128 | 64 | 3,321–3,387 | 380 | 427, 3 |

One exploratory block stopped on an unexpected 401. We traced it to
the per-key rate limit and added a separate unpaced block at 4,096
records with two slots. Its eight-client waves returned 16 successes,
40 capacity refusals and eight 401s. Every 401 matched a
`rate_limited` authentication event by request ID.

In the nine complete blocks, **352 of 720** requests returned the
same items as their solo reference. **360** received
`503 admission capacity exhausted` and eight hit the earlier key limit.
Every capacity refusal matched one HTTP 5xx, one correlated warning
and a unit increase in the refusal counter. Successful dispatches
and snapshot counts agreed. There were no database kills or timeouts.
One four-slot block read 109.6 MiB and the repeat read 3.6 MiB.
The server limit cannot guarantee headroom or predict device reads.

### Queue the burst at the caller

On the same 24,576 records, eight jobs became ready together. A local
semaphore let two or four issue requests, matching the server cap.
Each worker freed its permit after reading the body. The next wave
started when all eight finished. We ran each of the four queries twice
per block, starting a fresh server and checking the same solo reference
each time. The database stayed warm. There was no retry.

**All 256 replies matched**, with no 401, 503, timeout or OOM.
Each [block](recall-pressure-queue-4.1.5.csv) now includes the wait at
the caller, connection setup and the complete HTTP exchange. Percentiles
use nearest rank on 64 calls. Do not sum wait and wire percentiles.

| Block | Slots | End-to-end p95 ms | Maximum ms | Peak anonymous MiB | Limit events |
|---|---:|---:|---:|---:|---:|
| 1 | 2 | 6,200 | 6,434 | 321 | 0 |
| 2 | 4 | 6,862 | 7,020 | 385 | 64 |
| 3 | 4 | 7,338 | 7,450 | 391 | 195 |
| 4 | 2 | 6,690 | 7,322 | 328 | 2 |

Two slots reduced peak anonymous memory and limit events in both
comparisons. The queue lives in the test client. The server still
refuses overflow promptly. A bounded client queue needs its own
deadline and cancellation. Several independent queues can still
overload a shared server. These short runs cover one tenant and one
process, with no background writes during the reads.

## Migration 077 on restored databases

We compared `520634df` (076) with `492082c2` (077, indexes only).
Each run started from the same stopped SurrealKV files. We verified
the copy by hash. The small database had 4,096 observations and
4,064 links. One retired root hid the newest 192 summaries. We added
4,096 unrelated withdrawals and 4,096 assertion projections, in pairs
sharing each lookup key. The 4.1.5 container used the Compose settings,
two CPUs and 512 MiB with no swap.

We ran four pairs in order (AB, BA, BA, AB), with 076 as A. We rotated the
12 searches by three places each time. After startup we restarted
the database, made one pass and repeated it three times with one reader.
All **384 pages** agreed on ordered evidence, previews, citations, warnings,
explicit cutoffs and the presence of continuation and snapshot handles.
Private tokens and automatic clocks differ. These tests compare first
pages. They do not prove equivalence of every possible continuation.

| Small database | 076 | 077, indexes only |
|---|---:|---:|
| Median time to MCP initialization, first start | 120.8 ms | 180.0 ms |
| Median time to MCP initialization, restart | 120.6 ms | 121.9 ms |
| Files after first shutdown | 33,324 KiB | 34,628 KiB |
| Highest startup cgroup peak | 163.2 MiB | 189.6 MiB |
| Highest read cgroup peak | 252.8 MiB | 253.3 MiB |
| First pass median / p95, 48 reads per build | 318.5 / 613 ms | 233 / 522 ms |
| Repeat median / p95, 144 reads per build | 313.5 / 574 ms | 221.5 / 524 ms |
| Write p95, 48 batches of 16 linked observations per build | 620 ms | 454 ms |
| SQL write p95, 128 batches of 32 rows per indexed table | 26.1 ms | 18.3 ms |

The three new non-unique indexes cost 1,304 KiB on this copy. The old
uniqueness constraints still rejected duplicates. The three tables
retained the same row hashes. Startup preserved the earlier ledger.
On isolated copies we checked clean installation, restart, recovery
after only the first index existed and rejection of missing or incompatible
definitions. The previous binary refused the new ledger. See the
[upgrade and restore procedure](../operations/RETRIEVAL_QUALITY.md#upgrade-to-migration-077).

Median database time per **130 equality probes**, 20 batches per cell,
dropped from 176.1 to 1.2 ms for link hits, 90.3 to 1.2 ms for withdrawal
hits and 175.4 to 1.3 ms for projection hits. We checked row counts.
Those probes explain only part of the end-to-end time. Faster writes in
this sample do not guarantee lower write cost on another workload.

On a larger copy we filled each indexed table to **65,536** rows without
adding searchable observations. First startup took 120 ms on 076 and
1,223 ms on 077. The migration ledger recorded 1,093 ms for 077.
Files grew from 116,020 to 135,284 KiB. Startup reached 512 MiB including
cache, with 141.4 MiB of sampled anonymous memory and no OOM kill.

### Large lookup tables

**The indexes alone did not prevent OOM.** After restart two simultaneous
readers searched for the same common word. Both 076 and the index-only
build lost the database in the first wave (exit 137, `OOMKilled=true`).
Growing the dependency or withdrawal table alone increased the peak.
Growing just the projection table did not reproduce that rise.

We changed how the subquery received each lookup key. For 4,096
withdrawal checks, both the correlated subquery and a named scalar
lookup returned the same counts. The container peak fell from 201.8 to
121.1 MiB. An inline block timed out. For links alone the named lookup
also returned the same counts but showed no peak reduction. We used
complete calls to decide. In `248e51ee`, observation reads bind individual
keys in named closures. Ranking, authorization, withdrawal and ancestry
checks still share a database snapshot. No candidate limit or timeout
changed.

We repeated the comparison with the revised queries. The [12 runs](recall-pressure-lookup-4.1.5.csv)
use the rotation above. Each row gives one restart. The first eight
use the small copy, with one first pass and three repeats. The last
four use the larger copy, two readers and one repeat. We pooled individual
call durations for the table below. P95 uses nearest rank. Peak refers
to the whole read phase after restart, including cache. The last two
CSV columns contain the individual durations in milliseconds, separated
by spaces. Read them in [`LINKED` order](../../scripts/check_recall_pressure.py),
starting at the zero-based rotation and wrapping around. Times from
concurrent readers appear side by side for each search.

| Database and build | Matched reads | Peak / sampled anonymous MiB | First pass median / p95 ms | Repeat median / p95 ms |
|---|---:|---:|---:|---:|
| Small, 076 | 192/192 | 265.4 / 175.8 | 345 / 602 | 324.5 / 588 |
| Small, 077 with scalar reads | 192/192 | 233.9 / 144.9 | 350 / 713 | 347.5 / 659 |
| Large, 077 with scalar reads | 192/192 | 275.1 / 181.0 | 359.5 / 634 | 398.5 / 647 |

On the small copy repeat p95 rose **71 ms** while peak memory fell
**31.5 MiB**. First-pass timings include host cache effects and varied
by run. We cannot claim a general speedup. On the large copy all 192
reads matched the small reference. No run in the CSV hit the cgroup
limit, used swap or recorded an OOM kill.

### Mixed traffic on the large copy

One reader overlapped 12 writes of 16 linked observations each. The new
observations came after the requested cutoff. Two readers then repeated
the 12 searches. The [first of five runs](recall-pressure-lookup-mixed-4.1.5.csv)
peaked at 467.0 MiB, with 181.7 MiB of sampled anonymous memory.
All 192 writes and 36 reads succeeded.

We repeated this on four independent restores with `590d65ea` after
the logging changes. The database stored all **768 observations**.
All **144 first pages** matched the reference. P95 reached 821 ms for
the 48 overlapping reads, 646.2 ms for the 48 write batches and
681 ms for the next 96 reads.

Peaks ranged from **450.9 to 472.1 MiB** including file cache. Sampled
anonymous memory reached 196.1 MiB. The container recorded no limit
events, swap or kills. The highest peak left only 39.9 MiB below the
cap. Keep the admission limit and test the intended traffic mix on
a restore before deployment.

### Repeat the check with four large tables

The [pressure script](../operations/RETRIEVAL_QUALITY.md#reproduce-locally)
uses a separate stress case. It adds 65,536 unrelated rows to each
of **four** tables, including source identity. The index-only build
failed in the first wave. With the new queries, both runs completed
24/24 reads without an OOM kill. One started after a restart and an
upgrade from 076. Its 12 distinct first pages matched a second reader
on the same database. The other started immediately after writes with
the 512 MiB limit in place throughout.

## Limits of the fix

* **Retained memory matters.** A warm search on an early build read
  957 MiB at the cgroup device after a burst of writes. The same
  selection after restart read about 0.1 MiB. On a different intermediate
  Linux x86-64 run, eight simultaneous hint searches incurred 1,735 MiB
  of reads with no kill. These are virtual device counters, not physical
  host bytes. A high read count need not mean a scan of that many
  distinct records.
* **One knob was insufficient.** Reducing the write buffer or the
  worker count alone still reached the early-stop threshold during
  ingestion. A 320 MiB allocator guard caused refusals and a database
  timeout. A smaller transaction cache and scan batch did not prevent
  the eight-reader OOM. One intermediate search passed a cold test but
  died after sustained writes. Another exceeded the 20 s deadline in
  seven of eight long searches on the larger volume.
* **Bound concurrency.** Eight warm readers approached the cgroup
  ceiling even after the fix. Multiple HTTP replicas, independent clients,
  background ingestion, larger histories or heavier derivations can
  exceed this envelope. Emulated x86-64 is a compatibility check.
  Recheck on the target architecture. The cgroup cap alone cannot
  guarantee availability or prevent swap.

## Repeat and decide

Follow the [isolated commands](../operations/RETRIEVAL_QUALITY.md#reproduce-locally).
For the matrix, use the same diagnostic script with each binary,
`--inspections --scale 3`, four or eight clients, and each of
`--profile stock` and `--profile compose`. Compare ordered pages with
`--reference-binary` on the same volume. A fresh seed creates new
source IDs and can change the order of tied matches. Repeat with
`--warm` and `--scale 6`. The script uses native
Docker architecture and disposable storage. The same-volume comparisons
and overlapping writes above used an additional local driver.

Before deployment, test an isolated restore under the expected number
of readers and writers. Require equivalent results, no new failures
and sustained memory headroom. Inspect p95, 503s, writes, reads, refaults
and pressure stalls. Do not retry the production incident for diagnosis.
See [small-host rollout and rollback](../operations/RETRIEVAL_QUALITY.md#small-host-profile).
