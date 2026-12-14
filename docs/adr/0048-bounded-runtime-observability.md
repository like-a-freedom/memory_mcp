# ADR-0048: Bounded runtime observability and artifact-backed evaluation

## Status

Accepted — 2026-08-23, audit remediation wave 3.

## Context

The server already has an optional Prometheus listener and claim-reconciliation
metrics. The remaining runtime paths expose useful structured logs, but they do
not provide a coherent low-cardinality view of operation volume, latency, or
result counts. This makes it difficult to answer basic operational questions
such as whether retrieval is slow, whether failures are increasing, or how much
structured memory an extraction produced.

The evaluation harness is different from the server runtime. It is a bounded,
batch process whose durable JSON artifact already records run duration, per-case
duration, suite quality metrics, pass/quality-failed/invalid counts, gates, and
capacity measurements. Emitting those values as Prometheus labels would create
ephemeral series and would make the artifact less useful as the reproducible
source of truth.

ADR-0005 also requires that unbounded identifiers never become Prometheus
labels. Operation metrics therefore need a closed vocabulary for operations,
outcomes, and result kinds.

## Decision

Add three generic, server-side metric families in `observability`:

- `memory_operation_calls_total{operation,outcome}` — invocation count;
- `memory_operation_duration_seconds{operation,outcome}` — operation latency;
- `memory_operation_results_total{operation,result}` — bounded result counts.

The operation vocabulary covers the six canonical tools and lifecycle
maintenance operations. The outcome vocabulary is `success` or `error`; the
result vocabulary is a fixed set of domain output kinds such as `episodes`,
`entities`, `facts`, `items`, `warnings`, and `invalidations`. Unknown values
collapse to `other`. No namespace, project, source, episode, fact, entity,
claim, relation, request, or job identifier may be a label.

Instrumentation lives at protocol-agnostic tool boundaries, so MCP and one-shot
CLI calls share the same counters without duplicating business logic. Lifecycle
service methods use the same operation recorder so CLI, MCP Apps, and background
maintenance callers observe the same domain operation where applicable. The
existing `memory_claim_*` families remain owned by claim telemetry and retain
their specialized bounded labels.

The evaluation harness keeps its current artifact contract as the canonical
batch observability surface. Its existing run/case durations, suite summaries,
quality metrics, gates, and capacity metrics are documented rather than
exported through the server Prometheus recorder.

### HTTP-profile memory diagnostics amendment (2026-10-12)

The HTTP profile has bounded owner gauges and adds six Linux/glibc allocator
gauges for diagnosis of a process-footprint incident. `mallinfo2` reports aggregate
non-mmap arena accounting and mmap allocations; `/proc/self/maps` supplies the
virtual extent of the `[heap]` mapping. These are not RSS, swap, cgroup memory,
or proof of allocator retention. Missing platform readings stay absent rather
than becoming zero. The six allocator families carry no labels and are refreshed
by the existing upkeep task; they do not justify exporting per-tenant or
request-level series.

HTTP startup logs separately record process RSS, swap and high-water mark at
fixed startup boundaries. The optional heap-dump route is default-off and
requires the local-admin surface. Neither is a continuous metric family.

### HTTP maintenance-session pool amendment (2026-10-14)

The bounded namespace-bound maintenance-client pool exports eight families:

