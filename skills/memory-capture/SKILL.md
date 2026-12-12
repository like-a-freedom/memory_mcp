---
name: memory-capture
description: Store verified source material and extract durable facts using Memory MCP.
---

# Capture memory

Identify the source, a stable `source_id`, its valid time `t_ref`, and bounded content without secrets. Call `ingest`, then `extract` with the returned `episode_id`. Inspect status, warnings, and extracted facts before claiming they were stored. Inline extraction ingests a new episode; it is not re-extraction. Paths and URLs in content are stored as text, not fetched. The server assigns ingestion time; do not supply `t_ingested`.

If a call is rate-limited, wait for the window to reset before retrying.
