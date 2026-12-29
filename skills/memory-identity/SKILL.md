---
name: memory-identity
description: Record an attributed alias or manually resolve a verified entity on an operator connection.
---

When the source establishes an alias, pass it with the original observation to `remember`.

```json
{"items":[{"content":"Observer 47 is Mara Hale.","identity":{"name":"Mara Hale","aliases":["Observer 47"]}}]}
```

Do not infer identity from spelling alone. For deliberate canonicalization an authorized operator can call `resolve` on the separate operator connection.

```json
{"canonical_name":"Atlas","entity_type":"project","aliases":["Atlas DB"]}
```

Resolution can create an entity or add a new spelling to a fuzzy match. Verify identity before calling. If `isError` is true, inspect `structuredContent.message` and `structuredContent.data` before deciding whether to retry. On success use the returned entity ID for inspection. It is not a public claim or source ID.
