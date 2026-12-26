# Improve memory-assisted task completion
Label: wayfinder:map
Status: open

## Destination

Identify and implement changes that improve completed actions on independent histories within fixed safety, time and cost limits. Measure the contribution of memory separately from client behavior.

## Notes

This effort includes implementation. Use TDD and independent standards and specification reviews before closing a task. Track one decision at a time in the local Markdown tracker. Read the Status, Assignee and Blocked by lines in issues/ to find unclaimed work whose prerequisites are resolved. Commit the evidence for each decision.

Keep historical grades immutable. Exposed tasks are diagnostics only. No benchmark-specific product behavior or access to answer keys. New paid calls need a new budget. Use Luna as agent and Terra alone for new semantic judgments. Keep deterministic checks separate.

## Decisions so far

- [Can new paired studies use the same semantic judge as the full run?](issues/01-paired-judging.md) Yes. New semantic comparisons use Luna as actor and Terra as sole judge. Historical Luna pairs are replay-only.
- [Which failures can be attributed to the simulator or client?](issues/02-measurement-audit.md) Two required tools were missing. All 13 invalid reads recovered. Straight quotes independently suppressed complete sources.
- [Where does the decisive passage first disappear?](issues/03-source-audit.md) Seven sampled failures lacked a decisive passage. Track application delivery separately and verify evidence before each effect.
- [What does history access add over empty memory and simple search?](issues/04-controls.md) Among 120 pairs, 78 passed only with history and one only with empty memory. Simple search passed scoped visibility checks. Its task performance is unknown.
- [Which second read recovers missing evidence without relaxing constraints?](issues/05-retrieval.md) Pagination recovered passages within a note and focused searches recovered passages across notes. Every fixed continuation also exposed new distractors. Keep guidance unchanged.

## Not yet specified

Which change to date interpretation, identifier handling, ranking, semantic search or context assembly merits a paired test still depends on independent evidence. The choice between changing how the server assembles evidence and how the client applies it remains open.

## Out of scope

Regrading historical runs, adjusting production rules to task keys or outcomes, modifying legacy suites, publishing scores and deploying to production.
