---
name: memory-capture
description: Save literal source material and check individual receipts.
---

Call `remember` once for a batch of authorized observations.

```json
{"items":[{"content":"Atlas uses PostgreSQL."}]}
```

Preserve exact source text. Put your inference in `interpretation` and give known evidence IDs in `based_on`. URLs and paths are literal text. Include `observed_at` only when known. Omit unknown fields.

For a correction, capture the new evidence and cite the earlier claim in `based_on` when relevant. Omit `corrects` on ordinary CLI and MCP connections. Only a verified source integration can replace a projection.

Send up to 64 items per call and up to 64 evidence IDs per item. Keep each ID within 128 UTF-8 bytes and each source within 256 KiB. Use a retry key of at most 512 bytes.

Read every position in `results`. A `stored` receipt identifies a source. It does not certify its statements or guarantee enrichment. After an uncertain response, retry the same request with the original `idempotency_key` if supplied. Reusing the key with edited content conflicts. Submit corrected failures separately.
