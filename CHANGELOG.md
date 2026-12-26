# Changelog

## [3.5.0] - 2026-12-26

### Changed
- Recall bounds source lookups as unrelated catalog rows grow and uses dedicated indexes for agent lookups.
- HTTP overload handling rejects excess work before reserving ingestion quota.
- Database failure logs identify the recall stage without recording SQL or memory content.

### Fixed
- Recall source verification now uses bounded lookups within the same snapshot.

### Upgrade notes
- Migration 077 adds three indexes to each memory database. Back up before upgrading; the migration requires additional disk space and startup time while indexes are built.
- No re-embedding is required. Older binaries reject the migration 077 catalog record.

### Evaluation
- Documented the full local DolphinBench result: 317 of 600 tasks passed (52.8%), with four ungraded tool-limit outcomes. The run used Memory MCP 3.4.0; it does not measure this release.
