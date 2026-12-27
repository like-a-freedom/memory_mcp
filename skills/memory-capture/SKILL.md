---
name: memory-capture
description: Save literal source material and check individual receipts.
---

Call `remember` with an items array. Put an optional idempotency_key on the batch. Use a fresh key for each independent submission and reuse it only for an identical resend.

```json
{"items":[{"content":"Atlas uses PostgreSQL."}]}
```

Preserve exact source text. Put your inference in `interpretation` and give known evidence IDs in `based_on`. URLs and paths are literal text. Include `observed_at` only when known. Omit unknown fields.

When the source identifies a speaker, keep that context with the quote. Preserve the subject, units and exceptions with any value. Leave an unknown speaker unnamed. Use `source_ref` for a known external reference. It does not authenticate the speaker. To retrieve the saved observation with `recall`, you need read access.

For a correction, capture the new evidence and cite the earlier claim in `based_on` when relevant. Omit `corrects` on ordinary CLI and MCP connections. Only a verified source integration can replace a projection.

Send up to 64 items per call and up to 64 evidence IDs per item. Keep each ID within 128 UTF-8 bytes and each source within 256 KiB. Use a nonblank retry key of at most 512 UTF-8 bytes. Keep each `source_ref` and `interpretation` nonblank and within 8192 JSON-escaped bytes.

On a modern connection, error `-32021` with `io.modelcontextprotocol/tasks` means the request needs task support. No task started. Enable that capability or split the request into smaller batches with fresh keys. A task handle alone confirms no writes.

On a batch-level `rate_limited` error, wait before resending the identical batch with its original key. Limit retries. This refusal precedes writes.

HTTP 503 with the exact body `admission capacity exhausted` also precedes writes. Reduce concurrency and wait before a bounded retry with the original batch and key. A generic 503 or lost reply leaves the result uncertain.

When Tasks is negotiated, wait for the final task result. A task ID alone does not confirm storage. Match each zero-based index to its input. Inspect warnings and rejected items. Treat unfinished positions as uncertain. Read every position in `results`. A `stored` receipt identifies a source. Read it by ID without polling. Its statements still require verification. After an uncertain response, retry the same request with the original `idempotency_key` if supplied. Reusing the key with edited content conflicts. A batch key binds the exact batch even when every item is rejected; submit corrected failures separately with a fresh key.

Use RFC 3339 timestamps with an offset for observed_at and valid_from, for example `2026-12-24T09:00:00Z`. A calendar date alone is rejected. The first records observation time and the second states when a claim starts to apply; omit observed_at when the time is unknown. Include identity.name and identity.aliases only for an explicitly supported alias.
