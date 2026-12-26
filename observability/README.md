# Observability

For the `streamable-http` deployment, start with the question you need to answer.

| Question | Open first | Follow up |
| --- | --- | --- |
| Can I trust the data? | Technical → Scrape status | Collection and releases, then the selected data source and instance |
| Are clients seeing failures or delays? | Technical → Service health | Availability for the MCP budget, Tool failures for application errors, Remember workers for durable work |
| What did agents accomplish? | Product → Agent activity | Compare calls, new writes and item receipts. Inspect rejections and warnings in Remember. Replays can repeat receipts |
| What did recall return? | Product → Search pages and With results | Check search mode, result limits, payload size, IDs and continuations separately |
| What is under pressure? | Technical → Peak in flight | Runtime refusals, body limits, reservations, caches, embedding and allocator accounting |
| Is the scheduler progressing? | Technical → Schedulers and maintenance | Compare job age and failures on the affected instance with lifecycle cadence and pool occupancy |

Each dashboard opens on one overview. Expand a detail row to investigate.
The dashboard link retains the time range, source and selected instances.
[Audit findings and verification](AUDIT.md) explain the scope and limitations.

```
observability/
├── recording_rules.yml     54 rules in 10 groups
├── alerts.yml              19 alerts in 7 groups
├── prometheus.yml          scrape + rule_files, for Prometheus
├── vmagent/
│   ├── vmagent.yml         what to scrape, for vmagent
│   └── compose.yml         vmagent + VictoriaMetrics, one command
├── AUDIT.md                findings, design choices and validation
├── dashboards/
│   ├── technical.json      RED, for whoever is on call
│   └── product.json        for whoever owns the product
├── build_dashboards.py     regenerates the two JSON files
├── check_rules.py          every rule reads a metric and a label value that exist
├── check_alerts.py         every alert is routable and names a real metric
├── check_dashboards.py     every panel reads a real series, external selectors
                            fail closed, unused families require an explicit reason
└── tests/
    ├── agent.yml                  recording rules and alert transitions
    └── test_external_metrics.py  panel outcomes, layout and metric contracts
```

## Getting it running

The application needs no configuration for this to work — `/metrics` is on the
same router as everything else, and the recorder is installed by the
composition root. What ships here is the *other* half: the scrape
configuration, because a metric nothing collects is a metric nothing alerts
on, and the two configurations below are the shapes deployments actually run.

**vmagent + VictoriaMetrics** (the shape a multi-host deployment uses — the
collector scrapes and remote-writes, the store only stores):

```
docker compose -f compose.yaml -f observability/vmagent/compose.yml up -d
```

Both files on one compose project share a network, so the target in
`vmagent.yml` — `memory_mcp:8080`, the service name — resolves. Grafana reads
the result as a Prometheus-type data source at `http://localhost:8428`.

**A deployment under a path prefix serves the exposition under that prefix.**
The path of `MEMORY_MCP_HTTP_PUBLIC_BASE_URL` *is* the server's mount base, and
the router nests the whole app under it, so `https://host/memory` answers at
`/memory/metrics` and `/metrics` is a 404 there. Both shipped files state the base
path they assume, on a `# assumed_base_path: ""` line above `metrics_path`, and a
check in the crate (`scrape_path_matches_base_path`) fails when the two disagree —
a prefixed deployment edits both lines together.

To run the collector stack on its own, against a service on the host, the
compose project directory becomes the collector file's own directory and the
config path has to be named relative to it:

```
VMAGENT_CONFIG=./vmagent.yml docker compose -f observability/vmagent/compose.yml up -d
```

Compose resolves a relative bind source against the *project* directory, which
is the directory of the first `-f` file — not the directory of the file the
mount is written in. That is why the mount takes the path as a variable: the
short `- src:dst:ro` form splits on `:` before interpolation runs and compose
then reads the variable as a volume *name* and refuses to start.

**Prometheus alone** (one host, one process):

```
prometheus --config.file=observability/prometheus.yml
```

