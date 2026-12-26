# Logging

How this service logs, what an operator can turn up or down, and how to follow
one request across the stream.

Related decisions: [ADR-0078][adr-0078] (the line format), [ADR-0079][adr-0079]
(the level policy), [ADR-0080][adr-0080] (one request identity), [ADR-0081][adr-0081]
(operation names). This page is the operator's contract for all four.

[adr-0078]: ../adr/0078-human-readable-logging-on-tracing.md
[adr-0079]: ../adr/0079-log-level-policy.md
[adr-0080]: ../adr/0080-one-request-identity.md
[adr-0081]: ../adr/0081-operation-naming-contract.md

## Where events go

Events are written to **stderr** — or to `MEMORY_LOG_FILE` when set — one event
per line. Under the stdio transport stdout carries MCP protocol framing, so
nothing is ever written there. The sink, format and colour are read once, when
the subscriber is installed at startup.

## Offline upgrade events

For either `agent-upgrade` binary set `MEMORY_LOG_FORMAT=json` and
`RUST_LOG=info`. Use a protected log outside all database and run directories.
Keep stdout for the machine-readable result. The application emits
`op=schema.agent_upgrade`. Filter on that operation and the random `run_id`
to exclude storage-engine messages and other runs.

```sh
jq -c 'select(.op=="schema.agent_upgrade") |
  {run_id,action,step,phase,status,tenant_index,tenant_count,checkpoint,
   mapped_rows,previous_phase,previous_phase_ms,phase_ms,duration_ms,reason,error_code}' upgrade.ndjson
```

- `action` is the CLI command. `step` identifies work inside `prepare`.
  `phase` locates a failure within that step. For a versioned registry or memory
  migration it names the packaged SurrealQL script. The next `STARTED` event gives
  the preceding phase and elapsed milliseconds. `duration_ms` covers the run.
- `tenant_index` is the one-based position in the inspected tenant list.
  Zero means no tenant has been selected for this phase. Use the protected
  manifest for binding reconciliation. Events omit raw namespace names.
- `COMMITTED` follows a successful mapping transaction. `checkpoint` counts
  completed page transactions and `mapped_rows` counts their input rows in
  this invocation, including rehearsal and idempotence passes. Neither is a
  unique record count or a resume token. Durable recovery uses the on-disk journal.
- `COMPLETED` means a single maintenance command succeeded. `READY` means
  offline preparation passed. Errors include a stable `error_code`, a safe
  `reason` and recovery guidance. Retain the last event even when no JSON
  report was written. A killed process may leave only a partial stream.

| Reason or phase | Operator check |
| --- | --- |
| `configuration`, `validate_config` | Check the selected build profile, storage and authentication settings. |
| `store_missing`, `source_locked`, `invalid_destination` | Confirm the stopped store, all writer locks and a fresh sibling directory. |
| `manifest_missing`, `manifest_invalid`, `manifest_unreadable` | Restore the correct protected report and check permissions. |
| `copy_failed`, `report_write_failed` | Check free space and permissions. Discard no original data. Use a fresh run after diagnosis. |
| `checkpoint_mismatch`, `inventory_mismatch`, `protected_records_changed` | Reconcile the input, binary, report and copy before retrying. Never edit the journal. |
| `orphaned_identity`, `revision_ledger_mismatch`, `withdrawal_audit_mismatch`, `recall_mismatch` | Keep traffic closed and compare the affected binding against the backup. |
| `mapping_transaction_failed` | Check the last confirmed page, correct the fault and follow the reported status. |

