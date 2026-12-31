---
name: memory-apps
description: Inspect records and run authorized app commands on the operator connection.
---

Check that the operator connection offers `open_app` and `app_command`. For an entity returned by manual resolution, replace the example ID and call `open_app`.

```json
{"app":"inspector","target_type":"entity","target_id":"entity:REPLACE"}
```

Use `structuredContent.result.session_id` for commands and read `structuredContent.result.resource_uri` with the same credential. Keep both private. Use `close_session` when finished unless a command already closed the session.

| App | Operation |
| --- | --- |
| `inspector` | Read a current entity, fact or episode. Omit `as_of`. |
| `diff` | Supply `as_of_left` and `as_of_right`. Omit both target fields for all records. To narrow the comparison, supply `target_type` (`entity`, `fact` or `episode`) and a matching prefixed `target_id`. Use `time_axis: "valid"` for validity or `"ingested"` for recording time. Use `export_diff` with `format`. |
| `graph` | Supply both entity IDs. Optional `as_of` pins both clocks. Use `expand_neighbors` with `target_id` and `direction`, or `open_edge_details` with an edge ID. Only use `use_path_as_context` when `graph.path_found` is true. |
| `ingestion_review` | Use `approve_items`, `reject_items` or `edit_item`. Finish with `commit_review` or `cancel_review`. |
| `lifecycle` | Preview supported actions first. HTTP requires `memory:retract` for `archive_candidates` and `recompute_decay`, including previews. |

Use timestamps with an offset. An older graph session may have no saved cutoff. Reopen it with the original date. If an edge becomes unavailable, reopen the graph to compute a fresh path. An unavailable edge can mean missing access, an excluded date or a withdrawal. The error alone does not establish which.

Check `isError` before using a result. On failure read `structuredContent.message` and `structuredContent.data`. If a session is unavailable, verify the credential and session lifetime before opening another. Avoid repeating a command whose effects are uncertain.

Opening an app creates a session. HTTP sessions expire after 30 minutes idle or 24 hours total, whichever comes first. On stdio, omit `ttl_seconds` or supply positive seconds that yield an RFC 3339 expiry. For `ingestion_review`, supply either `draft_episode_id` or `source_text`. Inline text stores an episode immediately, before approval.

Only `archive_candidates`, `recompute_decay` and `rebuild_communities` support `dry_run: true`. Inspect the preview and obtain approval before making changes. `restore_archived` requires `confirmed: true` and has no preview. Review all edits before committing. Even an empty edit can mark an item as edited. Unsupported previews are rejected.

Use current item IDs for `approve_items` and `reject_items`. One unknown ID rejects the entire selection. Check `details.updated_item_ids` for the items that actually changed. Repeated IDs count once.

`commit_review` writes approved and edited items and closes the session. If an HTTP commit is interrupted, retry the same commit on the same unexpired session. Once the server has reserved the selection, edits and cancellation are blocked. After a successful close, cancel or commit, stop using that session.
