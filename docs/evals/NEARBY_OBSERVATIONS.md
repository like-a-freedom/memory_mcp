# Are missing sources close in time to visible messages?

## Registration · 27 December 2026

A [longer read](SOURCE_SPANS.md) offered little new text from listed
sources in failures. Before spending calls on another message, test
whether a **different** listed source was observed within 24 hours
of something the client could see. The earlier [known-day test](dolphinbench-2026-12-25/clue-depth.md)
used the date of the missing source. Here all anchors come from
actual replies. Observation time can differ from event time.

1. Keep all [185 tasks](spans/trace.csv) and the first checked effect
   boundary. Verify every visible observed_at against the frozen
   receipt-backed records. Only use timestamps returned to the agent.
   Freeze counts and candidate sets before joining outcomes.
2. Use the first primary item ever received before this boundary as
   a fixed anchor. Separately take the union around **all** primary
   and preview timestamps as a generous ceiling. Include tasks with
   no anchor as zero. Subtract every ID already visible anywhere in
   the task, even in a preview. Deduplicate IDs within each arm.
3. For each anchor t compare the half-open interval [t − 24h, t + 24h)
   with the same interval shifted seven days earlier and seven days
   later. Use absolute instants. Keep overlaps and edge effects.
   Count all stored observations inside each interval, ignoring
   rank, eligibility, first-page limits and cost. This overstates
   what a live client might read. Never use a listed date to select
   a window. Tabulate the candidate volume, including nonmatches.
4. Join only after freezing. A missing position qualifies once if
   any listed source falls in the candidate set. Split failures
   and passes. Show tasks with any and all gaps covered, residual
   positions from the [effect ledger](spans/gaps.csv), and the
   [reviewed comparisons](scope/readings.csv) without two Same
   ratings. Report overlap with the shifted controls. No action
   or evidence sufficiency claim.

Prioritize a real bounded lookup only if the fixed anchor reaches
at least six failed tasks across two histories, at least three
more tasks than each shift, and at least three failures still have
a spare call and a gain beyond **both** the optional opening and
the latest unused cursor. Compute that last comparison per fact
position. Otherwise defer this rule. The all-anchor ceiling cannot
promote the rule or choose a replacement. No changes to grades,
the agent or the server.

### Frozen inputs

The [candidate counts](spans/windows.csv) use the 13,537 stored
messages across three histories. All 1,998 displayed timestamps
matched their original observation instants. Both arms have anchors
in 172 tasks. First uses one instant, all uses the union around
distinct instants per task. Before and after refer to the shifts.
The private candidate sets have SHA-256
`665ce4d3be4868d45eb3cc8f9c657c3d45b3f2824f3f9125fc97fae0f50c08cb`.

To reconstruct the digest, sort by persona and padded task. Encode
a JSON array of triples [persona, task, sets]. The keys of sets are
the six count columns ending in before, center or after. Values are
sorted zero-based positions in each history's original session
order after excluding rejected entries. Sort object keys and use
compact JSON in UTF-8 with no final newline.
