# Changelog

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
