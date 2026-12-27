# How much more could the agent read from the same source?

## Registration · 27 December 2026

Use the [185 graded tasks with missing links](dolphinbench-2026-12-25/effect.csv)
before the first checked **effect** request. We know the earlier
aggregate results, including the [masked review](PASSAGE_REVIEW.md).
The question is how much additional text one addressed read could
expose. It cannot tell us whether that text would change an action.

### Measure exposure before attaching outcomes

1. Select the 185 keys and effect boundary only. Check transcript
   digests against the earlier source replay. Use actual reply order
   and never count replies received after proposing the effect.
   Resolve every available primary item and other preview to its
   stored text and exact Unicode interval. Reject mismatches. Track
   missing IDs, refusals and unavailable items separately.
2. Count each task and source once. Group primary-only, preview-only
   and sources seen in both. Merge overlapping or touching intervals
   for coverage only. Subtract the union of **all** earlier views,
   across calls within the task. Count initial completeness, later
   completion and remaining unseen text separately. Keep bytes and
   Unicode positions distinct. No phrase matching across intervals.
3. For each incomplete source probe one full-detail page addressed
   only to its ID under each distinct original scope. Use read-only
   clones, the original 3.4.0 binary, unchanged memory grant, both
   original clock cutoffs and the same applied observation window
   if any. Try the original snapshot. If it is rejected as a
   connection-local token, reissue with its two explicit cutoffs only
   on that verified frozen copy and report this separately. Never
   drop an applied filter. Check the returned scope, citation, ID and
   offsets. Record unresolved scopes or unavailable sources. Stop on
   any access, content or clock drift. Leave any further cursor unused.
   Never assume access just because an ID appeared. Report calls, bytes
   and time. Completed texts need no further request.
4. Freeze the exposure table before joining source lists, review labels
   or grades. Multiple opportunities summarize **possible** reach of a
   single read of that source. Do not concatenate alternative replies.
   Count a source once for any increase. Sum new bytes once per source
   using the largest increase across scopes and label it as an upper
   bound. Do not assume a client can select the right ID or afford an
   additional call in every task.

### What would justify another test?

Join to missing fact positions after capture. Use the same primary
link rule as the effect ledger. Distinguish an already complete
preview from one with new text. Count each position once even if
multiple sources qualify. Check residual positions after all prior
probes and the 41 masked comparisons separately. For those comparisons
use only the qualifying alternative sources, not another message
from the task. Keep passes as controls.

Test a fresh read policy only if at least six failed tasks across
at least two histories could add text from a listed source for a
missing fact, or at least three reviewed failures across two histories
could expand an alternative in a comparison without two Same ratings.
These are triage thresholds. With unresolved reads, give bounds.
If neither threshold is reachable, defer expansion and investigate
conditions held in different messages. No product changes, historical
regrading, model calls or use of reference labels to choose a read.

## Results · few gaps had more text to read

An addressed page could add text from a listed source for **four of
205 missing fact positions in three of 119 failed tasks**. All three
tasks came from two histories. In the 13 reviewed failures the agent
already saw all 25 distinct alternative messages in full. Two
messages appeared in two tasks each, giving 27 task–source pairs.
The eligible failure counts, three and zero, fell below the respective
thresholds of six and three. Defer a general instruction to open
longer records. Look for conditions in other messages.

### What the agent saw

Before the first attempted effect, 172 of the 185 tasks had at least
one source on screen. The 384 memory calls included three errors.
All 1,842 primary items and 156 previews resolved to exact stored
intervals. There were no unavailable items or missing IDs. Repeated
views of a source count once within a task.

| Views | Sources | Full at first sight | Completed later | Still partial | One page added text | One page completed |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Primary only | 1,657 | 1,593 | 9 | 55 | 44 | 40 |
| Both | 15 | 2 | 12 | 1 | 0 | 0 |
| Preview only | 129 | 7 | 0 | 122 | 122 | 106 |
| Total | 1,801 | 1,602 | 21 | 178 | 166 | 146 |

