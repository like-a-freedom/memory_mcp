---
name: memory-identity
description: Record an attributed alias or manually resolve a verified entity on an operator connection.
---

When the source establishes an alias, pass it with the original observation to `remember`.

```json
{"items":[{"content":"Observer 47 is Mara Hale.","identity":{"name":"Mara Hale","aliases":["Observer 47"]}}]}
```

Do not infer identity from spelling alone. The same alias can identify different people across time windows. Check the binding name and source ID before joining evidence. For deliberate canonicalization an authorized operator can call `resolve` on the separate operator connection.

```json
{"canonical_name":"Atlas","entity_type":"project","aliases":["Atlas DB"]}
```

Resolution can create an entity or add a new spelling to a fuzzy match. Verify identity before calling. If `isError` is true, inspect `structuredContent.message` and `structuredContent.data` before deciding whether to retry. On success pass the entity ID in `structuredContent.result` to `open_app` as `target_id` with `app: "inspector"` and `target_type: "entity"`. Only public claim and source IDs work with `recall` and `retract`.
