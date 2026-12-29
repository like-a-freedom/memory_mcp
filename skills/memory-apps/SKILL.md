---
name: memory-apps
description: Inspect records and run authorized app commands on the operator connection.
---

Check that the operator connection offers `open_app` and `app_command`. For an entity returned by manual resolution, replace the example ID and call `open_app`.

```json
{"app":"inspector","target_type":"entity","target_id":"entity:REPLACE"}
```

Read the returned resource URI with the same credential. Use the session ID and advertised commands for that session. Never pass the URI or session ID to another key. Close the session when finished.

Check `isError` before using a result. On failure read `structuredContent.message` and `structuredContent.data`. If a session is unavailable, verify the credential and session lifetime before opening another. Avoid repeating a command whose effects are uncertain.

Opening an app creates a session. HTTP sessions expire after 30 minutes idle or 24 hours total, whichever comes first. On stdio you can request `ttl_seconds`. For `ingestion_review`, supply either `draft_episode_id` or `source_text`. Inline text stores an episode immediately, before approval.

Only `archive_candidates`, `recompute_decay` and `rebuild_communities` support `dry_run: true`. Inspect the preview and obtain approval before making changes. `restore_archived` requires `confirmed: true` and has no preview. Review all edits before committing. Even an empty edit can mark an item as edited. Unsupported previews are rejected.

Use current item IDs for `approve_items` and `reject_items`. One unknown ID rejects the entire selection. Check `details.updated_item_ids` for the items that actually changed. Repeated IDs count once.

`commit_review` writes approved and edited items and closes the session. If an HTTP commit is interrupted, retry the same commit on the same unexpired session. Once the server has reserved the selection, edits and cancellation are blocked. After a successful close, cancel or commit, stop using that session.
