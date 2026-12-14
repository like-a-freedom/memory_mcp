# HTTP observability for the three agent operations

Implemented locally, 2026-12-14. Production rollout pending. This is independent of the observation metadata cutover.
No MCP contract, storage migration or evaluation harness change is required.
Keep [ADR-0048](../../adr/0048-bounded-runtime-observability.md) and
[ADR-0070](../../adr/0070-observability-checkers-through-cargo.md).

## Evidence and scope

Reviewed master at `2bb8a012` and a read-only production scrape of v3.0.0.
The [bundle](../../../observability/README.md) contains 42 recording rules,
18 alerts, 22 product and 52 technical panels inside Grafana rows, including
explanatory panels. HTTP, authentication, runtime pressure, maintenance,
claim processing and the last-write clock have useful signals. Keep them.
The scrape proves exposition. It does not establish that a remote collector
loads rules or that notifications arrive.

- One cumulative sample contained 1,426 HTTP requests, including 1,117 to
  the metrics endpoint and 282 to the MCP endpoint. All 10 observed 5xx
  responses belonged to MCP. The ratios 0.70% and 3.55% illustrate the
  denominator problem. Neither estimates a 30-day SLO or failed tool calls.
- The [operation allowlist](../../../crates/memory-mcp/src/observability.rs)
  and [lifecycle rules](../../../observability/recording_rules.yml) count
  older operations. No operation series appeared in that production sample.
  [Agent handlers](../../../crates/memory-mcp/src/mcp/handlers/agent.rs)
  return structured failures, mixed receipts and successful results through
  the same HTTP route. The last-write clock advances on a successful
  [item transaction](../../../crates/memory-mcp/src/memory/episode_store/writes.rs).
  It does not distinguish tenants, retries, rejection or backlog.
- [Durable remember](../../../crates/memory-mcp/src/http/tasks/scheduler/remember.rs)
  can retry inside a task. A scheduler tick proves neither progress nor
  delivery. The result of creating a task is not a storage receipt.
- [Alerts](../../../observability/alerts.yml) currently include scrapes in
  traffic and error budget calculations. A healthy scrape can mask idle
  traffic. NoIngestActivity can fire during valid v3 writes. KnowledgeStale,
  WriteOnlyArchive and IngestFailureRate cannot diagnose v3 reliably.

## Verification ledger

