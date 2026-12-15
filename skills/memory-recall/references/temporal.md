# Temporal recall

Use `valid_at` for what was true then and `known_at` for what had been recorded then. Each omitted clock defaults to the server's current time. Use both for an as-known-then answer about that time.

For the state at a specified instant using everything recorded so far, set only `valid_at`. An observation later than that cutoff can be unavailable even by ID. Check both timestamps in the response. To correct a cutoff, start a new selection without the old snapshot or cursor.

```json
{"query":"Atlas service owner","valid_at":"2026-11-20T14:00:00+01:00"}
```

To restrict observations to November use a half-open window.

```json
{"query":"Atlas deployment observations","window":{"from":"2026-11-01","before":"2026-12-01","axis":"observation"}}
```

For a different question at the same cutoffs, send the returned `snapshot` with the new query or IDs. Omit both explicit clocks. Review inferred filters and any limitations before drawing conclusions.
