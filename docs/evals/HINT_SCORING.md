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

## Replay result

All **896** orders, first pages, selections and limit flags matched
the saved 3.5.0 responses. The full sets of eligible days matched the
union of the two halves in **224/224** wide searches. The reconstruction
scored 36,664 note occurrences across these overlapping windows. It
used the local SurrealDB 4.1.5 image with networking disabled. No MCP
calls were repeated. The comparison used the formula pinned in
`079113e0`, without rounding scores.

| Window | Orders checked | Ties across 8 | Ties across 64 |
| --- | ---: | ---: | ---: |
| Six central notes | 112 | 0 | 0 |
| Middle 22 | 112 | 108 | 0 |
| Earlier half | 224 | 149 | 0 |
| Later half | 224 | 204 | 0 |
| All 78 | 224 | 212 | 218 |

A tie means that the last selected score equals the next one.
Only the reconstruction sees the next score beyond 64. The server
confirms the selected order. A tie may involve only routine logs.

## Attribution rules before examining individual ranks

1. For each required note in the original H and B wide searches,
   count nonmatches, visible notes, omissions tied at the boundary
   and omissions strictly below it. Use both write orders at eight
   and 64. A tie can explain an omission only if the omitted note
   itself has the boundary score. Check the effect of reversing writes.
2. Decompose the recorded role-label replacement N against the
   forward original O. Use all 14 projects, both wordings and both
   modes. Require identical matched days, analyzed lengths, and
   unchanged editorial inputs. If a length differs, report it and
   isolate it before interpreting results.
3. Compute two sequences of score inputs. Start at O. Remove only
   the pairs lost in N, then substitute N word counts, then substitute
   N document frequencies. Repeat with document frequencies changed
   first, then pairs, then word counts. The two endpoints must equal
   the real O and N orders. At each step count gained and lost complete
   sets, and new appearances of old assignments without a challenge,
   at eight and 64. Check which of the original-to-N gains persist.
   Intermediate steps hold a score input fixed artificially. They are
   arithmetic diagnostics, never proposed searches. An effect that
   changes with order is conditional. Do not assign additive shares
   of a rank change to correlated inputs.
4. Test lengths, repetitions within a note and competition in separate
   new synthetic controls. Pin those inputs before collection. Do not
   tune a threshold or apply a fix to these histories.