The 178 partial sources occurred in 28 tasks. In 25 tasks (16 failures,
nine passes) at least one source could show more. The upper bound
across all sources was 380,124 new UTF-8 bytes out of 552,693 unseen.
The first addressed page can repeat an excerpt. A later cursor could
still reveal more in that case.

### Which missing facts could gain text?

Count a fact position once per task. The [original rule](dolphinbench-2026-12-25/README.md#before-the-first-effect)
requires a listed **primary** source. A preview, even a complete one,
can therefore appear in a gap. Entries give positions / distinct tasks.

| Grade | Missing | Listed in a preview | Already complete | Could add text | Could add text in the residual set |
| --- | ---: | ---: | ---: | ---: | ---: |
| Fail | 205 / 119 | 5 / 4 | 1 / 1 | 4 / 3 | 0 of 76 / 51 |
| Pass | 104 / 66 | 8 / 6 | 1 / 1 | 7 / 5 | 0 of 21 / 15 |

Residual means missing after the exploratory searches and optional
opening in the effect ledger, before the [later depth study](dolphinbench-2026-12-25/clue-depth.md).
No residual position had a listed preview. This follows from the
overlap with earlier searches. It is not independent confirmation.

In the [masked review](PASSAGE_REVIEW.md), 15 comparisons came from
failures. Eight in six failures lacked two Same ratings. Even in
these eight, every qualifying alternative source was already visible
in full at first sight. In 26 comparisons from passes, one could
expand an alternative, and both readers had already marked that
comparison Same. These checks say nothing about the usefulness of
the extra text or the cause of an incorrect action.

### Read scope and cost

We used the [original 3.4.0 executable and frozen histories](dolphinbench-2026-12-25/README.md)
on disposable copies with the read grant only. We checked the binary
digest, history inventories, mappings and receipts. All 193 original
snapshot attempts returned `snapshot_invalidated` on new connections.
All 193 fallback reads succeeded with both original cutoffs, no applied
window and the same `unversioned_sources` limitation. We verified each
returned ID and excerpt against the original text. This reconstructs
access at the two cutoffs on the frozen data. It does not restore a
live connection or measure how long a snapshot lasts.

The 386 calls took 2.384 seconds in total inside the call timer.
Median time per scope including the refusal was 12.072 ms and p95
was 14.723 ms (nearest rank). Compact structured replies totaled
718,607 UTF-8 bytes including refusals, excluding transport framing.
Of the 193 pages, 179 added text and 35 offered a further cursor.
Repeated scopes of a source gave identical byte gains. No unresolved
reads, model calls, external actions or grade changes.

### Recount

[Trace](spans/trace.csv), [sources](spans/sources.csv) and
[access](spans/access.csv) were frozen in `6f071945` before the join.
Use persona and zero-padded task throughout.

* Source numbers follow first appearance within the task. Each
  bounds entry gives the one-based tool reply, p for primary or x
  for preview, then start and exclusive end in Unicode scalars.
  Merge within source. Subtract seen_bytes from bytes for the unseen
  UTF-8 count. The first interval alone determines first_full.
* Access rows use the first reply (at) for each distinct snapshot,
  pair of clocks and applied window per partial source. Compare
  the new prefix with the merged intervals. Take the maximum
  bytes_added per source. Complete means the resulting union covers
  the whole text. The us column sums call times in microseconds.
* [Gaps](spans/gaps.csv) uses the one-based fact_index from the
  [five-word rows](scope/phrases.csv). Listed and alternative are
  space-separated source numbers. An empty field means none. The
  corresponding added columns keep only sources that gained text.
  The [delivery mapping](spans/bridge.csv) joins all 73 qualifying
  [observations](scope/reuse.csv) by task, fact_index and delivery.
  Use only those sources for each [reading](scope/readings.csv).
  Review is same for two Same ratings, other for the rest and
  empty outside the reviewed set. To count distinct messages across
  tasks, use persona and source from the observations table. Source
  numbers in the delivery mapping are local to each task.
