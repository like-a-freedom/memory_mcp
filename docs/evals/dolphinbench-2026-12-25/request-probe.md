# Does the actor omit useful search words?

Exploratory follow-up fixed after grading and before replaying the
verbatim requests. This is separate from the [original protocol](../DOLPHINBENCH_FULL.md).
An [earlier replay](../RECALL_QUERY_ORDER.md#three-frozen-histories)
on 60 tasks found different results for short clues and entire requests.

## Question

A strict search can miss an earlier event because it requires the
current target or a date. Even when made optional, the words the actor
chose might omit the context the user supplied. Does a single page
using all visible request words find additional evidence, and which
evidence does it displace?

## Fixed comparison

Use all 482 tasks with a successful search before the first checked
request. Reopen each original first page at its recorded clocks on the
frozen server. Require the same response except for opaque handles.
Keep its detail and window. With that snapshot, compare two separate
calls with only optional clues.

1. Copy the actor's original search string to `hints`.
2. Copy the entire released request to `hints`, after checking that it
   was visible verbatim in the user message. Exclude the harness date
   prefix. Do not select or edit terms. Do not use the action, scoring
   rules, later turns or source annotations to build the search.

Use local read-only copies and the same frozen mapping. Allow no
inference and no follow-up pages. Record any invalid request. Repeat
on the revised server and report disagreements. Do not pool the two
builds or revise grades.

## Measures

Compare fact links, gains and losses on replacement, complete source
text, full sets of links, unlisted items and primary text bytes. For
each alternative, count extra links beyond **all** the actor's early
primary evidence, including tasks that would still have an incomplete
set. Split by pass and failure. Report the overlap between the gains.
Check the subset where the actor's opening contains a number separately.
An extra listed message need not contain the decisive detail. Nothing
here measures whether the actor would have used it successfully.
