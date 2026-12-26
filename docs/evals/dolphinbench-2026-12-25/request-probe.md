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

## Results

The [482 comparisons](requests.csv) all reopened successfully.
Both variants returned valid pages. Repeating the 964 optional calls
on the revised build reproduced the same pages apart from opaque
handles. No request or source text is included in the CSV.

| Actor's opening | Tasks | Links using actor clues / required | Links using request | Gained / lost using request | Tasks with all links, actor / request |
|---|---:|---:|---:|---:|---:|
| Contains digits | 263 | 403 / 574 | 279 | 36 / 160 | 168 / 114 |
| No digits | 219 | 241 / 440 | 159 | 27 / 109 | 114 / 76 |
| Total | 482 | 644 / 1,014 | 438 | 63 / 269 | 282 / 190 |

Of the 482 first-page comparisons, 165 covered every required fact
both ways. The request completed a set the actor clues did not in
25 cases. The reverse happened in 117. This compares two optional
searches. The actual opening had mandatory terms.

| Alternative added to all early evidence | Extra links | Tasks gaining a link | Tasks completing the set | Failed tasks gaining / completing |
|---|---:|---:|---:|---:|
| Actor clues | 97 | 64 | 54 | 36 / 28 |
| Entire request | 64 | 43 | 36 | 29 / 24 |

Among failures, 16 gained only from actor clues, nine only from the
entire request and 20 from both. Among passes those counts were 17,
three and 11. The alternatives shared 46 extra fact occurrences.
`both_new`, `only_actor` and `only_request` count **links**, so a task
can have both shared and distinct additions. `seen` excludes previews.
`full` requires a complete message and `spare` means the recorded
trajectory used fewer than seven tool calls.

A larger prompt returned fewer bytes on aggregate and produced more
pages without a link (251 versus 151). The experiment cannot separate
ranking, vocabulary, the number of matching clues and extra constraints
implied by the wording. For a fresh test vary one aspect of a request
at a time while preserving the same decision and scope.
