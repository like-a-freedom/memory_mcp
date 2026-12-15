# Does an agent get the evidence in time to use it?

15 December 2026 · Local source retrieval experiment

## Registration

Freeze the design before running a new search algorithm. Compare the archived
server from the [closed paired trial](DOLPHINBENCH_SERVER_COMPARISON.md)
(SHA-256 `274d5fc178a8ad8e6f3dbe7382626ce7d19f89a316db70568e5cf6911d446d7d`)
with a pinned candidate. Use the same default build profile and real stdio MCP.
Keep the existing source stores, release, actors, judgments and billing closed.
A replay can measure exposure to a source. It cannot determine whether a new
agent would choose the same searches, understand a correction or act correctly.

### Development material

* Replay the [57 archived openings](DOLPHINBENCH_DIAGNOSIS.md) from
  memory-3 through memory-5 with their original arguments and clocks. Count
  distinct task–fact pairs on the first pages of the original calls, including
  the four pairs on tasks without reads in the denominator of 61. Report the
  count of tasks with all listed evidence represented. Count equivalent
  messaging outside the annotations as unknown.
* Report the two sets of searches in versions-1 separately on the eight
  mutually graded tasks. Retain the one-sided attempt in the audit. An actor
  path, a task and a supporting fact are different units.
* Keep the existing 108 [descriptive probes](DOLPHINBENCH_RETRIEVAL.md)
  at their original anchor. Use one overview page. Measure listed source
  at ranks 1 and 1–5. Do not retry with partial matches or continue a cursor
  for a first-page result.
* Compare payload bytes of compact UTF-8 structured content, median and
  nearest-rank p95 latency. Use paired orders with the same warm-up. Keep
  errors visible. Record changes in empty responses and evidence completeness.
  Goal for a substantial improvement is at least halving missed task–fact
  pairs under the original calls and response limits. Report the actual
  shortfall as well as gains and losses. Reject a default that reduces
  aggregate task–fact coverage, hides a known correction behind a distractor
  in regression tests or weakens an access, time, identity or literal check.

### Transfer checks

Use one frozen candidate before inspecting outcomes on either check. Keep
the full comparison if the hypothesis fails. Any later tuning converts that
check to development data. One call per query, default options, same byte
limit, no added hints or synthetic follow-up calls. Record top-1, top-5
within the first page, first-page exposure, gains, losses and empty responses.
Exact source IDs remain outside model inputs. No answer text, evaluation
labels, corpus statistics from outside visible records or test-specific
routing may influence production behavior.

1. Re-find a note among the other messages in each of the three stores.
   Exclude every session linked to a registry fact from target sampling.
   For each remaining accepted note, take the distinct case-folded Unicode
   alphabetic words of length four or more in first occurrence order.
   Require at least three. Sort eligible notes by the SHA-256 of
   `persona/session_id` and take 100 per store. Take the three words
   with the lowest SHA-256 of `persona/session_id/word`, restoring source
   order. Use the same history anchor as the control queries. This is a
   literal re-finding stress test, with plausible but unlabelled alternatives.
2. Check natural questions from another domain using the Stanford
   [SQuAD 2.0 development file](https://rajpurkar.github.io/SQuAD-explorer/dataset/dev-v2.0.json)
   ([Rajpurkar et al.](https://rajpurkar.github.io/SQuAD-explorer/),
   [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/),
   SHA-256 `80a5225e94905956a6446d296ca1093975c4d3b3260f1d6c8f68bc2ab77182d8`).
   Store each of the 1,204 paragraphs once in dataset order, stripped of
   outer whitespace, with no title, question, answer or metadata in the text.
   Read back every stored source. Use one answerable question per paragraph,
   the one with the lowest SHA-256 of its question ID. Send the original
   question verbatim. Keep all 1,204 questions in the denominator. Match
   only the associated paragraph. Use 2020-01-01 UTC for observation and
   valid time. This is a separate retrieval diagnostic, unrelated to official
   reading comprehension scores. It tests phrasing beyond short keywords.

Use UTF-8 for all digests. Both checks are limited to positive targets.
Measure false matches, subject ambiguity, contradictory evidence, withdrawals,
time filters, numeric boundaries and unrelated requests separately on
controlled examples. Report user-visible trade-offs and refrain from
generalizing a transfer gain to agent success.

## Freeze

Use the [same two binaries as the paired trial](DOLPHINBENCH_RECALL_TRIAL.md#frozen-build).
The candidate is `8f95994c`. Primary ranks and source exposure use
`items`. Count any additional `other_matches` previews separately.
Alternate the first binary for each successive request. For development
run two passes with opposite orders and one warm-up per server and history.
For transfer use a single pass, starting with the baseline in each panel.
Time the local MCP call through decoding and page validation, excluding
source matching and measurement of payload size.

Frozen SHA-256 digests of the ordered arrays of source and question pairs,
encoded with the participant's canonical JSON digest, before any results.

| Panel | Questions | Digest |
| --- | ---: | --- |
| Alex | 100 | `4b7e8e3d6438a56ddf91c0996bf8d201b52e8cd0e3d0369dca19ab9e6c45cf9d` |
| Morgan | 100 | `e7443c3af09b8d563c9cf8362b0b9a2b0417834411c255bf0a29333a9a850985` |
| Riley | 100 | `9c009ec084c23c0a67896b4897c916a8818bfa801fed6d8fcfb2e2e438a1e677` |
| SQuAD | 1,204 | `65bfbba825976821e72c225c6e20d534eac7a294a1fafd15163340b08c130970` |