See [preparation and recovery](RESTORE_DRILL.md#automatic-offline-preparation).
Keep raw errors, memory text, identifiers, paths and credentials out of incident reports.

## Levels (ADR-0079)

| Level | Use |
|---|---|
| `ERROR` | A failed unit of work, a risk to integrity, a failure after retries, loss of readiness. |
| `WARN` | Handled but unexpected; degraded; a client refusal (4xx class). |
| `INFO` | A business event or a state change. |
| `DEBUG` | Diagnostics, off by default. |
| `TRACE` | Fine-grained flow, opted into by name. Anything repetitive is a metric. |

A failure's level is decided by its error class, not its call site:
`MemoryError::log_level()` maps storage, transience, configuration and
unavailability to `ERROR`, and refusals (not-found, validation, conflict,
budget, model-not-ready, auth) to `WARN`.

## Operation names (ADR-0081)

Every event carries `op = <namespace>` or `op = <namespace>.<event>`. The
namespace is one of a pinned, closed registry (`OP_NAMESPACES` in
`crates/memory-mcp/src/logging.rs`):

```
assemble_context  app_command  cache  config  control  db  embedding  explain
extract  fs_watch  graph  http  ingest  invalidate  knowledge  lifecycle  main
ner  oidc  open_app  reembed  resolve  schema  triple_extraction
```

A bare name (`extract`) is the namespace with an implicit default event. The
first segment is what `RUST_LOG=<namespace>=<level>` selects, so a name outside
the registry is a filter key no directive can reach. A source lint
(`every_emitted_operation_names_a_registered_namespace`) asserts every emitted
`op` names a registered namespace.

### Renamed keys

Eight names were conformed to the registry. A saved query or dashboard naming an
old spelling must be updated:

| Old | New |
|---|---|
| `startup` | `main.config` |
| `startup.version_probe_failed` | `main.version_probe_failed` |
| `startup.versions` | `main.versions` |
| `model_loader` | `embedding.model_loader` |
| `dimension_override_mismatch` | `embedding.dimension_override_mismatch` |
| `cosine_similarity.dimension_mismatch` | `embedding.cosine_similarity_mismatch` |
| `extract_from_episode.start` | `extract.from_episode.start` |
| `extract_from_episode.done` | `extract.from_episode.done` |

### Renamed fields

Two field spellings were consolidated, so a saved query or dashboard that named
an old one must be updated:

| Old | New |
|---|---|
| `detail` | `error` |
| a duration nested under `args` | `duration_ms`, top-level |

## Fields

- `op` — the operation name (above).
- `error` — the one producer-side name for error text. Before an event leaves
  the service logger, its free-text value is replaced with `[redacted]`; keep a
  stable, content-free `error_code` beside it when operators need the failure
  class. `reason` remains a bounded machine label for a closed branch (for
  example `http.auth.rejected` carries `reason=rate_limited`).
- `request_id` — the correlation id (below), rendered by the formatter.
- `duration_ms` — top-level only, never nested under `args`.
- `args`, `result` — the operation's inputs and outcome.

The shared logger sanitizes these field names before handing map events to
`tracing`, then sanitizes again at both text and JSON renderers (including
nested `args` and foreign dependency fields): `content`, query/input/prompt,
path/URL/URI, source identifiers and types, caller tags, memory record IDs,
entity names and aliases, credentials, and free-text errors/messages. The
field remains present as `[redacted]`; `op`, `request_id`, `error_code`,
counters and timing remain available. New fields carrying user data need an
explicit safe encoding before they are emitted; this name-based boundary is
defense in depth, not arbitrary-secret detection.

Query analytics use separate storage. `QUERY_LOGGING_ENABLED` defaults
to `false`. Enabling it lets the internal [context assembler](../../crates/memory-mcp/src/memory/retrieval/logging.rs)
store raw queries in `query_log` for the configured retention period.
Review retention before enabling it. The `assemble_context` event name
identifies the internal operation. See the [v3 agent tools](../../README.md#mcp-tools)
for the current public surface.

## HTTP startup memory diagnostics

The HTTP profile emits `op=http.startup_memory` at six fixed phase boundaries:
`config_resolved`, `deployment_policy_resolved`, `store_connected`,
`state_assembled`, `upkeep_started`, and `router_built`. Each event includes
`rss_bytes`, `swap_bytes`, `hwm_bytes`, and `heap_bytes`. A missing platform
reading is JSON `null`, not zero. These one-off DEBUG events help locate
startup peaks; they are below the default `info` level, so an operator reading
them runs `RUST_LOG=debug`. They are not a time series and do not replace the
controlled process sampler. `upkeep_started` marks that the upkeep task was
spawned; it does not synchronize with the task's first poll.

At startup, `op=http.glibc_tunables` reports the process environment values for
`MALLOC_ARENA_MAX`, `MALLOC_MMAP_THRESHOLD_`, and `MALLOC_TRIM_THRESHOLD_` under
the fields `malloc_arena_max`, `malloc_mmap_threshold`, and
`malloc_trim_threshold`, plus `allocator_summary`. An `unset` value means glibc
uses its own default; it does not mean a numeric zero. The summary is
`mallinfo2` accounting when glibc is available and an explicit unavailable
message on other platforms. It is a DEBUG event, like the memory markers
above.

## Configuration

| Variable | Meaning |
|---|---|
| `RUST_LOG` | Level and per-subsystem directives. A bare level sets the default (`info`); `prefix=level` sets a subsystem. The most specific prefix wins. |
| `MEMORY_LOG_FORMAT` | `text` (default, human-readable, one line per event) or `json` (NDJSON, one object per event). |
| `MEMORY_LOG_COLOR` | `always`, `never`, or anything else for auto (colour only on a colour-capable terminal, and never for a file sink). `NO_COLOR` set and non-empty disables colour. |
| `MEMORY_LOG_TARGETS` | Third-party `tracing` targets to raise, comma-separated `target=level`. Quiet by default; can never drop this service's own events. |
| `MEMORY_LOG_FILE` | Append the stream to this file instead of stderr. A blank value means "unset". |

`RUST_LOG` examples:

```
RUST_LOG=info                       # default
RUST_LOG=extract=debug              # one subsystem
RUST_LOG=http=error,info            # quiet the HTTP surface, keep the rest
RUST_LOG=fs_watch=trace,http=debug  # two subsystems, the most specific rule wins
```

## Following one request

Every unit of work carries a correlation id. In the HTTP profile it is the
request's `x-request-id` (honoured when supplied, minted otherwise) and is
advertised back on the response; in the stdio profile it is a per-call
`req_NNNN`. The formatter stamps the ambient id onto every event that does not
carry its own, so each line of one request — the access log line, a tool line, a
downstream warning — reads with the same `req=` and follows with a single
filter:

```bash
grep 'req=<id>' memory-mcp.log
```

The HTTP response echoes the id on `x-request-id`, and a control-plane error
envelope carries it as `correlation_id` — a client quoting either names the same
value the log line shows.

For a slow or failed `recall`, follow the same ID to
`db.execute_query.slow` or `db.execute_query.error`. Recall stages report
the error code and elapsed time at the error's log level. Terminal
timeouts use `error_code=database_timeout` even outside recall.
The migration runner emits `schema.init.error` only if the upgrade
fails after replay handling and schema checks. A handled conflict
does not imply an outage. These error events omit SQL, bindings, error
text and namespace. See the
[stage guide](RETRIEVAL_QUALITY.md#database-pressure) for `recall_stage`,
the shared deadline and the corresponding latency summary.

For HTTP 503 with `admission capacity exhausted`, look up
`http.admission.request_refused` or `http.admission.subscription_refused`
by the same ID. The [two gate counters](RETRIEVAL_QUALITY.md#small-host-profile)
count requests refused before tool dispatch.

## How events are emitted

Three facades, one pipeline:

- `StdoutLogger::log(event, level)` (with `StdoutLogger::from_env()`) — the
  per-instance logger, filtered by its own `RUST_LOG` directives.
- `memory_mcp::logging::emit(event, level)` — a process-level facade for
  producers that hold no logger (a slice of fields, a bound map).
- native `tracing` (`tracing::warn!(target: LOG_TARGET, op = …, …)`) — rendered
  by the same formatter.

## Live smoke check

```bash
# HTTP profile: run at the default level, ingest once, and confirm the tool
# line and the access line share a `req`.
RUST_LOG=info cargo run --features streamable-http --bin memory_mcp_http
# … POST a tools/call ingest; `op=ingest.done` and `op=http.request` carry the
#   same `req=<uuid>`.

# stdio profile: a direct call mints its own id.
cargo run -- serve
# … ingest; the line carries `req=req_NNNN`.
```

## OIDC provider transitions

`op=oidc.provider.state_changed` reports bounded `component`, `state`, `reason`, optional HTTP `status` and `retry_after_secs`. Degradation transitions use WARN, recovery uses INFO, and repeated unchanged states use DEBUG. Components are `metadata`, `jwks`, `token`; no provider response bodies or credentials are logged. A fresh JWKS can continue serving while a refresh failure is reported: inspect both cache health and retry state. Correlate authentication refusals with the ambient `request_id`.

`memory_oidc_provider_ready{component="metadata|jwks"}` is a 0/1 gauge; JWKS becomes zero at expiry even without traffic. `memory_oidc_provider_requests_total{stage="discovery|jwks|token",outcome="success|unavailable|invalid_response|refused"}` counts actual outbound attempts. Disabled OIDC emits neither family. See [observability](../../observability/README.md).
