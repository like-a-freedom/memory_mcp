# Depth of an optional search

## Diagnostic question · 26 December, before this replay

The exploration after grading left 76 unlinked fact occurrences in
51 failures and 21 in 15 passes. It tried the opening words as
optional clues only on the **first** page. How many of these sources
are further down that same selection? How many become visible in
a narrower time partition?

Keep the 185 graded tasks with a read and incomplete links before the
first required change, message or submission. Include the 66 passes.
The input table `effect.csv` has SHA-256
`abae0f5929a60b58f34103a20443258dffeaa1933f5fd85bc175596008fddbaf`.
Use the frozen stores. Replay the first successful search as recorded,
including both clocks. Reject a changed original page. On the returned
snapshot reuse the original words as `hints` only. Keep the original
detail level, dates, scope and window. Do not feed any variant to an agent.

1. Reproduce the optional opening and check it against the earlier
   result. Follow its cursors until exhaustion. Check clocks, source
   fragments, coverage and ordering. Count primary text bytes, pages,
   distinct items and links on pages one, one through two and all pages.
   Compare the first overview page separately. A list of sources does
   not show whether an excerpt contains the answer.
2. On the first two pages, estimate the cost of following a cursor
   whenever available without using labels. Report the added links
   for all tasks and separately for the 97 outstanding occurrences.
   Count tasks with enough unused tool calls separately. Do not claim
   the actor could repeat a call on an expired handle.
3. For searches hitting the selection bound without an existing window,
   also split by observation day as in the main replay. Check inclusion
   of the unpartitioned selection. Cap the diagnostic at 1,024 pages per
   opening. Partitioning changes the candidate pool and can change rank.
4. Compare the frozen and revised stdio servers. Stop on differences
   in stable page content, on a missing source fragment, a changed
   eligibility boundary or an exhausted traversal. Keep raw text and
   opaque handles private. Report coverage changes separately for
   failures and passes. These observations cannot change the grade,
   identify a new policy or establish that a search should be broader.

## Matching within a known day · exploratory extension

The first partial traversal found both late matches and unresolved
links. Before testing why, keep **all 97** occurrences from the
original residual set. Those recovered by traversal are controls.
Use the **listed date only after grading** to remove most competition.
This is deliberately unavailable to an agent and cannot estimate a
deployable policy.

1. For each distinct listed source, read the full text by ID at the
   original opening clocks, on its UTC observation day. Verify the
   source and record any visibility failure separately.
2. Keep the opening words as optional clues and retrieve every primary
   item on that date. Check for selection limits and count reachable
   sources. Compare with the prior traversal. A source may have
   several valid alternatives on different days.
3. Use maximal Unicode alphanumeric runs in the opening as individual
   strict queries, deduplicating by case. Keep digits. In each listed
   source count the distinct probes that returned that same source.
   Never combine hits from different alternatives into joint support.
   Keep the highest count across alternatives per occurrence. Track
   the other primary IDs returned by each probe on the same day.
4. Compare zero, one and several successful probes in reached and
   unreached cases. A probe measures server behavior, not exact
   database tokens. Inflections, codes and dates can behave differently
   under optional and strict search. Any disagreement or cap is a
   reason to inspect the diagnostic before interpreting a result.
   Recheck stable pages on both binaries and keep raw text private.

## Results · after grading

The [185 opening chains](depth.csv) matched across the original and
`16082f44`. We checked the recorded first page, optional opening,
overview, every continuation and every diagnostic partition, ignoring
only opaque handle values. No throttling or truncated traversal.
We used no model calls. Neither actor nor judge saw these probes.

### Relative to what was visible before the effect

| Optional search | Added links out of 205 in failures | Failures helped / fully covered out of 119 | Added links out of 104 in passes | Passes helped / fully covered out of 66 |
|---|---:|---:|---:|---:|
| First page | 58 | 36 / 29 | 38 | 25 / 23 |
| First two if available | 75 | 46 / 37 | 45 | 31 / 28 |
| All selected pages | 123 | 70 / 66 | 64 | 44 / 40 |
| Also partition by observation date | 163 | 95 / 89 | 83 | 54 / 51 |

These are cumulative gains. The first page in the 185 tasks cost
928,790 bytes of primary text, the second 941,682 more across 173
available cursors. Only 158 tasks had two spare calls. Page two added
a new link in 17 tasks, 15 within that budget, nine of them failures.
An alternative overview opening cost 405,615 bytes and added 102 links
versus 96 for the ordinary opening. Shorter excerpts can hide the key
detail. Count the cost of verifying the full message.

Exhausting optional selections took **3,086 pages**, 10,840,671 bytes
of primary text and 10,826 distinct IDs summed per task. The median
was eight pages, p95 83 and maximum 137. Only 15 tasks had enough
unused calls. Of 185 openings, 165 hit the selection bound. None
had an existing window. Diagnostic partitions consumed **15,092**
additional pages, including intermediate limited pages. Every
originally selected primary ID appeared in its partitioned results.

### Relative to all previous probes combined

The earlier diagnostics left **97** gaps across both outcomes.
Of these, **30** appeared later in the optional selection, **24**
only after partitioning and **43** remained absent. Partitioning
varies the candidate pool. It is not a cheap or label-free strategy
for an agent to discover the right date.

We tested [all 97](day.csv) on their listed observation days. Per
binary, the 66 openings led to 71 groups of direct reads, 71 optional
searches and 588 strict single-run searches. None needed a second
page or reported a selection limit. All 97 full sources were
readable. The day-specific optional search returned exactly the
same 54 occurrences as the exhaustive comparison. Overlapping fact
requirements can refer to the same item. Count a probe once per
task and day, a fact once per requirement.

| Group | No single probe found the source | One | Two or more |
|---|---:|---:|---:|
| Reached in failed tasks | 0 | 0 | 45 |
| Still absent in failed tasks | 10 | 17 | 4 |
| Reached in passed tasks | 0 | 0 | 9 |
| Still absent in passed tasks | 3 | 5 | 4 |

The eight exceptions in the last column came from four tasks. Three
missing links in Alex 078 shared a quoted opening, and Riley 182 used
negation. Both cases can trigger all-term matching. In the successful
controls Riley 168 and 191, fewer than two matching alphabetic runs
appeared outside tokens containing digits. A fragment of a code does
not supply an independent topical clue. We repeated the probes to
classify the matched runs and verified the original page digests.
See the [search contract](../../superpowers/specs/2026-12-13-agent-memory-interface-design.md).

**Limit of this diagnosis.** We already supplied the right day.
Even then, 22 of 51 positive individual probes counted per unresolved
occurrence also returned other primary items. An extra item need not
be wrong. A broad one-word fallback still requires a separate study
of incorrect matches, cost and negative cases.
