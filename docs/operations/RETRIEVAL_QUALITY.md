# Check a missing or incomplete recall result

For a v3 agent, start with [`recall`](../../skills/memory-recall/SKILL.md).
Check the credential's catalog and read grant. Record the server version,
result counts, coverage and limitation codes. Keep raw memory, private
queries, tokens and credentials out of diagnostics.

| Observation | Next check |
| --- | --- |
| `invalid_arguments` on `hints` | Send a non-empty string, e.g. `{"hints":"garden inspection"}`. Omit `include_partial` |
| `database_timeout` | Check [database pressure](#database-pressure). Narrow the selection before another read |
| `unavailable` | Correlate the failure with server logs. This code alone cannot identify the cause |
| Empty result | Verify required names, codes and values. Move optional words to `hints`. If all clues are optional, use `hints` alone |
| Only partial matches or `search_hints` | Inspect the actual source for each condition. A lead can omit a required detail |
| Many long items | Scan with `detail: "overview"` and reopen selected `ids` at full detail. Check quotes, attribution and conflicts |
| More pages | Send `cursor` alone. With `selection_limit`, narrow the request or split the time window |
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
A successful recall database
operation taking at least one second emits `db.execute_query.slow` at WARN.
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

### Reproduce locally

Use Python 3.11+ and a local Docker engine with the pinned SurrealDB 4.1.0 image cached.
The [pressure check](../../scripts/check_recall_pressure.py) runs the supplied
stdio binary against a disposable SurrealKV container. It accepts no database
URL. It seeds 576 synthetic observations of about 48 KiB each with 2 GiB
available, restarts the database with two CPUs and the requested memory limit,
and disables container swap for the read phase.

```sh
cargo gc build --locked -p memory_mcp --bin memory_mcp
python3 -B scripts/check_recall_pressure.py target/debug/memory_mcp
python3 -B scripts/check_recall_pressure.py target/debug/memory_mcp --clients 4
python3 -B scripts/check_recall_pressure.py target/debug/memory_mcp --clients 8 --memory-mib 512
python3 -B scripts/check_recall_pressure.py target/debug/memory_mcp --clients 8 --scale 2 --mixed-rounds 8 --concurrent-start
```

The oldest source has the strongest evidence. Check that it ranks first for
broad clues, a strict miss with fallback, and a required identifier.
An absent topic must return an empty page. Single-case waves also exercise
a common mandatory subject, an optional numeric literal and a long query
where most rows match just one descriptor.
By default clients initialize one at a time, then issue
each wave together against the same database. The check compares ordered
content hashes, reports each latency in ms and samples Docker after each wave.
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
catalog. Compare ordered hashes with a fresh run before comparing times.
Seed time includes process startup and all writes.

[Migration 076](../../crates/memory-mcp/migrations/076_episode_fts_length.surql)
adds an optional analyzer token count. It neither rewrites old episodes nor
rebuilds the index. Reads compute missing counts on demand without persisting
them. New writes and ordinary updates compute the count in SurrealDB, including
metadata-only updates. Expect little benefit on an untouched history. No manual
backfill is required. Earlier migrations retain their own upgrade requirements.

For isolated 4.1.0 experiments, vary one parameter at a time. The optional
`--scan-batch-kib` targets decoded scan batches and `--transaction-cache-size`
limits entries per transaction. Both apply only to the disposable container,
including seeding. Leave both unset when measuring the default server.
See [query plans and load results](../performance/RECALL_PRESSURE.md).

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