`rule_files` paths resolve relative to the config file's own directory, so the
two above are named as siblings and Prometheus has to be pointed at this file
rather than at a copy of it elsewhere; its working directory does not matter. The bundled `compose.yaml` publishes
`8080`, which is what the scrape target points at; from outside that network it
is `localhost:8080` for a service on the host, or
`host.docker.internal:8080` for a container reaching the host.

Scrape at 15 s in both: the summary window is five minutes, so a shorter
interval buys resolution the window cannot hold, and a longer one misses the
spikes the quantiles are computed over. The HTTP process advances the exporter's
summary buckets every five seconds independently of scraping; `/metrics` is not
the clock that expires old observations. On shutdown, the process cancels and
joins this upkeep task alongside detached embedding work after the HTTP server
drain.

Import both JSON files with their existing UIDs. Choose a Prometheus-compatible
**Data source** and check that the job is `memory_mcp` and each target has an
`instance` label. The default is all instances and the last 24 hours. Select
one deployment per data source. Dashboard queries read raw series directly.

For file provisioning, pin both dashboards to the UID of the source that
returns `up{job="memory_mcp"}`. The plugin type alone cannot distinguish
multiple Prometheus-compatible sources. Run this on each upgrade with
`GRAFANA_DATASOURCE_UID` set to the verified UID from Grafana.

```sh
python3 observability/build_dashboards.py \
  --datasource-uid "${GRAFANA_DATASOURCE_UID:?set the Grafana source UID}" \
  --output-dir ./provisioned
```

Install the resulting `product.json` and `technical.json` under the filenames
used by your provider. These files omit the source selector, so a saved
`var-datasource` URL cannot override the binding. The instance filter remains
available. Check the loaded dashboard's instance query and panel targets
after provisioning. For individual Docker file mounts, confirm the container
sees the new bytes. If Grafana still serves the old version, an administrator
can reload dashboard providers with `POST /api/admin/provisioning/dashboards/reload`.
Copying the portable JSON from `dashboards/` over these
files restores the selector.

The supplied rules assume one deployment per evaluator. Scope the input
before using a shared store so unrelated environments cannot mask failures.
Prometheus evaluates both rule files. A vmagent installation needs an
evaluator such as vmalert for rules and alerts. Route notifications separately
through Alertmanager. The dashboard links in alerts are relative to Grafana
and use its `viewPanel=panel-<id>` format. Set the Grafana base URL and
appropriate data source in the notification integration.

To rebuild or check individual files, run the following from the repository root.

```
python3 observability/build_dashboards.py
python3 observability/check_rules.py
python3 observability/check_dashboards.py
python3 observability/check_alerts.py
python3 observability/tests/test_external_metrics.py
```

## External metric boundary

`node_exporter` reports host-level resources; cAdvisor reports container-level
resources. Neither source measures this process's `VmRSS`, `VmSwap`, or Rust
heap attribution. Process-level memory evidence must come from the controlled
Linux `xtask` sampler and workload protocol, not from host/container panels.

The secured VictoriaMetrics inventory has not verified safe external metric
families and selectors, so no external contract or exporter-backed dashboard
panels are checked in. The checker rejects external families until a verified
contract is supplied; synthetic unit fixtures validate that fail-closed
behavior but are not evidence about a live deployment. A direct exporter
access failure does not establish that a series is absent from VictoriaMetrics.

## Agent dashboards

**Technical** separates transport from agent and worker outcomes. An HTTP
success may contain a tool refusal or application error. Grant denials before
dispatch have their own counter. An interrupted future does not establish
that a write rolled back. The in-flight peak is a sampled per-process maximum.

**Product** separates agent activity from operator extraction, claims and
inventory. A call may contain multiple item positions. Several calls may
return the same receipt. A task may finish in a later window. Treat these
as related measurements with different units, never as a conversion funnel.
The search percentage is the share of query or hints pages containing at
least one available item. Preview or partial results count. Inspect
`search_hints`, `partial_matches_only`, `source_preview` and `selection_limit`
to understand the scope. Relevance and citation fidelity require judged examples.

