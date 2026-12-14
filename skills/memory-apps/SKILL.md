---
name: memory-apps
description: Inspect an entity through the separate operator connection.
---

Check that the operator connection offers `open_app` and `app_command`. For an entity returned by manual resolution, replace the example ID and call `open_app`.

```json
{"app":"inspector","target_type":"entity","target_id":"entity:REPLACE"}
```

Read the returned resource URI with the same credential. Use the session ID and advertised commands for that session. Never pass the URI or session ID to another key. Close the session when finished.