- [x] Read-only VictoriaMetrics and Grafana checks verified the prefix, target,
  current recording series, firing legacy alert and data source for both dashboards.
  See [baseline and response](../../../observability/README.md#rollout-and-rollback).
- [x] Local HTTP and exporter regression tests cover prefixed scrapes, active
  request lifetime, a rejected grant, mixed writes, replay, read selectors,
  withdrawals, repeated polling, requeue, duplicate task submission and cancellation.
- [x] Synthetic rule tests cover idle, missing, down, reset, low traffic,
  stalled workers, firing and recovery. No global age is inferred from the
  scheduler's bounded rotating batch of at most 100 tenants.
- [ ] After deployment, measure overhead, check new series and rendered panels
  against approved traffic, then confirm notification delivery with approval.

## Rollout and acceptance

### 1. P0 — Make the HTTP denominator explicit

- [x] Start with rule tests for scrapes alone, health checks alone, missing
  target, down target, mixed 2xx/4xx/5xx, proxy prefix, missing samples,
  counter reset, idle traffic and two instances. Include both /mcp and
  /memory/mcp. Keep all-route transport diagnostics.
- [x] Define matched MCP traffic separately from console, auth, metrics and
  probes. Reuse a single selector across short and long windows. Display
  4xx separately. Define exactly which requests are eligible for the
  existing 99.9% objective before switching its denominator. Compare old
  and new series side by side. Do not splice their historical budgets.
- [x] Separate scrape failure, missing target and absent user traffic.
  Low-volume personal installations may be idle indefinitely. Keep idle
  warnings opt-in. Track collector failure outside that collector.
- [ ] Verify the effective target, prefix, evaluator, dashboard datasource
  and a test notification at the deployment. The repository alone cannot
  prove these. Do not send an external test without approval.

### 2. P0 — Count requests, durable work and receipts independently

- [x] First exercise a real HTTP session and scrape before/after deltas.
  Include protocol errors, validation, grants, cancellation, a mixed
  batch, retry of the same key, task retry and duplicate result polling.
- [x] Record one bounded call count and duration per dispatched agent call
  by tool and outcome. Separate task acceptance from terminal outcome.
  Keep parse failures and refusals distinct from server failures. Leave
  operator metrics intact. Do not infer the tool name from arbitrary input.
- [x] For remember, report returned stored/rejected/unfinished positions
  and warnings. Count new source commits only at the successful mutation
  boundary. A replay may return a stored receipt and must add zero commits.
  Count task outcomes at the winning state transition, never on result
  polling. Process counters remain operational estimates, not an audit log.
- [x] For retract, report retracted/already_retracted/unavailable. Preserve
  the indistinguishability of hidden and missing targets. No reason text.
- [x] Keep dimensions finite. No IDs, namespace names, credentials, text,
  raw errors, URLs, query strings, snapshot handles or arbitrary labels.
  Test bounded series count with varied callers. Use the existing exporter.
  Do not add a per-scrape namespace scan or a synchronous database read.

### 3. P1 — Expose evidence delivery and task progress

- [x] Record recall by query/IDs/cursor at the final authorized response.
  Distinguish initial selections from continuation pages. Measure empty
  successful searches, unavailable positions, returned evidence, conflicts,
  incomplete citations, truncated pages and invalid cursors separately.
  Use one numerator per affected response for ratios. A response may
  carry multiple limitations. Never sum them to count partial responses.
- [x] Inspect `source_read` and the query path before interpreting coverage.
  Addressed reads currently start with `unversioned_sources`. Split by
  selector and limitation. Do not page on partial or empty results alone.
  A visible conflict can be exactly the right answer. Avoid using mention
  counts, extracted fact volume or recall/capture ratio as accuracy.
- [x] For durable tasks track acceptance, terminal status, retry and time
  to completion. Dispatch age is sampled only when work starts.
- [ ] Deferred until all namespaces can be covered. Derive oldest pending age only from bounded authoritative
  scheduler data with an explicit sampling timestamp. Never present the
  last visited namespace as a global gauge. Test a stalled queue while the
  scheduler itself is healthy and consecutive successful retries.
- [x] Keep existing summary quantiles local or explicitly label worst
  instance. Use histograms only if an aggregate latency objective needs
  one. Measure cardinality first. See [Prometheus guidance](https://prometheus.io/docs/practices/histograms/).

### 4. P1 — Replace misleading panels and alerts

- [x] Regenerate both dashboards from build_dashboards.py. Put calls,
  errors, duration, task age and scrape health first on Technical.
  Put committed observations, returned receipts, accessible evidence,
  limitations, conflicts and withdrawals first on Product. Keep claim and
  extraction diagnostics grouped as pipeline details.
- [ ] Shadow new rules before changing alert routing. Replace v2 traffic
  selectors in the four alerts identified above. Alert on sustained
  server-attributable failures or stuck work with active demand.
  Do not alert on a lack of new commits during pure replay. Calibrate
  thresholds on actual volume. Give each page an owner and runbook action.
- [x] Add [promtool rule tests](https://prometheus.io/docs/prometheus/latest/configuration/unit_testing_rules/)
  alongside the lightweight xtask checks. Verify syntax, expected values,
  firing and recovery. Keep instrumented HTTP tests scoped. No extra
  release matrix. Compare a known synthetic request sequence against
  exported samples, recorded values and rendered panels before cutover (deployment check above).

### 5. P2 — Investigate only measured bottlenecks

- [ ] If end-to-end timings warrant it, break down queue, storage, search
  and serialization time. Reuse existing bounded stage instrumentation.
  Use infrastructure metrics for CPU, RSS, disk and database availability.
- [x] Keep correctness, recall@k and citation fidelity in separately
  versioned offline evaluation with known answers. No production prompt
  capture, LLM judge, new MCP tool or eval-harness work in this plan.

Roll back dashboards and rules independently of binaries. During a mixed
deployment mark missing telemetry as unavailable. Never silently substitute
zero for a version that does not emit the signal. Release after verifying
old consumers, metrics overhead and the absence of sensitive labels.