| Exported family (prefix `memory_agent_`) | Interpretation |
|---|---|
| `calls_total`, `call_duration_seconds` | One dispatch and elapsed time per recognized tool. Accepted means a task handle was returned. Repeated submissions can return the same handle. |
| `scope_denials_total` | HTTP grant refusals by recognized agent tool before dispatch. Excludes unknown names and authentication failures. |
| `recall_payload_bytes` | UTF-8 bytes of the successful JSON text per selector, excluding transport framing. This measures context cost approximately, without counting tokens. |
| `commits_total` | Successful new observation transactions, excluding ledger replay. Process counters can miss an event across a crash. |
| `results_total` | Positions returned by tool and result, including replay. A warning can overlap stored. Retract keeps missing and hidden indistinguishable. |
| `recall_pages_total` | Successful pages by query, IDs or cursor. Divide each signal by `all` for the same selector. Signals overlap. `has_more` means a continuation was offered. Cursor reads cannot establish that the agent used a particular offer. Addressed reads can have `unversioned_sources` and partial coverage even when every item is accessible. |
| `task_enqueued_total` | New durable tasks only. A replay returning an existing handle does not increment this counter. |
| `task_attempts_total`, `task_dispatch_age_seconds` | Initial or subsequent worker execution and seconds since creation at dispatch. A stalled queue with no dispatch gives no new samples. |
| `tasks_total`, `task_duration_seconds` | Committed terminal transitions, including queued cancellation, and seconds since creation. Completed tasks may contain rejected positions. Repeated polling adds nothing. |

Counters use `increase` per series before aggregation. Stat and bar counts
cover the selected range. A trailing-hour chart uses overlapping windows
even when the dashboard range is shorter. Never add its points. End-of-range
gauges show the latest measurement at that time. A peak covers the whole range.

The HTTP router registers 123 bounded MCP traffic and agent counter series
per process with one mount path. The zero baseline makes a first event after the baseline scrape visible. Events before
the first sample, short-lived processes and old lazy counters can still be
missed. Latency observations are never synthesized. No tenant, source,
argument, credential or request identifier enters agent labels. Scraping
does not scan namespaces.

## Availability and response

The 30-day transport objective is 99.9%. Eligible requests are matched MCP
routes ending in `/mcp`, including `/memory/mcp`, with 2xx, 3xx or 5xx
outcomes. Only 5xx consumes budget. Report 4xx separately. No eligible
traffic means no ratio. This population includes protocol negotiation.
The legacy all-route ratio remains a comparison series. Start a fresh SLO
history when switching populations.

The memory operations owner handles pages. Use the technical dashboard and
request IDs in access logs. Keep raw prompts and credentials out of alerts.

- For HighErrorRate, SustainedErrorRate or ErrorBudgetBurn, compare short
  and long windows with actual request counts. Check upstream availability,
  the latest rollout and storage errors. At low volume one failure can be
  material. Both burn-rate pages require an estimated three or more
  server failures in their long window. The ratio and budget ticket
  include isolated errors. Configure ticket routing during calibration.
- RememberNoProgress indicates new durable work without observed terminal
  transitions. Verify scrape continuity, claims and lease renewals. A busy
  tenant can mask another tenant that stopped making progress. No oldest
  pending age is available from the scheduler's rotating tenant sample.
- For HighLatency or LatencyDegraded, compare the slowest MCP outcome and
  instance with dispatch and worker times. Check RuntimeRefusals against
  saturation and limits before increasing capacity.
- For ScrapeTargetDown check the configured prefix, network and readiness.
  For ScrapeTargetMissing check discovery, job naming and remote write.
  For ScrapePayloadMissing compare the returned payload with
  `memory_build_info` and check relabeling. Monitor the evaluator and
  collector externally. A single target disappearing from discovery
  while other targets remain requires a separate expected target inventory.
- For BackgroundJobsFailing inspect the instance and pass from the alert.
  A degraded pass updates the last-run timestamp even when some work fails.
  SchedulerStalled checks frequent passes after two hours. MaintenanceNotRunning
  allows 25 hours for daily work. Neither alert observes a never-started job.
- For OidcProviderUnavailable compare readiness with refresh outcomes in
  Sign-in and OIDC. Check the provider and cached metadata before rotating keys.
- AgentServerFailures and RememberWorkerFailures use provisional ticket
  thresholds of three failures over 15 minutes. Check grants, worker logs,
  scheduler progress and database health before replaying a keyed write.
  Empty pages, conflicts and unchanged commit counts alone are insufficient
  evidence of an incident.

