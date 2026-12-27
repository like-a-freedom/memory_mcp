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

## Results · defer the date lookup

Around the first visible primary observation, **four of 119 failed
tasks** had any new listed source. The earlier week reached three
tasks and the later week none. All six missing positions in the
four tasks also appeared in the optional opening or the latest
unused continuation. The rule reached two histories but missed
the thresholds for reach (4 of 6), margin over the earlier week
(1 of 3) and additional opportunities with a spare call (0 of 3).

### Coverage and volume

Each cell gives **failures / passes**. The cohort has 119 failures
and 66 passes. The two arms use the first primary timestamp or
every distinct visible timestamp. Each task contributes a given
source once per arm and shift. A single source can cover multiple
fact positions. Only listed sources for missing positions count
in the second numeric column.

| Anchors and shift | Unseen sources | Of those, listed | Positions | Tasks with any | Tasks with all |
| --- | ---: | ---: | ---: | ---: | ---: |
| First, −7 days | 693 / 417 | 3 / 6 | 3 / 9 | 3 / 6 | 3 / 6 |
| First, centered | 573 / 335 | 4 / 4 | 6 / 6 | 4 / 4 | 4 / 4 |
| First, +7 days | 652 / 382 | 0 / 1 | 0 / 1 | 0 / 1 | 0 / 1 |
| All, −7 days | 6,723 / 3,935 | 15 / 8 | 22 / 11 | 14 / 8 | 11 / 8 |
| All, centered | 6,097 / 3,500 | 19 / 13 | 23 / 18 | 17 / 13 | 13 / 13 |
| All, +7 days | 6,750 / 3,891 | 9 / 2 | 17 / 3 | 9 / 2 | 8 / 2 |

The centered and shifted first-anchor hits were disjoint by task.
With all anchors, the centered set and earlier week shared five
failures (six positions) and four passes (four positions). Neither
grade shared a centered hit task with the later week. The two
shifted sets shared two failures (three positions) and no passes.
The histories have boundaries and uneven recording density.
These shifts describe alternative intervals, without estimating
chance coincidence or the effect of a date filter.

### Which gaps remained?

The entries count positions in failures / passes. There were
76 / 21 residual positions and 8 / 7 reviewed positions without
two Same ratings. Beyond requires both a spare call in the
archived attempt and absence of the position from **each** of
the two one-read alternatives. The alternatives can return different
positions. Their union can cost two reads.

| Anchors and shift | Residual | Reviewed without two Same | Beyond |
| --- | ---: | ---: | ---: |
| First, −7 days | 1 / 5 | 0 / 0 | 2 / 7 |
| First, centered | 0 / 0 | 0 / 1 | 0 / 1 |
| First, +7 days | 0 / 1 | 0 / 0 | 0 / 1 |
| All, −7 days | 7 / 5 | 0 / 0 | 13 / 8 |
| All, centered | 8 / 1 | 0 / 2 | 11 / 4 |
| All, +7 days | 1 / 1 | 3 / 0 | 12 / 3 |

Even with every visible instant as an anchor, the centered intervals
missed all eight reviewed positions in failures without two Same
ratings. Checking those intervals would put 6,097 previously unseen
sources in scope across failures. We have no evidence a client could
pick the useful ones, read them within budget or change an action.

### Recount

[Matching sources](spans/matching_sources.csv) counts distinct
candidates listed for **any missing position** per task.
[Window hits](spans/window_hits.csv) counts them per position.
Join to [gaps](spans/gaps.csv) by persona, padded task and fact_index.
Test each count for positivity before counting positions and group
by task before testing any or all. Hints and latest are flags from
the [earlier replay](dolphinbench-2026-12-25/README.md#before-the-first-effect).
Their task totals and union match the effect table. Take spare
from that table. All calculations used archived records. No new
search, model call, action or grade.
