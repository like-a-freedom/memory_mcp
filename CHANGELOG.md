# Changelog

## [3.8.0] - 2026-12-29

### Reliability

- Enforce tenant admission limits and report re-embedding capacity accurately. Durable app sessions check idle and absolute expiry and serialize competing review commits and cancellations. Interrupted review commits can be retried while the session remains valid.
- Recover filesystem inbox claims, renew leases, drain workers on shutdown and report actual scan and backlog outcomes.
- Preserve storage errors when resuming recall pages. Report deletion recovery status and isolate scheduled jobs during shutdown.

### MCP and operations

- Align operator errors with schemas and reject unknown protocol versions consistently. Subscriptions deliver bounded batches and acknowledge supported resources.
- Validate review selections before mutation and report changed items once. Closed sessions provide appropriate guidance.
- The conformance report fails when required checks are skipped. The official suite still reports failures for scenarios outside the supported product profile. See [the conformance coverage map](docs/operations/CONFORMANCE.md).

### Upgrade

- No new database migration or re-embedding is required from 3.7.0. Refresh tool discovery and installed skills to pick up updated guidance.

## [3.7.0] - 2026-12-28

### HTTP admission

- Ordinary HTTP MCP requests now wait briefly in FIFO order for a global admission slot instead of failing immediately with `503 admission capacity exhausted` during short bursts. The wait is bounded by the smaller of `MEMORY_MCP_HTTP_RUNTIME_CAPACITY_WAIT_MS` and the remaining request deadline, and the deadline is rechecked before loading the plan or reserving quota so expired requests are never admitted.
- Streaming subscriptions (`subscriptions/listen`) remain nonblocking and keep their separate budget.
- Closing the admission gate during shutdown wakes queued waiters promptly. Warning logs distinguish `"admission gate closed"` from `"admission capacity exhausted"` while keeping the HTTP `503` response body and metric labels unchanged.
- Added `AdmissionGate::waiting_requests()` to observe queued ordinary request waiters.

### Upgrade

- No database migration or re-embedding is required from 3.6.0.
- For small-host deployments where short bursts of concurrent calls hit `503 preflight buffering capacity exhausted`, ensure `MEMORY_MCP_HTTP_PREFLIGHT_REQUEST_LIMIT` stays higher than `MEMORY_MCP_HTTP_GLOBAL_REQUEST_LIMIT` (default `20` vs `2` in `compose.yaml`) so burst requests can queue at admission instead of failing at preflight.

## [3.6.0] - 2026-12-27

This release includes the unpublished 3.5.0 preparation on master. Changes below are relative to 3.4.0.

### Recall

- Set `page_size` from 1 to 64 with `detail: "overview"`. Hints still default to eight positions. A clipped preview now includes `preview_offset` even when it starts at zero.
- Quoted names stop at the closing quote. A shared alias stays ambiguous even when it forms a longer name with the next word. Separate word matches no longer crowd an exact name out of the first page without a further check.
- Source verification uses bounded lookups on the same snapshot and access scope. Broad name checks return `identity_search_limit` when they exhaust their budget. Narrow the search or the time window.
- Database failure logs identify the recall stage without recording SQL or memory content. HTTP overload handling rejects excess work before reserving ingestion quota.

### MCP clients

- Tool discovery describes input and output schemas, side effects, retry behavior and access for both catalogs. The operator catalog remains separate.
- Unsupported previews fail before a write. Ingestion review commits both approved and edited items. Opening a review with inline text stores an episode immediately.
- Stdio and HTTP handle bounded JSON-RPC batches for the 2025-03-26 revision. Stdio releases canceled requests and resumes after an oversized frame. HTTP limits batch replies independently of upload size.
- Task negotiation, version errors, invalid arguments and resource subscription announcements follow the active protocol revision. See the [coverage map](docs/operations/CONFORMANCE.md).

### Upgrade

- Back up each database before startup. Migration 077 builds three indexes and needs additional time and disk space. No re-embedding is required from 3.4.0. Older binaries reject the upgraded catalog. See the [upgrade table](README.md#memory-mcp).
- Refresh tool discovery and installed skills. Omit `page_size` during rolling upgrades until every reader can resume sized cursors.

### Evaluation

- The offline evaluator rejects malformed native token counts before merging usage records.
- The [full local DolphinBench run](docs/evals/DOLPHINBENCH_FULL_RESULTS.md) used 3.4.0. It recorded 317 passes, 279 graded failures and four ungraded tool-limit outcomes. The [follow-up studies](docs/evals/README.md) do not establish a new score for 3.6.0.
