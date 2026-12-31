---
name: memory-capture
description: Save literal source material and check individual receipts.
---

Call `remember` with an items array. Put an optional idempotency_key on the batch. Use a fresh key for each independent submission and reuse it only for an identical resend.

```json
{"items":[{"content":"Atlas uses PostgreSQL."}]}
```

Preserve the source text. URLs and paths are literal text. Keep inferences in `interpretation`. Omit unknown fields.

Use `based_on` only for evidence this observation depends on. You need read access to those public IDs. A withdrawal can hide every dependent observation, including on earlier snapshots. Keep independent evidence separate.

When the source identifies a speaker, keep that context with the quote. Preserve the subject, units and exceptions with any value. Leave an unknown speaker unnamed. Use `source_ref` for a known external reference. It does not authenticate the speaker. To retrieve the saved observation with `recall`, you need read access.

For a changed assignment or a correction, save the new source with its own date and attribution. Mention the earlier statement in the source when quoted. A disagreement alone does not establish a dependency. Omit `corrects` on ordinary CLI and MCP connections. Only a verified integration can supersede a claim.

Send up to 64 items per call and up to 64 evidence IDs per item. Keep each ID within 128 UTF-8 bytes and each source within 256 KiB. Use a nonblank retry key of at most 512 UTF-8 bytes. Keep each `source_ref` and `interpretation` nonblank and within 8192 JSON-escaped bytes.

On a modern connection, error `-32021` with `io.modelcontextprotocol/tasks` means the request needs task support. No task started. Enable that capability or split the request into smaller batches with fresh keys. A task handle gives no per-item outcome.

On a batch-level `rate_limited` error, wait before resending the identical batch with its original key. Limit retries. This refusal precedes writes.

HTTP 503 with the exact body `admission capacity exhausted` also precedes writes. Reduce concurrency and wait before a bounded retry with the original batch and key. A generic 503 or lost reply leaves the result uncertain.

When Tasks is negotiated, wait for the final task result. A task ID alone does not confirm storage. Match each zero-based index to its input. Inspect warnings and rejected items. Treat unfinished positions as uncertain. Read every position in `results`. A `stored` receipt identifies a source. With read access, verify it by ID without polling. Its statements still require verification. After an uncertain response, retry only if the original request included an `idempotency_key`. Send the identical batch with that same key. Without a key, a retry can create duplicates. Check the original outcome before any further write. If you cannot verify it, report the uncertainty and stop. A key binds the whole batch, even when every item is rejected. Submit corrected failures separately with a fresh key.

Use RFC 3339 timestamps with an offset, for example `2026-12-24T09:00:00Z`. Omit `observed_at` if you do not know when someone observed the source. Use `valid_from` for the start of one identifiable claim. The source remains readable from its observation date. With `ambiguous_valid_from`, the server stored the source but could not assign the date to one claim. Do not resend a stored item to clear a warning.

Include `identity.name` and `identity.aliases` only when the source explicitly links them. The canonical name and every alias must remain distinct after normalization.