## Rollout and rollback

1. Deploy instrumentation and load recording rules first. Compare the old
   and new ratios in shadow, including idle windows and a known sequence
   of approved calls. Check scrape cost, labels and evaluator errors.
2. Import both dashboards with the Prometheus-compatible data source.
   Keep the previous dashboards and rules for independent rollback.
3. Switch notification routing only after calibration and an approved
   delivery test. Replace the obsolete lease alert and check routing
   for the new scheduler, payload and OIDC tickets. The background age
   recording now preserves `instance` as well as `pass`.
   For rollback restore previous rules and dashboards as a pair.

On 2026-12-14 a read-only four-hour sample in VictoriaMetrics showed 963
scrapes under `/memory/metrics`, 46 successful MCP HTTP requests and
average target availability of 1. The old recall rule returned zero and
NoIngestActivity was firing. The HTTP counts cannot establish how many
agent writes or reads occurred. Both deployed Grafana dashboards pointed
at the same data source. A separate 24-hour query spanning both v2.1.4 and v3.0.0
reported 435 MCP 2xx, 11 4xx and 10 5xx. Those responses imply a 2.25%
eligible error fraction over that window only. This baseline predates the
new instrumentation.

A subsequent four-hour window filtered to `env="prod",job="memory_mcp"`
returned 960 build samples, all v3.0.0, 34 successful MCP HTTP requests
and 8,636 successful task scheduler passes. No operation-call, operation-stock
or agent series were returned. Neither scheduler passes nor HTTP requests
can recover the number of agent writes. Never join these windows into a
before/after estimate.

## Interpreting the metrics

Each of these is a place where the obvious query returns a number that is
plausible and wrong. Every one is also stated in the metric's own `# HELP`
line, which is where someone reading `/metrics` will meet it first.

**1. Every histogram is a summary, not buckets.** The Prometheus exporter
switches to `_bucket` exposition *process-wide* when buckets are configured,
which would cost every duration metric its quantile series — so buckets are
not configured. A scrape therefore carries `quantile="0.95"` lines, a `_sum`, and
a `_count`. There is no `le` label, and a panel or rule filtering on one
returns nothing at all.

The summary window is **five minutes**, configured explicitly. The exporter
defaults to three buckets of twenty seconds — about a minute — which is short
enough that a percentile decays to nothing within a minute of the last
request. A sustained regression would read as a series of spikes, and a long
one cannot be reconstructed at all because the observations behind it are gone.
A p95 maximum is the worst reported series. Quantiles cannot be combined
into a fleet percentile. Empty summary values are excluded from latency charts.

