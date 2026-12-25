---
name: memory-maintenance
description: Withdraw a specific source or claim while preserving history.
---

Use `retract` only with explicit authority. Confirm the target and scope. Withdrawing an entire source can affect several claims. Prefer the specific claim ID for a disputed assertion.

Replace the placeholder with a verified public ID.

```json
{"ids":["claim_REPLACE"],"reason":"superseded"}
```

Use up to 64 IDs of at most 128 UTF-8 bytes each. Give a nonblank reason within 4096 bytes.

Check each result. `already_retracted` needs no repeat. `unavailable` does not reveal whether the target exists. Withdrawal preserves the audit trail and does not erase stored content.

On a call-level `rate_limited` error, wait before retrying the unchanged, authorized withdrawal. No withdrawal was attempted by that call.

HTTP 503 with the exact body `admission capacity exhausted` also precedes withdrawal. Reduce concurrency and limit retries. If delivery is uncertain, check the outcome before repeating a withdrawal.

A retracted result confirms the withdrawal. Match results by ID. Never substitute internal fact or episode IDs.
