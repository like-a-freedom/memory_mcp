# What pushes a matching note out of view?

## Check the reconstruction first · 27 December 2026

Use the [crowded histories](CROWDED_SOURCES.md#inputs) and the
[controlled changes](ROUTINE_LOGS.md#controls) for diagnosis only.
No new ranking policy, agent, judge, answer score or access to
DolphinBench tasks. No production data. The following gate applies
before attributing any change in visibility to scoring.

* Rebuild the 78 in-window observations per project. Run the analyzer
  from [migration 075](../../crates/memory-mcp/migrations/075_cyrillic_stemming.surql)
  in an isolated SurrealDB 4.1.5 memory store. Keep only token counts,
  frequencies and adjacent pair indicators needed for the score. Do
  not infer stems from labels, grades or saved orders.
* Compare to all H and B searches under both wordings and write orders
  in [reads.csv](crowded/reads.csv), including the smaller windows.
  Also check every V and N row in [routine.csv](crowded/routine.csv).
  The earlier strict S searches use a different path. Reuse the saved
  replies and their original costs. Do not select or replace projects.
* For H require at least two distinct analyzed hints. For B require
  the project plus at least one independent hint. Use authorized
  observations in each window. Verify each wide matching set against
  the union of the two smaller halves, which did not reach the limit.
  Use the full eligible pool for wide scores. Never pool ranks or
  term counts from the halves.
* Apply the [plain hint calculation](../../crates/memory-mcp/src/memory/episode_store/observations/hints.rs)
  with natural logarithms. For a pool of M matching notes and a word
  present in d of them, its weight is ln((M + 1) / (d + 0.5)). A word
  occurring f times contributes its weight times 2.2 f divided by
  (f + 1.2 (0.25 + 0.75 L / mean L)), with L the analyzed note length.
  Add the mean weight of each distinct adjacent ordered query pair
  present in the note, once. B excludes the required name from both
  sums. These requests have no literal codes or implicit period bonus.
* Sort descending by score, then by write revision, newest write
  first. Here each note has a distinct revision. Reverse writes test
  tie handling independently of observation date. Check exact visible
  order, first eight, first 64, limit flag and eligible membership.
  Report ties spanning either cut. Match every path before interpreting
  ranks. Diagnose any mismatch first, without changing production code,
  thresholds or discarding rows. Ranks after 64 are reconstructed.
  The earlier pool of 512, derived records and unequal access are
  outside this check.
