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
