# HTTP observability review · 24 December 2026

## What the dashboards need to answer

The on-call engineer needs to distinguish a broken scrape from failing
requests, find the affected layer and check the relevant instance.
The product owner needs to distinguish use of the tools from committed
changes, delivered results and limitations on what the agent received.

The [operator guide](README.md) maps those questions to the panels.
Both dashboards retain their UIDs. The checked-in files are the deliverable.
The production dashboards and alert routing were left unchanged.

## Findings and changes

| Observed problem | Consequence | Change |
| --- | --- | --- |
| The deployed exports had zero IDs throughout and nested panels even in open rows. Links targeted row names. | Layout and deep links depended on import behavior. | Stable positive IDs, Grafana classic row structure and a checked panel link for every alert. |
| Several technical overviews competed for attention. Small plots lost space to right-side statistics. | An operator had to scan several screens to tell whether users were affected. | One expanded overview per dashboard, four headline values, short legends below plots, horizontal comparisons and collapsed investigation rows. |
| A range reduced to the last available sample could describe an earlier period. Some missing series fell back to zero. | An idle interval looked successful. A short query window obscured infrequent events. | Instant range totals, explicit trailing windows, positive denominators, current scrape status and gaps for unavailable measurements. |
| HTTP responses, tool dispatch, receipt positions, durable tasks and new observations have different counting units. | Comparing totals as a funnel suggested false loss or duplication. | Separate delivery and outcome views. Show the search denominator beside the share with results. Keep receipts and replays separate from commits. |
| Search hints, preview-only delivery, partial matching and capped selections were missing from telemetry. | An available item could be mistaken for an exact match. | Count bounded public flags once per page. Surface them separately from coverage, continuation and payload cost. |
| A first counter value of one can hide the first event from a difference query. Route normalization leaked an allocation per request. | Rare failures could disappear from rates and serving traffic retained memory. | Register bounded MCP and agent counters at zero. Share owned route templates across the request and its metrics. |
| Aggregating scheduler timestamps across processes hid a stalled replica. Some alert filters targeted obsolete pass names. | A healthy replica could suppress investigation of a failing one. | Preserve instance and pass, check current scheduler names and distinguish repeated unhealthy work from stale execution. Separate failed scrapes, missing payloads and unusable OIDC material. |

## Evidence and limits

A read-only VictoriaMetrics evaluation used the 24 hours ending at
`2026-12-24T13:36:00Z`, across instances of the HTTP job. The selected
range estimates were 287 MCP requests, 284 eligible responses and zero
5xx. There were 14 tool calls, 13 new writes and 28 remember receipt
positions, including 15 rejected positions. These are aggregate samples.
They cannot identify which calls contributed each write or explain a
specific rejection.

Both observed search pages were empty. This gives a 0% result share for
two pages. There is too little evidence to infer search quality. With no
search pages at all, the percentage is undefined. New counters and flags
have no retrospective coverage. A process restart, first scrape or gap
can hide an event. Gauge peaks describe sampled instants.

## Verification

- Evaluated the generated expressions against the read-only source at a
  fixed timestamp. Empty results were allowed for inactive features.
  Executed instant and range queries locally against replayed samples.
  The replay has coarser resolution and can miss brief peaks.
- Imported the generated JSON into disposable Grafana 13.4.0 with
  VictoriaMetrics. Inspected both themes, the overview at 1280 and 1366
  pixels, expanded detail rows, links with an instance selected and a
  direct alert destination in a collapsed row. The 1280-pixel check used
  an open navigation sidebar. This covers desktop layouts.
- The [configuration gate](README.md#checking-the-configuration) checks
  metric names, selected label vocabularies, links, panel IDs, grid
  geometry and query types. With promtool it parses dashboard queries and
  executes scenarios for resets, instance isolation, idle denominators,
  HTTP eligibility, scrape degradation and alert recovery.
- The [HTTP integration test](../crates/memory-mcp/tests/prometheus_agent_metrics.rs)
  exercises the actual exporter, including a pre-traffic scrape, dispatch,
  receipt replay, task execution and hints without request text in labels.

## Design references

- [Google SRE, Monitoring Distributed Systems](https://sre.google/sre-book/monitoring-distributed-systems/)
  informed the traffic, latency, error and saturation view and the separation
  of successful and failed requests. The scrape check cannot replace an
  external probe of the authenticated user path.
- [Grafana dashboard best practices](https://grafana.com/docs/grafana/latest/visualizations/dashboards/build-dashboards/best-practices/)
  informed the two audience-specific entry points and contextual links.
- [Prometheus histograms and summaries](https://prometheus.io/docs/practices/histograms/)
  explains why per-process summary quantiles cannot produce a fleet p95.
  The latency charts identify worst reported quantiles.
- [Nielsen Norman Group on visual hierarchy](https://www.nngroup.com/articles/visual-hierarchy-ux-definition/)
  informed the order of overview values, trends and detail.
  [WCAG guidance on use of color](https://www.w3.org/WAI/WCAG22/Understanding/use-of-color.html)
  informed explicit status text, named series and numeric comparisons.
  The review did not certify accessibility of the Grafana application.