| Family | Type | Labels | Meaning |
| --- | --- | --- | --- |
| `memory_http_maintenance_events_total` | Counter | `category`, `event`, `outcome` | Scheduler dispatch lifecycle. Categories are `provisioning`, `deletion_recovery`, `task_dispatch`, `runtime_eviction`, `app_session_cleanup`, `physical_cleanup`, `subscription_outbox`, `usage_reconcile`, `registry_namespace_audit`, `registry_rate_bucket_cleanup`, `embedding_backfill`, `lifecycle_decay`, and `lifecycle_archival`; events are `scheduled`, `skipped`, and `executed`; outcomes are `none`, `cadence`, `runtime_shutdown`, `ok`, `degraded`, and `error`. Unknown values collapse to `other`. |
| `memory_http_maintenance_sessions` | Gauge | none | Resident namespace-bound sessions, including binds in progress. |
| `memory_http_maintenance_bindings` | Gauge | none | Binds currently in progress; this is a subset of resident sessions. |
| `memory_http_maintenance_active_leases` | Gauge | none | Active operations pinning resident sessions. |
| `memory_http_maintenance_metadata_bytes` | Gauge | none | Owner-accounted key and slot metadata only. It excludes the SurrealDB SDK client, socket buffers, allocator retention, RSS, and cgroup memory. |
| `memory_http_maintenance_binds_total` | Counter | none | Bind attempts since registry composition. |
| `memory_http_maintenance_reuse_total` | Counter | none | Acquisitions served by an existing bound session. |
| `memory_http_maintenance_evictions_total` | Counter | none | Sessions retired by TTL, capacity pressure, invalidation, or shutdown. |

The three pool counters use process-owned monotonically increasing values and
are exported as absolute counter snapshots; they reset when the process
restarts. The four gauges are current levels refreshed with the existing HTTP
memory upkeep snapshot. Only the scheduler-events family has labels, and its
vocabulary is closed in the recorder and covered by the bounded-label tests.
The Grafana dashboard and scrape-contract checks must include these names and
must not infer total process memory from `memory_http_maintenance_metadata_bytes`.

The runtime profile determines how the recorder is installed: HTTP's
`streamable-http` profile installs the recorder for its `/metrics` route;
stdio/local builds make metric calls no-ops without the `prometheus` feature and
open a separate listener only when `MEMORY_PROMETHEUS_LISTEN_ADDR` is set.

### Three-tool HTTP amendment (2026-12-14)

The six-operation vocabulary above remains useful for operator and maintenance
work. The [agent contract](0087-minimal-agent-memory-interface.md) requires
separate units. A dispatch can return a task handle, an item receipt can be
replayed, and a recall page can expose several overlapping limitations.
Renaming ingest or counting scheduler ticks would conflate those events.

Use the [bounded agent families](../../observability/README.md#agent-dashboards).
Record dispatch outcomes and authorized evidence at the MCP boundary, new
observations at commit, and durable work at creation, worker execution and
successful terminal transition. Exclude pre-dispatch refusals from tool calls. Count HTTP grant
denials separately for the three recognized agent tools. Keep missing signals distinguishable from measured zero.
A gauge stamped by one lifecycle pass cannot describe the inventory of all
SurrealDB namespaces.

The [source-grounded outcome gate](../superpowers/specs/2026-11-29-source-grounded-memory-outcomes-design.md)
distinguishes available evidence from the answer an external agent produces.
Production counts cannot establish correctness or prove a gain from reducing
the tool catalog. Retain the [historical measurement limits](../performance/extract-quality-production-observation-2026-11-25.md)
when comparing releases.

## Consequences

### Positive

- Operators get bounded volume, latency, result, and selected resource-owner
  metrics for the runtime paths that matter to memory quality and capacity.
- MCP and CLI adapters cannot drift in their instrumentation because they share
  protocol-agnostic tool functions.
- Evaluation remains reproducible and artifact-based instead of depending on a
  live metrics backend.
- The existing claim telemetry and cardinality guard remain intact.

### Negative

- The generic operation metrics intentionally do not identify individual
  requests or records; those details remain in structured logs and traces.
- Result counts are only emitted where the operation produces a bounded,
  decision-useful quantity. They are not a replacement for database capacity
  inspection.
- A future public metric family or label must update this ADR, its bounded
  vocabulary tests, and the corresponding dashboard and scrape contract.

## Alternatives considered

### Export all evaluation metrics to Prometheus

Rejected: evaluation runs are short-lived and already produce versioned JSON
artifacts with provenance, fingerprints, gates, and case evidence. Prometheus
would add no durable value and would risk cardinality and semantic drift.

### Instrument storage methods individually

Rejected: storage-level instrumentation would double-count one logical request
across multiple queries and couple operational metrics to persistence details.

### Add identifiers as labels for debugging

Rejected by ADR-0005: identifiers are unbounded. Structured logs retain the
request and record context needed for individual diagnosis.
