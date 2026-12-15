# Temporal recall

Use `valid_at` for what was true then and `known_at` for what had been recorded then. Each omitted clock defaults to the server's current time. Use both for an as-known-then answer about that time.

For the state at a specified instant using everything recorded so far, set only `valid_at`. An observation later than that cutoff can be unavailable even by ID. Check both timestamps in the response. To correct a cutoff, start a new selection without the old snapshot or cursor.

```json
{"query":"Atlas service owner","valid_at":"2026-11-20T14:00:00+01:00"}
```

Choose `observation` for when the source was observed, `recording` for when it entered memory or `event` for explicit occurrence days. Keep a date in the query only when the text must contain that literal. When the date describes when an observation was recorded or an event occurred, select the appropriate window axis instead. A window can select a dated source even when its text omits the date.

Use at least one bound. `from` is inclusive and `before` is exclusive. A date means midnight UTC. For other boundaries use an RFC 3339 timestamp with an offset. This example restricts observations to November. To reuse an applied window, copy only `axis` and the supplied bounds (`from`, `before`). Omit `inferred`.

```json
{"query":"Atlas deployment","window":{"from":"2026-11-01","before":"2026-12-01","axis":"observation"}}
```

A date in `hints` may rank observations from that period higher even when their text omits it. The observation time alone cannot establish the date of the event. Use an explicit window for a required range.

For a different question at the same cutoffs, send the returned `snapshot` with the new search or IDs. Omit both explicit clocks. Repeat any window you still need.

Check the returned window. When the axis is omitted, recall can infer it from unambiguous wording. With `ambiguous_axis`, the range was not applied. Repeat the selection using the snapshot and the intended axis. Continuing a cursor preserves the original selection.

When `selection_limit` appears, a cursor cannot reach matches beyond the
selection. To cover a dated interval, split it at an interior boundary.
For November, use November 16 as `before` for the first window and as
`from` for the second. Keep the outer boundaries, axis, snapshot and query.
Check each window for further limits. If the records could be undated,
retain the original results and refine by subject as well.
