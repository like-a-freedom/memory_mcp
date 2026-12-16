# Recall checks for the 3.2.1 patch

16 December 2026 UTC

The downloaded [v3.2.0 macOS ARM64 executable](https://github.com/like-a-freedom/memory_mcp/releases/tag/v3.2.0)
and a local ARM64 debug build of `88fa6223` returned the same ordered
source IDs for all 1,900 ordinary search openings. With `hints`, top-five
coverage held steady on TyDi and rose by three questions on FiQA. Two
Russian questions lost a first-place hit. These are regression checks
on previously studied data. They give no new agent grades or timing
comparison.

## Public questions

Use the [TyDi Gold Passage selection](RECALL_TYDI_TRANSFER.md#protocol-fixed-before-retrieval)
with all 812 Russian and 440 English questions and 1,207 distinct sources.
Use the [reduced FiQA pool](RECALL_LITERAL_EVIDENCE.md#independent-transfer)
with 648 test questions. Of 5,000 sampled documents, 4,994 were stored.
All questions kept a listed source. The pool includes positives by
construction, so results do not represent full-corpus BEIR performance.

Each arm reads independent copies of the same frozen store. Verify each
stored text and observation date by ID. Rotate the first arm by question
ordinal within the dataset. Send the original question verbatim with
`detail: "overview"`, no client expansion and a single opening. Use
`valid_at` at 00:00 UTC on 3 January 2020 for TyDi and 2 January for FiQA.
Verify returned excerpts at their offsets. Retain every question, counting
errors as misses. Freeze the response lists before joining the labels.

| Corpus | Arm | Selector | At 1 | At 5 | At 8 | MRR@5 | Empty |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: |
| TyDi, 1,252 | A · 3.2.0 | query | 345 | 361 | 361 | 0.28144 | 808 |
| TyDi | B · 3.2.0 | hints | 755 | 860 | 872 | 0.64085 | 228 |
| TyDi | C · patch | hints | 753 | 860 | 873 | 0.63992 | 228 |
| TyDi | D · patch | query | 345 | 361 | 361 | 0.28144 | 808 |
| FiQA, 648 | A · 3.2.0 | query | 68 | 107 | 114 | 0.12901 | 353 |
| FiQA | B · 3.2.0 | hints | 246 | 358 | 388 | 0.44522 | 56 |
| FiQA | C · patch | hints | 248 | 361 | 391 | 0.44933 | 56 |
| FiQA | D · patch | query | 68 | 107 | 114 | 0.12901 | 353 |

At five, both builds found the listed source on 177 English and 184
Russian questions with `query`, and 365 English and 495 Russian questions
with `hints`. No TyDi question changed hit status at five between B and C.
On FiQA the patch gained four hits and lost one. Comparing A with B
measures the effect of using optional clues in the release. Comparing B
with C isolates the change between builds for that selector.

For TyDi, repeat each opening on the same snapshot using the observation
window for the opposite day. No returned item crossed the requested
boundary. With the designated source excluded, both builds still returned
at least one item for 118 questions with `query` and 729 with `hints`.
Another source might answer the question. Verify a topical match before
using it. The 7,600 ordinary and topical openings and 5,008 window
controls completed with zero errors and zero retries.

## Page boundaries

The [page renderer](../../crates/memory-mcp/src/memory/continuation/page.rs)
formerly reserved space for a cursor, a large offset and associated
guidance even on a final page. Overview also reserved space for preview
warnings before any source had been shortened. The patch counts a
complete ending and a continuation separately. It keeps the 32 KiB
serialized payload cap, citation limits, authorization and selection order.

[Regression tests](../../crates/memory-mcp/tests/agent_pages.rs) cover
escaped content, repeated IDs and large attributions. A separate stdio
check varied the sizes of escaped bodies around the limit. Reassemble
the complete items, measure their serialized size with the terminal
metadata, and check each returned page independently.

| Deliberate boundary cases | Reads | Fit within 32 KiB | One page in 3.2.0 | One page with patch |
| --- | ---: | ---: | ---: | ---: |
| Two full texts | 10 | 7 | 2 | 7 |
| Single attributed text | 12 | 8 | 2 | 8 |
| Two short texts in overview | 14 | 10 | 2 | 10 |

All 11 larger responses still took two pages. A 32,768-byte attributed
response fit exactly. At 32,769 bytes, the cursor restored the remainder.
These cases deliberately concentrate on the boundary. Their frequency
in normal use is unknown.

A second check used 52 ID lists at each of the four detail levels.
Across 1,320 requested positions per build, including 312 unavailable
positions, the two runs required 2,052 and 2,039 pages. Thirteen reads
became shorter and none longer. Verify every segment, offset, snapshot,
preview flag and cursor until exhaustion. During the brief-detail stress
run the release returned six retryable rate limits. Retrying the identical
cursor completed the read. The patch run needed no retries. The runs
differed in wall time, so this says nothing about throughput.

On FiQA questions 315, 396 and 539 an intermediate build (`fb576a33`)
showed 59 of 64 positions on page one after guidance grew by 56 bytes.
The release and patch both showed 60 then four. Following the cursor gave
the same 64 items in order. With the patch the first pages occupied
32,760, 32,765 and 32,736 bytes respectively.

## Recorded agent searches

Repeat the [234 recorded searches](RECALL_QUERY_ORDER.md#recorded-agent-requests)
on `fb576a33` and the patch. Normalize only opaque cursor and snapshot
tokens to their presence. All 218 ordinary and 16 topical first responses
matched. Following the topical cursors on both builds gave the same
source order and 129 pages. The [pre-action accounting](RECALL_QUERY_ORDER.md#what-was-new-by-the-first-action)
explains why additional source appearances need not increase the evidence
available to the agent. Keep the [paired task results](DOLPHINBENCH_DISCOVERY.md#agent-results)
separate.

### What changed from the agent trial?

The comparison above isolates the patch from an intermediate build.
For the [last paired trial](DOLPHINBENCH_DISCOVERY.md#offline-follow-up),
also compare each original server with the local `88fa6223` build.
Replay each arm's own openings on its frozen history. Use the same
two timestamps, detail and window. Never reuse a cursor across builds.

| Original searches | Openings | Changed primary ID lists on page one | First page | All pages | With expansion |
| --- | ---: | ---: | ---: | ---: | ---: |
| Reference | 57 | 0 | 30/67 | 32/67 | 33/67 |
| Discovery | 63 | 7 | 40/67 | 41/67 | 43/67 |

**Each build reached the same number of task–fact pairs at every stage
of each attempt.** Seven openings across six discovery attempts changed
order or membership. The two additional query–fact matches both occurred
in one attempt. Other openings already covered those facts. No opening
lost a listed fact or changed from empty to nonempty.

The original servers returned 699 pages through exhaustion and another
546 under eligible strict-query expansion. These counts include offline
reads the agent never requested. A listed ID need not expose the relevant
passage. This replay measures neither full text before action nor new
task completions. The 120 openings overlap the larger replay above.

Join the [patch counts](dolphinbench-discovery-patch-2026-12-16.csv) to the
[original counts](dolphinbench-discovery-replay-2026-12-15.csv) on `persona`,
`task` and `arm`. Keep leading zeros. Compare `patch_facts_*` to `facts_*`
on each row. Sum `changed_queries` by arm. The [diagnostic](../../crates/eval-harness/participants/dolphinbench/study_diagnostics.py)
counts gains and losses per opening, then counts each fact once per
attempt at each stage. The [replay procedure](DOLPHINBENCH_LOCAL.md)
requires private stores, binaries and receipts.

## Rechecking the numbers

The [question rows](recall-release-3-2-2026-12-16.csv) use the corpus
ordering defined above. Each arm column gives the first one-based
position of a listed source, or zero when absent. Count ranks 1 through
*k* for hits at *k*. For MRR@5 average the reciprocal of ranks 1 through
5, assigning zero to the other questions. `n_` counts primary items and
`excluded_` counts items on the TyDi control. Blank control columns are
inapplicable to FiQA. `ordinary_` compares A with D and `topic_` compares
B with C. `order` counts any list difference and `members` counts a
difference in the set. The CSV omits source text, identifiers and handles.

| Input or receipt | SHA-256 |
| --- | --- |
| Published macOS ARM64 CLI | `9bf43c4123f610964e19c83b9ca655af075ec4db7743f2a7523773d04b219363` |
| Local build before the version bump | `46fad0f6737d166a67de04b77ecd935fc9484c8d6198ea10cd156041e6616909` |
| Public question protocol | `47ffe1f45c3dee54875d452e13a6271e0cb123f8e50cbc5add078aae3fdc3c5a` |
| TyDi trace | `af0e673e20951e74e21b8d1ca635a673f37d1416534b478086277ffa470c8c1b` |
| FiQA trace | `89458cdb5ce5ed8623450266206fc9d1ffe52053da38b440fd39d2514d3ed9a2` |
| Question rows | `1df3f22946ebe08e3ccf3e797e40bd294e0b5e0e15fe8bb30f8c331cc882e419` |
