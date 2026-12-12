---
name: memory-maintenance
description: Invalidate outdated or superseded Memory MCP facts while preserving history.
---

# Maintain facts

Confirm the fact ID and the evidence for its change. For a replacement, first capture and extract the newer source and verify the replacement was stored. Then call `invalidate` with `fact_id`, a reason, and the valid-time boundary `t_invalid`. Invalidation preserves history; it is not deletion. Do not infer that a fact is outdated merely because retrieval returned nothing.
