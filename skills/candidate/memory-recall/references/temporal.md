# Historical recall

Use `valid_at` for what was true then and `known_at` for what had been recorded then. Each omitted clock defaults to now. Use both for an as-known-then answer about that time.

To restrict observations to November use a half-open window.

```json
{"query":"Atlas deployment observations","window":{"from":"2026-11-01","before":"2026-12-01","axis":"observation"}}
```

For a different question at the same cutoffs, send the returned `snapshot` with the new query or IDs. Omit both explicit clocks. Review inferred filters and any limitations before drawing conclusions.
