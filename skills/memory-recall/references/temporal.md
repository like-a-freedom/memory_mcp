# Temporal recall

`valid_at` selects valid time; `known_at` or `known_revision` selects what was known. Do not combine `as_of` with these fields, or `known_at` with `known_revision`. Historical results can be partial. For an empty partial result, follow its guidance; if it allows one refinement, preserve the snapshot with the returned `context.snapshot.valid_at` and `context.snapshot.known_revision`. An empty retry does not establish absence.
