---
name: memory-capture
description: Save literal source material and check individual receipts.
---

Call `remember` with an items array. Put an optional idempotency_key on the batch. Use a fresh key for each independent submission.

```json
{"items":[{"content":"Atlas uses PostgreSQL."}]}
```

Preserve exact source text. Put your inference in `interpretation` and give known evidence IDs in `based_on`. URLs and paths are literal text. Include `observed_at` only when known. Omit unknown fields.

For a correction, capture the new evidence and cite the earlier claim in `based_on` when relevant. Omit `corrects` on ordinary CLI and MCP connections. Only a verified source integration can replace a projection.

Send up to 64 items per call and up to 64 evidence IDs per item. Keep each ID within 128 UTF-8 bytes and each source within 256 KiB. Use a retry key of at most 512 bytes.

On a batch-level `rate_limited` error, wait before resending the identical batch with its original key. Limit retries. This refusal precedes writes.

When Tasks is negotiated, wait for the final task result. A task ID alone does not confirm storage. Match each zero-based index to its input. Inspect warnings and rejected items. Treat unfinished positions as uncertain. Read every position in `results`. A `stored` receipt identifies a source. Read it by ID without polling. Its statements still require verification. After an uncertain response, retry the same request with the original `idempotency_key` if supplied. Reusing the key with edited content conflicts. Submit corrected failures separately.

Use RFC 3339 timestamps for observed_at and valid_from. The first records observation time and the second states when a claim starts to apply. Include identity.name and identity.aliases only for an explicitly supported alias. Supply source_ref for attribution when known. Reading a reference requires read access.
