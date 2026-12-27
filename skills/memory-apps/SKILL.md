---
name: memory-apps
description: Inspect records and run authorized app commands on the operator connection.
---

Check that the operator connection offers `open_app` and `app_command`. For an entity returned by manual resolution, replace the example ID and call `open_app`.

```json
{"app":"inspector","target_type":"entity","target_id":"entity:REPLACE"}
```

Read the returned resource URI with the same credential. Use the session ID and advertised commands for that session. Never pass the URI or session ID to another key. Close the session when finished.

Opening an app creates a session. HTTP sets its lifetime on the server. On stdio you can request `ttl_seconds`. For `ingestion_review`, supply either `draft_episode_id` or `source_text`. Inline text stores an episode immediately, before approval.

Only `archive_candidates`, `recompute_decay` and `rebuild_communities` support `dry_run: true`. Inspect the preview and obtain approval before making changes. `restore_archived` requires `confirmed: true` and has no preview. Review all edits before committing. Even an empty edit can mark an item as edited. `commit_review` writes approved and edited items and closes the session. Unsupported previews are rejected.
