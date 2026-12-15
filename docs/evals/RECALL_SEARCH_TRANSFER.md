# Does an agent get the evidence in time to use it?

15 December 2026 · Local source retrieval experiment

[Results](#results) · [Task coverage](recall-exposure-2026-12-15.csv) ·
[Query costs](recall-cost-2026-12-15.csv) ·
[Paired transfer data](recall-transfer-2026-12-15.csv)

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

## Results

The registered target was **49 of 61** historical task–fact pairs on
ordinary first pages. The candidate reached **43**, up from **36**.
The number missed fell from 25 to 18, a 28% reduction. Supplemental
previews brought another three sources into view. The primary target
remains unmet. The independent result depends strongly on the query style.
Direct questions improved substantially. Re-finding a note with three
words taken from its text was already much easier.

The registration is in `aec43545` and the freeze is in `e59e537f`.
All comparisons below run from `02d311b1` to `8f95994c`.
Both binaries opened read-only copies of identical stores, with embeddings
disabled. The three histories contain 5,010, 3,399 and 5,128 accepted
observations respectively. The separate paragraph store used batches of
16 and verified every source by ID. Every expected response arrived.
No model or judge was used for this experiment.

### Development replay

Count a fact once if any of its listed messages appears in any applicable
opening. A single message can support more than one fact. Full means that
the entire text of a listed source was present in one primary item.
The original calls and clocks were reused. A snapshot handle from a
different process was replaced with its two recorded cutoffs.

| Searches and unit | Rank 1 | Ranks 1–5 | Primary page | With previews | Full text |
| --- | ---: | ---: | ---: | ---: | ---: |
| 57 historical calls, 61 fact references | 25 → 29 | 35 → 38 | 36 → 43 | 36 → 46 | 35 → 42 |
| Same calls, 29 tasks with all references | 8 → 11 | 12 → 14 | 12 → 15 | 12 → 17 | 11 → 14 |
| 108 short descriptions, 108 targets | 33 → 37 | 64 → 72 | 77 → 87 | 77 → 87 | 6 → 8 |
| Prior baseline's 17 calls, 14 references | 8 → 8 | 11 → 11 | 11 → 11 | 11 → 11 | 11 → 11 |
| Prior candidate's 19 calls, 14 references | 3 → 3 | 9 → 9 | 9 → 9 | 9 → 9 | 9 → 9 |

No previously exposed listed reference was lost at any of these cutoffs.
This does not imply identical order or irrelevant results. Both prior
actor paths kept the same complete-task counts, six and five out of eight
respectively. The additional four calls on the one-sided attempt exposed
no listed source on either build. Four of the 61 historical references had
no read to replay. Search ranking cannot affect those four under fixed calls.

### Transfer

One opening on each build per question. Parentheses after primary coverage
give paired gains and losses. A source may be present even when only a
prefix fits. The first-page denominator includes misses and empty pages.

| Targets | Rank 1 | Ranks 1–5 | Primary page | With previews | Full text | Empty |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Alex, 100 | 55 → 57 | 82 → 83 | 92 → 92 (+0/−0) | 92 → 94 | 92 → 92 | 0 → 0 |
| Morgan, 100 | 42 → 47 | 57 → 63 | 61 → 67 (+6/−0) | 61 → 82 | 58 → 64 | 0 → 0 |
| Riley, 100 | 56 → 60 | 84 → 86 | 89 → 91 (+2/−0) | 89 → 92 | 89 → 91 | 0 → 0 |
| All notes, 300 | 153 → 164 | 223 → 232 | 242 → 250 (+8/−0) | 242 → 268 | 239 → 247 | 0 → 0 |
| SQuAD, 1,204 | 75 → 450 | 79 → 484 | 79 → 485 (+407/−1) | 79 → 491 | 67 → 425 | 1,115 → 571 |

For the 300 notes, the rank-one change was +11/−0 and the top-five change
was +9/−0. On SQuAD these changes were +377/−2 and +406/−1. One formerly
first result moved to second. The other remained available as a preview
behind a long first source. The large improvement on natural questions
comes from a low baseline. A relevant paragraph still ranked first on
only 37.4% of questions.

**Cost of broader matching.** Of 544 previously empty answers that produced
results, 404 now exposed the annotated paragraph in the primary list and
four more in a preview. The other 136 returned different paragraphs. Across
all questions, nonempty primary lists missing the target rose from 10 to
148. The fraction of nonempty lists containing the target dropped from
79/89 (88.8%) to 485/633 (76.6%). Another paragraph might also answer
the question. This is a target-presence measure, not a judgment of every
returned passage. The selection includes no questions requiring abstention.

An exploratory split by opening helps explain the difference. Of the 935
questions ending in `?` and starting with an English interrogative recognized
by the candidate, primary coverage rose from 18 to 424. Among the remaining
269 it stayed at 61. This comparison bundles changes and cannot isolate a
single feature. Neither panel measures reading comprehension or task success.

### Time and payload

Milliseconds measure one local first page. The development rows pool both
orders for latency and count one pass for bytes. Both passes agreed on
ordered primary items, supplemental previews, limitations and presence of
a cursor on all queries. The timings include concurrent local work.
The largest measured page was 32,690 bytes under a 32,768-byte limit.

| Calls per build per pass | Median ms | P95 ms | Bytes | Empty calls |
| --- | ---: | ---: | ---: | ---: |
| Historical, 57 | 71.9 → 92.1 | 143.4 → 326.9 | 373,380 → 435,670 | 17 → 12 |
| Descriptions, 108 | 78.0 → 132.4 | 259.4 → 477.8 | 534,886 → 670,837 | 3 → 3 |
| Earlier baseline, 17 | 90.6 → 94.4 | 766.1 → 747.5 | 131,861 → 132,982 | 4 → 4 |
| Earlier candidate, 19 | 78.9 → 87.2 | 293.4 → 290.2 | 114,388 → 120,763 | 4 → 4 |
| One-sided, 4 | 108.7 → 118.9 | 1,287.0 → 1,271.2 | 54,741 → 56,325 | 0 → 0 |
| Notes, 300 | 65.9 → 68.0 | 172.4 → 180.0 | 961,091 → 1,050,789 | 0 → 0 |
| SQuAD, 1,204 | 32.6 → 59.1 | 71.7 → 99.5 | 669,868 → 1,554,886 | 1,115 → 571 |

Across 205 development openings, median latency rose from 78.7 to 112.2 ms
and p95 from 259.4 to 417.8 ms. Additional related results account for
much of the extra work. More selective retrieval and verification of
partial evidence are higher priorities than simply returning more text.

### Reading the evidence files

The development tables join on panel and ordinal. In the coverage file,
each value counts qualifying fact references out of `fact_count`. Sum by
panel, or count rows equal to that denominator for task completeness. The
cost file has one row per query. In the transfer file ordinal restarts at
one per panel. Blank rank means absent. `n` counts primary results.
`complete` and `partial` refer to the target in that list. A preview rank
is a position within the supplementary list only. `size` counts compact
UTF-8 bytes of structured content. The files omit private text, handles
and source identifiers.

## Separate controlled checks

These are post-freeze diagnostics of supported lexical and temporal
constraints. They do not measure free-form precision. The candidate also
passed the native `agent-lifecycle` and `agent-memory-smoke` profiles and
offline rescoring, one and two trials respectively.

Store `{subject} shipped linen crates via depot {value}.` for each of the
twelve rows below at 2023-04-04 00:00 UTC. Use `tool_observation`. Verify
by ID, then query read-only clones at 2023-04-05 00:00 UTC. The third
column gives a near miss for each literal.

| Subject | Value | Near miss |
| --- | --- | --- |
| Auburn | A-7 | A-70 |
| Birch | 71 | -71 |
| Cedar | 45% | 45 |
| Dapple | 9.5 | 9 |
| Elm | 7kg | 7 |
| Flint | +4 | 4 |
| Granite | 5/8 | 5 |
| Heron | R24 | 24 |
| Ivory | 19:30 | 19 |
| Juniper | 8.0 | 8.00 |
| Kestrel | 8_4 | 84 |
| Larch | K-12 | K-1 |

Use `S` for the subject, `V` for its value and `W` for the near miss.
The table counts a result only when the expected source is the sole
visible item across primary and secondary lists.

| Query shape | Expected | Baseline | Candidate |
| --- | --- | ---: | ---: |
| `S linen crates V` | Strict | 12 | 12 |
| `What did S ship V?` | Strict | 0 | 12 |
| `Which crates did S ship V?` | Partial | 0 | 12 |
| `S shipped linen crates via velvet hangers` | Partial | 12 | 12 |
| `S shipped linen velvet windows hangers gravel cherry` | Partial | 0 | 12 |

All 36 partial results on the candidate had both the item flag and the
selection-level warning. The example with hangers illustrates the boundary.
The source supports linen and crates but says nothing about hangers.

Both servers returned **zero items on all 132 negative calls** per arm.
The eleven checks per row were as follows.

* Three near misses, `What did S ship W?`, `Which crates did S ship W?`
  and `S linen crates via depot W` with explicit expansion on the last.
* Two negatives, `What did S not ship linen crates via depot?` and
  `Which crates did S not ship?`, plus `Which "crates did S ship"?`.
* Three explicit expansions, `Orchid shipped linen crates via depot`,
  `S bought purple cherry wheels` and `S linen bought purple cherry wheels`.
  The absent-topic control repeats across rows.
* `What did S ship?` with an observation window before 2023-04-04 and
  `S shipped linen crates` with a knowledge cutoff at 2023-04-03 00:00 UTC.

The [integration tests](../../crates/memory-mcp/tests/agent_contract.rs)
also exercise withdrawal, pinned revisions and partial evidence across
cursors. [Identity checks](../../crates/memory-mcp/tests/agent_identity.rs)
exercise declared names and aliases. These controls do not establish that
the system can resolve arbitrary contradictions in natural language.

### Follow-up on the 29 historical tasks

The [stage table](dolphinbench-history-stages-2026-12-15.csv) uses the
history and ordinal in the [original exposure table](recall-exposure-2026-12-15.csv).
On the frozen candidate the 57 recorded queries exposed 43 of 61 linked
facts across 15 complete tasks. Including secondary previews raised that
to 46/17. Following all continuations reached 48/19. Explicit expansion
reached 51/21. Partitioning capped selections by observation time cost 24
extra pages and reached 53/22. Keeping the topic and numeric literals
reached 55/24. Topic alone added nothing further. Of the six remaining
facts, four had no query to replay. All 61 had stored sources.

These steps accumulate distinct task–fact pairs. The new server replay
ran after the original interaction. The broader probes are diagnostic
and cannot justify silently dropping constraints. See the
[new paired trial](DOLPHINBENCH_RECALL_TRIAL.md#where-additional-sources-were-found)
for an independent check on other tasks.