For slow `recall` requests, inspect `memory_pipeline_stage_duration_seconds`
with `operation="recall"` by instance and stage. Follow the first slow
database event for the same request ID in the logs. The
[recall runbook](../docs/operations/RETRIEVAL_QUALITY.md#database-pressure)
lists the stages and explains how to measure cgroup pressure without cAdvisor.

**2. `memory_operation_results_total` counts outputs.** The product
dashboard estimates output over the selected range. Reprocessing can count
the same input repeatedly. Use agent commits to measure new observations.

**3. `memory_operation_stock` and `memory_claim_relations_active` are levels.**
They are set rather than accumulated, so they are read as they stand. The
lifecycle dashboard's inventory used to go into a counter, which made the
metric the sum of every inventory ever read: opening the dashboard added the
size of the store, and its rate reported dashboard traffic rather than growth in
the data.

**4. `memory_claim_candidates_considered` must be read as a mean.** It is a
count, not a duration, so a quantile is useless: everything below the first
reported quantile collapses to zero, which makes "no candidates" and "a
handful" the same number. The mean is `_sum / _count`.

Its name deliberately does **not** end in `_count`. The exporter appends
`_count` to a summary's count line only when the name does not already end in
it, so a family named `…_candidate_count` keeps its count on the *bare* name —
the name its seven quantile lines carry — and a selector for the bare name
sums all eight series. That made the mean 0.14 where the answer was 4.0. A
test in the crate pins the name.

**5. `4xx` is not availability.** It is very often the service working
correctly: an unauthenticated request, a client sending a bad id. Folding it
into one "error" number makes a healthy service look broken, which is why the
traffic panel splits the two and the error ratio counts `5xx` alone.

**6. Scrapes are logged and excluded from traffic and saturation.**
The router supplies the mount prefix in the matched route. Older binaries
can include prefixed scrapes, so the MCP SLO also filters routes explicitly.

**7. `memory_http_requests_inflight` is mostly zero, correctly.** It is raised
when a request enters a handler and lowered when it leaves, so a scrape only
sees a value when it happened to land inside one — and `/metrics` itself never
raises it, for the reason above. A flat zero means "no request was in flight at
that instant", not "the server is idle". Read the trend across scrapes, never
one sample: a single non-zero is one request caught mid-flight, and a value that
*sticks* across consecutive scrapes is how many were in flight at once.

**8. `memory_knowledge_last_write_timestamp_seconds` is a timestamp.**
Subtract the latest reported timestamp from `time()` to get write age.
A restart can erase this in-process sample while stored knowledge persists.

**9. A label named `job` is the collector's, not the application's.** A scrape
attaches its own `job_name` to every series, so an exposition that also emits
`job` has it *renamed* to `exported_job` — with no error anywhere. Every
`by (job)` aggregation collapses to the single scrape target, every
`{job="lease"}` filter matches nothing, and the dashboards keep rendering: one
merged series where five were meant, and an alert that can never fire. The
background families therefore label their scheduler dimension **`pass`**, which
is what the code calls a run of one, and a test in the crate fails if any family
declares `job` again. Found by scraping a fixture — the panels looked correct
and were reading the wrong thing.

**10. `memory_auth_signins_total` counts arrivals, not users.** It carries no
label at all, deliberately: an account, subject or tenant label would make it a
disclosure rather than a traffic measure. So a first sign-up and a returning
user are the same number, and active users, activation and retention are not
derivable from it at all. Read it as "someone got in", and read the operation
counters for what they then did.

## Deliberate gaps

Things an operator might look for that are not here, and why.

**No continuous process RSS, CPU or uptime metrics.** The application does not
export those process-wide series. Host and container exporters own the host and
container views; duplicating those measurements here would create competing
copies. The HTTP profile does emit one-off process RSS/swap/high-water-mark
startup logs for phase attribution, and allocator accounting is the narrow
exception described below. The *Runtime and registry* row shows in-flight
requests alongside application refusals.

**Allocator attribution is the one process-memory exception.** Six
`memory_alloc_*` gauges report glibc's own accounting of this process's heap —
`mallinfo2`'s arena, live, free, mmap'd and releasable-top figures, plus the
`[heap]` mapping extent from `/proc/self/maps` — sampled on the same five-second
upkeep tick. They are not a second copy of cAdvisor: cAdvisor reports the
container's RSS, swap and working set, and none of those say *where inside the
process* the bytes went. `mallinfo2.arena`, `uordblks` and `fordblks` share
aggregate non-mmap arena scope; `[heap]` is only one virtual mapping and is not
resident memory. Do not
infer retention by comparing the `[heap]` extent directly with aggregate
in-use bytes, or assume all free arena bytes can be returned to the OS. Read
these beside RSS/swap and use allocator profiling to establish a cause. Off
Linux/glibc the families are absent rather than zero, because there is no
`mallinfo2` to read, and a zero would read as "the allocator holds nothing".

| Metric | Meaning |
| --- | --- |
| `memory_alloc_arena_bytes` | Total non-mmap memory in glibc arenas (`mallinfo2.arena`), free chunks included |
| `memory_alloc_in_use_bytes` | Allocated arena blocks (`mallinfo2.uordblks`) |
| `memory_alloc_free_bytes` | Bytes in free arena blocks (`mallinfo2.fordblks`); not all are necessarily reclaimable |
| `memory_alloc_mmap_bytes` | Large blocks that bypassed the arena (`mallinfo2.hblkhd`) |
| `memory_alloc_keepcost_bytes` | Main-arena top-chunk statistic (`mallinfo2.keepcost`), not a guaranteed `malloc_trim(0)` yield |
| `memory_alloc_heap_bytes` | Virtual width of the `[heap]` mapping in `/proc/self/maps`, not resident bytes |

**HTTP preflight and resource metrics.** `memory_http_preflight_body_bytes` is a
no-label summary of fully collected request bodies, including malformed JSON;
partial, refused, read-error and cancelled bodies are excluded.
`memory_http_preflight_refusals_total` counts only the closed reasons
`request_capacity`, `aggregate_byte_capacity` and `body_limit`.

The HTTP profile also samples preflight reservations, resident tenant runtimes,
cache-accounted bytes and process-wide background embedding task counts/bytes on
the existing five-second upkeep tick:

| Metric | Meaning |
| --- | --- |
| `memory_http_preflight_reserved_requests` | Body collectors currently holding a request reservation |
| `memory_http_preflight_reserved_bytes` | Bytes charged to the shared preflight budget; not exact resident body memory |
| `memory_http_tenant_runtime_count` | Ready or draining runtimes resident in the bounded pool |
| `memory_http_context_cache_accounted_bytes` | Context-cache owner estimates summed across resident runtimes |
| `memory_http_query_cache_accounted_bytes` | Query-cache owner estimates summed across resident runtimes |
| `memory_http_background_embedding_admitted_tasks` | Admitted tasks in the one process-wide embedding coordinator |
| `memory_http_background_embedding_running_tasks` | Currently running tasks in that coordinator |
| `memory_http_background_embedding_retained_bytes` | Input bytes retained by admitted tasks in that coordinator |

These are no-label gauges: they contain no tenant or cache payload identity, and
they cover only resources represented by those owners. They are not complete heap
accounting, process RSS, swap, or a proxy for either — the `memory_alloc_*`
gauges above are the closest thing here to heap accounting. Use the controlled
`xtask` process sampler and host/container exporters for the rest; do not add the
owner gauges together and call the result RSS.

**No per-tenant label.** A tenant label is unbounded in cardinality — it is one
series per tenant, forever. The tenant fingerprint is in the logs, which is
where a high-cardinality field belongs, and a log line can be read with the
fingerprint in hand.

**No active-user or session metric.** Counting them means identifying users,
and a metric carrying a user identifier is a disclosure rather than a
measurement. `memory_auth_signins_total` is as close as this metrics surface
gets: it counts sign-ins that completed, with no label, which answers "are
people arriving" and nothing about who they are, how often they come back, or
whether their first hour was worth anything.

**`up` is absent without a collector.** An independent evaluator can
detect absent targets. A failed collector cannot report its own outage.

**Filesystem ingestion is not on these dashboards at all.** It is the
stdio-only path: the HTTP profile refuses `MEMORY_INGESTION_INBOX` at startup,
and the HTTP binary never wires a watcher, so `memory_fs_watch_*` can never have
a series in a deployment these artifacts are deployed to. The families stay in
`DESCRIPTIONS` — a stdio build still records them for an operator who brings
their own Prometheus — and the seven names are listed in the checker with that
reason, rather than left as silent gaps. Knowledge arriving through the `ingest`
tool is a different path and is charted throughout.

**`memory_fs_watch_queue_depth` carries a second reason to stay unplotted.** It is
set once, at startup, from a recovery pass, and never updated again. It is a
snapshot of what was queued when the process started, not the queue as it is now,
and a backlog that has been growing for an hour is invisible in it. A panel
showing it would invite exactly the wrong conclusion.

**`memory_claim_relations_active` under-reports.** A series appears only after
its first write, so a schema with no relations of some outcome is absent from
the exposition rather than zero. A drop can reflect a restart or a
change in reporting processes. Inspect samples per process.

## When a panel is empty

1. Check **Scrape status** in Technical. Down means a failed scrape.
   Partial means a successful scrape without a build marker. No data means
   there is no matching target sample. Check the data source, job, instance,
   prefix and time range. No recording rule is needed to populate these panels.
2. Allow at least two scrapes for counter increases. The first event in a
   lazily created series may be invisible. For a known subset such as 5xx,
   only a measured parent series permits a fallback to zero.
3. Ratios require positive denominators. A search period with no pages has
   no percentage. A measured page without results contributes to a real 0%.
   Latency gaps occur when there are no positive observations in the window.
4. Confirm version and feature support. OIDC can be disabled. Allocator
   gauges require Linux/glibc. Operator activity and filesystem ingestion
   cannot be inferred from agent calls. Newly added flags have no history
   on older builds. Check the release timeline before comparing versions.

## Checking the configuration

Run the static checks and [Prometheus rule tests](https://prometheus.io/docs/prometheus/latest/configuration/unit_testing_rules/)
from the repository root with Python and PyYAML available. CI supplies the
pinned promtool executable. The gate regenerates JSON, checks layout and
links, parses the dashboard expressions and evaluates sample scenarios.
Omitting PROMTOOL skips the PromQL parser and execution tests.

```sh
PROMTOOL="$(command -v promtool)" cargo gc run --locked -p xtask -- check-observability
```

They also catch a metric nobody reads. `check_dashboards.py` fails when the
crate exports a family that no recording rule and no panel mentions — a metric
scraped on every request, stored forever, informing no one: a cost with no
benefit, and nothing in the pipeline notices. Seven families are in that position
and each is listed in the checker with its reason: the six
`memory_fs_watch_*` that record what the stdio-only watcher did, plus
`memory_fs_watch_queue_depth`, which additionally is set once at startup and
never updated, so a panel of it would draw a snapshot as if it were a queue.

Coverage is enforced in the crate as well, in the other direction. A family can
be declared, described, and never recorded — invisible from outside the process,
because the scrape looks healthy and the series simply is not there, so a panel
reading it shows *No data*, which is what an off subsystem looks like too. Two
tests between them drive every recorder, one serving a request through the HTTP
middleware and one calling the rest, and assert that each declared family is in
a real exposition. The second one found a family that had no named recorder at
all, which is why the registry's reconciliation counter has one now.

The checks also validate operation, result and recall signal filters using
the bounded vocabularies in the Rust recorder and telemetry handlers. That
one is quieter than a missing metric: `{operation="extrakt"}` parses, evaluates,
matches nothing, and renders an empty panel that looks exactly like a subsystem
that is off — with no name anywhere that could be wrong.

## Where the metrics are defined

`crates/memory-mcp/src/shared/observability.rs` holds every name, kind, unit and
description. It is the pure kernel — no metrics facade, no exporter — which is
what lets a bounded context say what a measurement means without acquiring
infrastructure, per ADR-0058.

That file is the reference to read when a number on a dashboard is not what you
expected. Its `DESCRIPTIONS` entries each carry a `# HELP` line that names
the measurement's semantics and limitations; those families render in
`/metrics`. Source-level checker counts can also include references and test
strings, so the registry is the family inventory.

## OIDC diagnostics

Query `memory_oidc_provider_ready` by `component` (`metadata`, `jwks`) and `memory_oidc_provider_requests_total` by `stage` (`discovery`, `jwks`, `token`) and `outcome` (`success`, `unavailable`, `invalid_response`, `refused`). Readiness measures usable provider material, not overall HTTP health; JWKS expires at 300 seconds despite refresh failures. Disabled OIDC emits no series. Use Technical → Sign-in and OIDC. OidcProviderUnavailable watches the readiness gauge. A failed refresh alone does not trigger it. See [the outage runbook](../docs/operations/LIMITATIONS.md) and [transition logs](../docs/operations/LOGGING.md).

### Limits of the agent signals

RememberNoProgress looks for recent demand without completions. A burst
ages out after 15 minutes even if its tasks remain pending. A busy tenant
can also mask a stalled one. Inspect durable state before retrying.
The scheduler visits a bounded subset of namespaces. Dispatch age cannot
establish the oldest outstanding task across the service.

Use [interactive evaluation](https://proceedings.iclr.cc/paper_files/paper/2026/hash/0856bc553d3e3b9827e5140d0ad3bf8d-Abstract-Conference.html)
to check how memory changes actions. Test updates, time and abstention
against [known answers](https://openreview.net/pdf?id=pZiyCaVuti).
Keep these scores separate from live page counts and error rates.
