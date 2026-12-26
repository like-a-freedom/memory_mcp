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
