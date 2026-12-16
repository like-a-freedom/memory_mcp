# Observation search on long histories

The [verification record](#verification-record--2026-12-15) covers
the original Morgan experiment. The [later investigations](../../evals/FINDINGS.md)
measure three histories and independent corpora. Use the
[current priorities](../../evals/README.md#what-remains) for follow-up.

## P0 — Reduce work after a strict miss

1. Build the unchanged checkout and run the 33 fixed Morgan probes on a clone of the frozen store. Keep the fixture, policy, extraction, query order seeds and first-response measurement identical.
2. Use indexed topic and descriptor conjunctions to narrow candidates. Bound query expansion, retain all qualifying rows and apply coverage before expensive source lookups. Keep the original analyzer, distinct stem threshold, alias alternatives, access rules, time filters and strict path.
3. Exercise repeated stems, late descriptors, alias resolution, visibility and strict precedence against embedded storage. Reject a speedup that loses eligible results. Measure first-response median and p95 on strict misses separately.

## P1 — Rank focused evidence

1. Inspect the four misses against the recorded text. Separate missing vocabulary from eligible but low-ranked sources.
2. Break equal coverage ties using evidence specificity, with stable final ordering. Keep direct evidence and higher coverage first. Test priority before LIMIT, including a long stronger match. Avoid corpus-specific synonyms or IDs.
3. Compare expected source IDs at ranks 1 and 1–5 including cursor pages. Check lost hits individually, unchanged strict results and six unrelated controls. The 24 prompts are development probes, not a held-out score.

## P2 — Verify through MCP and the agent

1. Alternate baseline and candidate order on identical read-only clones, verifying response IDs. Retain raw measurements and report local timings separately from agent latency.
2. Run Morgan 002 via gpt-6-luna on the full frozen history, using the pinned interaction harness, isolated simulated apps, no judge or submission. Inspect retrieval, action and final answer. Distinguish original messages from model-written notes.
3. Run focused integration tests, formatting and workspace Clippy. Record remaining retrieval gaps and any verification limits.

## Verification record — 2026-12-15

- Compared the default debug build at 2504d6d1 with the change on 3,399 raw Morgan sessions. One of 3,400 was rejected at intake. No embeddings. The 33-query panel includes 24 development prompts, three Kibo variants and six unrelated controls.
- After strict misses the median first response fell from 284 to 82 ms. Across the panel p95 fell from 1,471 to 252 ms. Local paired measurements used two rounds with reversed version order. They do not predict production latency.
- All 16 previously nonempty strict results kept their first-page IDs and order. The expected source appeared in the first five for 16 of 24 prompts, up from 14. Webhooks and Evergreen improved. Devon and Auth still lack sufficient lexical overlap. The 16-word opening and shorter-note tie-breakers are heuristics evaluated on this development panel. More than eight descriptors retain topic-only candidate selection and full coverage scoring.
- Morgan 002 via gpt-6-luna on a read-only clone returned source 003288 first. The simulator recorded one successful SMS to the expected recipient. Manual inspection confirmed all three instructions. The final assistant text was empty. No judge or official score.
- Both integration targets passed (54 tests), along with formatting and workspace Clippy.
