# Check a missing or incomplete recall result

For a v3 agent, start with [`recall`](../../skills/memory-recall/SKILL.md).
Check the credential's catalog and read grant. Record the server version,
result counts, coverage and limitation codes. Keep raw memory, private
queries, tokens and credentials out of diagnostics.

| Observation | Next check |
| --- | --- |
| `invalid_arguments` on `hints` | Send a non-empty string, e.g. `{"hints":"garden inspection"}`. Omit `include_partial` |
| `database_timeout` | Check [database pressure](#database-pressure). Avoid automatic retries. If a continuation timed out, the same cursor can still work after recovery while its snapshot and access remain valid |
| `cursor_invalidated` or `snapshot_invalidated` | Repeat the original selection without the invalid handle. Treat results from a new snapshot as a new read |
| `unavailable` | Correlate the failure with server logs. This code alone cannot identify the cause |
| `identity_search_limit` | The name check reached its candidate budget. Narrow the search with a distinctive term or a time window. Preserve the snapshot when comparing reads |
| `ambiguous_subject` | Confirm the identity and search on a unique name. Do not assign attributes to a shared alias |
| Empty result | Verify names, codes, values and dates. If a combined search missed, retry the same `query` without optional `hints` on the same snapshot and window. Verify each condition in the source |
| Only partial matches or `search_hints` | Inspect the actual source for each condition. A lead can omit a required detail |
| Many long items | Scan with `detail: "overview"` and reopen selected `ids` at full detail. Check quotes, attribution and conflicts |
| Crowded results | With `detail: "overview"`, set `page_size` (1–64) to trade context per page for fewer reads. A present `preview_offset`, including zero, marks shortened text. Reopen relevant IDs on the same snapshot and window |
| More pages | Send `cursor` alone. With `selection_limit`, narrow the request or split the time window |
| `cursor_invalidated` during a rolling upgrade | An older replica cannot honor an explicit `page_size`. Keep clients on compatible replicas or omit the option until all replicas are upgraded. Start a new selection after checking access and scope |
| Unexpected time range | Check the returned window and axis. Reuse the same `snapshot` for a related read, repeat the window and omit both clocks |
| Existing Russian terms miss inflections | Check [migration 075](CYRILLIC_FTS_UPGRADE.md) for the affected database |

A partial search cannot establish absence. [Time selection](../../skills/memory-recall/references/temporal.md)
also affects reads by ID. The [evaluation findings](../evals/FINDINGS.md)
distinguish a missing source from an incorrect action after reading it.

## Database pressure

Match the client's `X-Request-Id` to `http.request` and the database event
(`req` in text logs). A successful HTTP status can precede a tool error on a
stream. Check `memory_agent_calls_total{tool="recall",outcome="error"}` and
the count and sum of `memory_agent_call_duration_seconds` over the same
interval. A duration delta describes a single call only when the count
increased by one.

A terminal query deadline emits `db.execute_query.error` with
`error_code=database_timeout` and `duration_ms`. The client receives
`retryable=false`. A timeout cannot establish absence or confirm a write.
Other database failures during recall use the same event with their
own code and severity. Filter by code before counting timeouts.
A successful database operation during recall that takes at least one
second emits `db.execute_query.slow` at WARN.
For both events, `recall_stage` locates the operation without logging SQL,
binds, source IDs or search terms.
Each strict, topical or fallback ranking statement runs once with a 20 s
server-side deadline. MCP recall shares a 30 s database budget across grant
checks, snapshot reads, search and continuation. A shorter HTTP deadline
wins. This budget limits database waits. Network delivery and non-database
work can add time. Disconnecting cannot guarantee immediate cancellation.

| `recall_stage` | What to investigate |
|---|---|
| `grant_check`, `grant_recheck` | Authorization before dispatch and before disclosure |
| `snapshot`, `identity_lookup` | Knowledge clock and resolution of names |
| `strict_search`, `hint_search`, `partial_search` | Required terms, topical ranking or fallback |
| `addressed_sources`, `source_content` | Visibility of source IDs and reading the selected episodes |
| `assertions`, `conflicts` | Supporting evidence and contradictions |
| `handle_save`, `handle_lookup` | Durable snapshot and cursor operations |

Use the **first** slow or failed stage for the request. A later check can
inherit an exhausted budget. A stage identifies the call site. It cannot
identify a particular SQL operator or attribute concurrent disk I/O.
Older builds omit the field. Inspect the rolling five-minute p95 by stage
and instance. Quantiles cannot be added or averaged across replicas.

```promql
memory_pipeline_stage_duration_seconds{operation="recall",quantile="0.95"} > 0
```

Stage timers include error paths, dropped futures and waits inside the
stage. Some stages include multiple SQL calls or nested checks. Do not
sum them or infer a failed query from an empty result.

Compare container memory usage with its cgroup limit, major page faults
(`container_memory_failures_total{scope="container",failure_type="pgmajfault"}`),
swap and host I/O pressure. Avoid summing both hierarchy and container
counters. Check OOM events and restarts separately. A container can stall
on swap without a kill. Do not retry the same broad selection under pressure.
Use a required identifier or an applicable time window.

### If cAdvisor is missing

On the Linux host, read the running database's cgroup v2 with
[the pressure sampler](../../scripts/sample_surrealdb_pressure.py).
This needs Python 3 and read access to that group. It sends no queries,
requires no database credentials and makes no configuration changes.
Sample during ordinary traffic. Do not replay a failed request to trigger it.

```sh
cid=$(docker compose ps -q surrealdb)
docker inspect --format 'OOM={{.State.OOMKilled}} restarts={{.RestartCount}}' "$cid"
python3 scripts/sample_surrealdb_pressure.py --docker-id "$cid" --samples 120 --interval-ms 500
```

Use `--cgroup /sys/fs/cgroup/...` for a custom parent or rootless layout.
Match `unix_ms` with request timestamps. For the same container lifetime,
compare adjacent samples of `pgmajfault`, `workingset_refault_file`, `max`,
`oom`, `oom_kill`, pressure stall microseconds and `io[device].rbytes`.
Use one device layer. A missing counter is unknown. A failed sample exits
nonzero. Recheck Docker state if a group vanishes before the last sample.

The `current` charge includes anonymous memory and file cache. Compare
`anon`, `file` and `swap` separately. The kernel's `peak` spans the cgroup
lifetime. Neither it nor a `max` event proves a kill. Sampled peaks can
miss short bursts. Keep the samples with container events and host I/O
pressure for the same window. No sampler can recover a past gap.

### Small-host profile

[Compose](../../compose.yaml) pins SurrealDB 4.1.5. Its 512 MiB starting
profile keeps 32 compiled query units, a 16 MiB SurrealKV write buffer,
four storage workers and two runtime workers. It asks mimalloc to purge
idle pages immediately. These settings can increase recompilation and
write traffic. They cannot enforce a per-query memory bound.

The same profile sets `MEMORY_MCP_HTTP_GLOBAL_REQUEST_LIMIT=2`. Ordinary
MCP requests across all tenants share these slots per HTTP process.
When all slots are busy, a new request can receive HTTP 503 with
`admission capacity exhausted`. This gate runs after authentication and
tenant resolution, before loading the quota plan, reserving ingest usage
or dispatching the tool. A refused write consumes no ingest quota at this
gate. Back off and reduce concurrency. Keep any original idempotency key.
Distinguish this exact response from quota denials, runtime pool exhaustion
and database timeouts. Other failures can occur after a reservation.

Use the request ID to find `http.admission.request_refused` or
`http.admission.subscription_refused`. The two gates have separate
budgets. To count the refusals by gate over five minutes, use

```promql
sum by (op) (increase(memory_runtime_refusals_total{op=~"http[.]admission[.](request|subscription)_refused"}[5m]))
```

Both series start at zero. Each refusal is also one HTTP 5xx, so
adding those counts would double-count the event. Check shutdown logs
before attributing refusals to load. A closing process can refuse
admission even with spare slots.

An earlier, separate limit applies to API keys. If a valid client
receives HTTP 401 during a burst, check the same request ID for
`http.auth.rejected` with `reason=rate_limited`. The current HTTP
server allows 20 requests per key in a one-second window. Slow the
caller if this reason is confirmed. Other authentication failures
need their own diagnosis.

The standalone HTTP request limit stays at 256. Extra replicas, stdio clients
and background jobs can still overlap at the same database.

If one caller issues bursts, bound in-flight requests **before** sending
them. Keep a finite queue, include its wait in the deadline and drop
cancelled work. In a [single-client test](../performance/RECALL_PRESSURE_4_1_5.md#queue-the-burst-at-the-caller),
all eight jobs completed with two in flight. Submitting all eight at
once to that limit caused six capacity refusals. Coordinate the budget
across clients and leave capacity for unrelated work.

Four concurrent searches exhausted a [warmed 512 MiB container](../performance/RECALL_PRESSURE_4_1_5.md#linked-sources-and-low-io-timeouts)
after earlier runs on the same data had succeeded. Before raising
the limit, measure repeated bursts on an isolated copy. Count 503s,
including on unrelated tools. A lower cap cannot fix a single expensive
request or traffic from other clients. If anonymous memory is stable
while `memory.events.max`, file refaults and device reads grow after
writes, compare two memory limits on the same isolated workload. A
[512 vs 1,024 MiB test](../performance/RECALL_PRESSURE_4_1_5.md#reading-during-and-after-a-write-burst)
eliminated limit events at the higher setting. Read p95 varied in
both directions. Check host headroom and swap before increasing a cap.

1. Record the running image, current settings and cgroup counters.
   If the existing database is newer, do not point an older image at its
   files. Validate upgrades on a [restored copy](RESTORE_DRILL.md).
2. Compare the same requests on isolated copies, including the first
   search after sustained writes, cold reads and mixed traffic. Track
   result order, p95, 503s, timeouts, anonymous memory, refaults, swap,
   reads, writes and OOM events. Do not copy real requests into logs.
3. Before rollout, require unchanged evidence, no kills, no timeouts
   and room for expected concurrency. If pressure persists, limit
   simultaneous readers or size `SURREALDB_MEM_LIMIT` from measurements
   and host headroom. A higher timeout can prolong overlap.
4. Roll out to one instance in a maintenance window. Recreating the
   database interrupts requests and clears its caches. Compare warmed
   workloads too. Revert the resource settings if errors, pressure or
   sustained latency increase. Restore a compatible snapshot for an
   engine rollback.

### Reproduce locally

Use Python 3.11+ and a local Docker engine with the pinned SurrealDB 4.1.5
image cached. To fetch the exact image, run `docker compose pull surrealdb`
with a configured environment or pull the digest in the script directly.
The [pressure check](../../scripts/check_recall_pressure.py) runs the supplied
stdio binary against a disposable SurrealKV container. It accepts no database
URL. It seeds 576 synthetic observations of about 48 KiB each with 2 GiB
available, restarts the database with two CPUs and the requested memory limit,
and disables container swap. The default `stock` profile uses engine defaults.
`--profile compose` reads only the five database settings from the repository's
Compose file and requires the same image digest. It does not start the stack
or use the service volume. Docker picks the native image architecture.
The stdio clients bypass HTTP admission. Eight simultaneous clients probe
overload beyond the small-host Compose limit.

```sh
cargo gc build --locked -p memory_mcp --bin memory_mcp
python3 -B scripts/check_recall_pressure.py target/debug/memory_mcp
python3 -B scripts/check_recall_pressure.py target/debug/memory_mcp --clients 4
python3 -B scripts/check_recall_pressure.py target/debug/memory_mcp --clients 8 --memory-mib 512
python3 -B scripts/check_recall_pressure.py target/debug/memory_mcp --clients 8 --scale 2 --mixed-rounds 8 --concurrent-start
python3 -B scripts/check_recall_pressure.py target/debug/memory_mcp --profile compose --clients 8 --inspections --scale 3 --warm
python3 -B scripts/check_recall_pressure.py target/debug/memory_mcp --profile compose --clients 4 --inspections --scale 6 --warm
python3 -B scripts/check_recall_pressure.py target/debug/memory_mcp --profile compose --clients 4 --inspections --with-dependencies --scale 2 --warm --cases derived all hints wide
python3 -B scripts/check_recall_pressure.py target/debug/memory_mcp --profile compose --clients 2 --inspections --with-dependencies --withdraw-basis --scale 6 --warm
python3 -B scripts/check_recall_pressure.py target/debug/memory_mcp --profile compose --clients 2 --inspections --with-dependencies dense --withdraw-basis --scale 6 --warm
python3 -B scripts/check_recall_pressure.py target/debug/memory_mcp --profile compose --clients 2 --inspections --with-dependencies dense --withdraw-basis --large-catalog
```

With `--inspections`, each scale unit adds 4,096 shorter observations.
Eleven waves include a term shared by every row, a rare term, a missing
term, a number and long descriptions. The script checks for evidence
or the expected empty page and compares first pages across readers.
With `--warm`, writes run
under the requested limit and the database stays up for the read phase.
The printed container ID allows an independent cgroup sampler to run
during the experiment. Keep logs private.

Add `--with-dependencies` to exercise visibility checks. Except for the
first batch, one in four records names an independent parent from the
previous batch. At scale two this yields 2,040 links across 8,192
sources. The `derived` search requires a citation on every item.
The common-term searches also visit candidates with no dependencies.
On the same data, compare request time, CPU and reads with the unlinked
workload. An expensive ancestry check can time out even with low disk I/O.

Use `--with-dependencies dense` for the extreme case in which every
record after the first 32 cites a root from that batch. On either layout,
`--withdraw-basis` makes the newest 192 summaries share a basis, checks
one citation and withdraws that basis before the timed reads. Check the
`derived` wave. It must return readable alternatives. No measured item,
preview or citation may name the withdrawn root or any of its 192
children.

`--large-catalog` grows four lookup tables without adding any searchable
observations. It inserts 65,536 unrelated synthetic rows into each table
for source identities, dependencies, withdrawals and assertion projections.
Check the first wave and `OOMKilled` even if startup succeeded. Repeat
with `--warm` to read immediately after writes. See the
[restored-copy measurements](../performance/RECALL_PRESSURE_4_1_5.md#large-lookup-tables).

To check an upgrade, add `--seed-binary /path/to/compatible/older/server`.
To compare the returned pages, add `--reference-binary /path/to/reference`.
The latter runs a single reference reader after the timed clients close.
It compares items, citations, order, warnings, previews, explicit cutoffs
and continuation availability on the **same database**. Private handles
and automatically chosen clocks differ. Fresh seeds can change the order
of tied matches. Only use a reader compatible with the resulting schema.

In the default long-text workload the oldest source has the strongest
evidence. Check that it ranks first for
broad clues, a strict miss with fallback, and a required identifier.
An absent topic must return an empty page. Single-case waves also exercise
a common mandatory subject, an optional numeric literal and a long query
where most rows match just one descriptor.
By default clients initialize one at a time, then issue
each wave together against the same database. The check compares page
hashes, reports each latency in ms and samples Docker after each wave.
These samples cannot establish peak RAM. Check OOM status and correctness
before timings. Use `--concurrent-start` to overlap reader
initialization against the seeded database. With `--mixed-rounds N`, clients
rotate through the four cases. Each wave waits for the previous one to finish.
To isolate a workload, use `--cases number number broad subject number`
instead of mixed rounds. Each name runs all clients together. Compare the
first Docker sample after startup with subsequent cumulative block counters.
A counter includes reads from preceding waves. Repeat on a fresh container
and change one setting at a time before attributing a spike to a query.
`--scale` multiplies the number of rows while retaining the oldest positive
control. Use an isolated host for timing comparisons.

Use `--seed-binary /path/to/previous/memory_mcp` to write the fixture with
a compatible pre-076 binary. The current reader then upgrades that local
catalog. Seed time includes process startup and all writes.

For equivalence, add `--reference-binary /path/to/compatible/memory_mcp`.
After the timed clients close, a single reference reader runs each exercised
case once on the same store. Use a reader that supports the resulting schema.
Compare returned IDs, text, order, limitations and presence of continuation.
Readers mint private handles and sample their own clocks. Only explicit
cutoffs participate in the hash. End the load measurement before the
reference pass. Fresh seeds assign new IDs, which can change the winner
of a tie even when both builds behave identically.

[Migration 076](../../crates/memory-mcp/migrations/076_episode_fts_length.surql)
adds an optional analyzer token count. It neither rewrites old episodes nor
rebuilds the index. Reads compute missing counts on demand without persisting
them. New writes and ordinary updates compute the count in SurrealDB, including
metadata-only updates. Expect little benefit on an untouched history. No manual
backfill is required. Earlier migrations retain their own upgrade requirements.

For isolated experiments, vary one parameter at a time. The optional
`--scan-batch-kib` targets decoded scan batches and `--transaction-cache-size`
limits entries per transaction. Both apply only to the disposable container,
including seeding. Leave both unset when measuring the default server.
See [4.1.5 pressure measurements](../performance/RECALL_PRESSURE_4_1_5.md)
and [earlier 4.1.0 query plans](../performance/RECALL_PRESSURE.md).

## Upgrade to migration 077

[Migration 077](../../crates/memory-mcp/migrations/077_agent_lookup_indexes.surql)
adds three indexes for the equality checks that `recall` makes when it
follows a source. Each key can match several rows.

| Table | Key | New index |
|---|---|---|
| `agent_source_dependency` | `source_id` | `agent_source_dependency_source` |
| `agent_claim_withdrawal` | `source_episode_id` | `agent_claim_withdrawal_episode` |
| `agent_assertion_projection` | `public_id` | `agent_assertion_projection_by_public_id` |

The existing indexes and uniqueness rules stay in place. SurrealDB
builds the new indexes from existing rows. It needs time, disk space and
memory for the build. No re-embedding or manual backfill is required.
On a [test copy with 65,536 rows per indexed table](../performance/RECALL_PRESSURE_4_1_5.md#migration-077-on-restored-databases)
the build reached the 512 MiB limit including file cache. Test the
upgrade and steady reads separately. Leave room for index construction.

1. Finish any interrupted re-embedding with the matching binary. Stop
   older writers and take a coordinated backup. Rehearse on a
   [restored copy](RESTORE_DRILL.md) of the largest database. Measure
   the build and concurrent reads under the intended memory limit.
2. For remote v4, follow the [maintenance procedure](../../README.md#remote-servers-and-v4-index-maintenance).
   Start one upgraded instance. The primary database runs 077 on startup.
   HTTP checks each tenant's memory database before admission, even if
   the registry already reports schema version 47.
3. Check that `077_agent_lookup_indexes.surql` has status `applied` in
   `script_migration`. Read `INFO FOR TABLE` for each table above. Each
   new index must cover just the listed key and allow duplicates. Repeat
   a known read on the copy, including one with a withdrawn source.

If a build stops, keep writers offline. Check for server-side work
before retrying. Follow the [v4 recovery procedure](../../README.md#remote-servers-and-v4-index-maintenance)
for an ambiguous claim. The script skips existing indexes on retry.
An incompatible or missing index still blocks startup after the script
completes. Leave the ledger intact.

The previous binary rejects a ledger containing 077. For rollback, stop
the new processes and restore the complete backup with the previous
binary. A restore loses writes made after that backup.

## Lower-level context assembly

This section covers the operator context pipeline and historical tool
responses. Use the v3 guide above for agent requests.

`assemble_context` returns a bounded set of evidence for the caller to assess.
The selected IDs, source provenance, and current access rules define the
response. A successful response does not prove that the set is complete or
that a compound query has one approved answer.

## Response fields

`confidence` is the fact's time-decayed confidence. `relevance` is the final
normalized ranking score for this response item. The two values answer
different questions. In verbose responses, a numeric `relevance=` label in
`rationale` matches the returned `relevance` after the same two-decimal
rounding.

`retrieval_evidence` is optional and appears only in verbose responses. It
contains the admission-policy version and basis, the raw semantic cosine when
the semantic channel contributed that evidence, and graph-anchor kind and hop
count when graph evidence contributed. `semantic_similarity` is the provider
and index score in the cosine range; it is not confidence, normalized
relevance, or a probability. The field describes why this item was admitted,
not whether the returned set covers every part of the query.

Compact mode omits `retrieval_evidence` and other verbose-only detail while
preserving the selected fact IDs. Use `explain` for provenance-ready citations
for selected items. `explain` rechecks access policy for each fact and source
episode before returning lineage.

When no sufficient matching item is found, guidance is:

> No sufficient matching context was found. Refine the query or verify primary sources.

When items are present, guidance points to `explain` for their citations. It
does not assert completeness or approval.

Storage/index failures propagate as tool errors; they are not represented as a
successful empty result. An embedding-provider outage is a separate degraded
mode: lexical retrieval remains available and the outage is logged at WARN.

## Verification

Run the public catalog, recall and lower-level context checks separately
from [paired quality studies](../evals/README.md).

```sh
cargo gc test -p memory_mcp --features fs-watch,mcp-apps,streamable-http,test-fixtures --locked \
  --test agent_wire --test agent_recall --test assemble_context_wire_contract -- --test-threads=1
```

These tests cover contracts and storage behavior. A quality claim also
needs fixed inputs, reviewed evidence and the appropriate end-to-end comparison.
