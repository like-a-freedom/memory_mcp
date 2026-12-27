# Do two passages support the same decision?

## Registration · 27 December 2026

The [wording screen](ALTERNATIVE_EVIDENCE.md#reuse-results--30-groups-for-32-tasks)
left 32 tasks in 30 groups. Review the evidence for all 41 flagged
fact occurrences. The unit is a comparison of two sets of texts
for a request. It is not a grade of the action or a determination
that the hidden fact statement is true. There is no model trial.

### Materials

One side contains exactly the qualifying unlisted primary excerpts
received before the first attempted effect. The other contains the
full stored messages listed for the corresponding fact, whether or
not they had been read. Preserve observation dates, deduplicate
identical excerpts of a single source, and never stitch partial
fragments. Verify every pair against the frozen reuse ledger.
Use the original dated request. Do not show the answer, expected
action, grades, labels, task IDs, fact statements, source lists,
agent behavior, highlighted phrases or any other annotations.

Give two independent readers separate opaque case orders and
counterbalance the two sides. Do not let either see the other's
labels. A difference in length, a clipped passage or repeated
topics could suggest the origin of a side. This is a masked
comparison, not proof that readers could never infer origin.

### Judgments

Choose one category per comparison. Require support in both sides
for a positive reading. Record passage positions and a short reason
privately. Do not use knowledge of the original source list.

* **Same** means both support the same specific decision-relevant
  detail under this request with no material difference for that
  detail. This is narrower than supporting the whole request.
* **Partial** means a relevant detail overlaps but one side omits
  or narrows a condition, value, actor, time, exception or scope
  that matters to its use.
* **Conflict** means the two sides give incompatible applicable
  values or directions. Do not automatically prefer the later text.
* **Topic** means no common actionable detail despite a shared theme.
* **Unclear** means the material does not allow the distinction.

Keep disagreement separate. No tie-breaking. Count a strict match
only for two Same readings. Report the full cross-tabulation and
strict matches per occurrence, per task with any, per task with all
**screened** comparisons, and per connected group with any. Split
grades only after receiving both readings. Count any matches among
the four residual failures separately. Do not generalize to all
missing sources. Preserve all earlier labels and scores.

If at least two failure groups across two histories have a strict
match, retain the possibility of substitute evidence in future
source audits. If readers disagree on more than a quarter of the
41 comparisons, revise the review question before extending this
method. No product change follows from this screen.

## Mask check before joining readings

We verified both packets against the same 41 pairs. Each listed
panel had one message. The other panel had one excerpt in 31 pairs
and two to seven in ten. Counting each request and its two **ordered**
lists of dated texts once after restoring orientation leaves 37
distinct comparisons. Two appeared twice and one three times.
Keep the planned 41 as primary. As a sensitivity check, count a
distinct comparison as strict only if all its repeated ratings
are Same. Record how often each reader changed category between
identical materials. A duplicate shown in a different position or
orientation may receive a different label.

The listed side appeared on the left 20 times for A and 21 times
for B. Each reader indicated one position per side. Among strict
matches count how often both chose the same two positions. Even
that does not establish that readers interpreted exactly the same
clause. No extra deliberation or tie-break round.

## Results · a shared detail does not settle a whole task

**Both readers independently assigned Same in 26 of 41 comparisons.**
Each identified a shared detail. The labels cannot show whether
they meant the same detail. This includes seven failed tasks across seven
groups in two histories, five in Alex and two in Riley. Keep
alternative passages in future source audits. A missing reference
link alone cannot establish that the agent lacked the detail.

The two readers were separate sessions of the same model with
the same written rubric. They worked from different masked packets.
Agreement is descriptive. They could share interpretation errors.
These were local diagnostic readings. No actor, judge, semantic
grade or server behavior changed.

### Ratings

Rows are reader A. Columns are reader B. Agreement was 39/41.
Both disagreements occurred in passing tasks. One concerned whether
the shared detail retained the material conditions and the other
whether the overlap went beyond the topic. No category was changed.

| A / B | Same | Partial | Conflict | Topic | Unclear |
| --- | ---: | ---: | ---: | ---: | ---: |
| Same | 26 | 0 | 0 | 0 | 0 |
| Partial | 1 | 9 | 0 | 0 | 0 |
| Conflict | 0 | 0 | 2 | 0 | 0 |
| Topic | 0 | 1 | 0 | 2 | 0 |
| Unclear | 0 | 0 | 0 | 0 | 0 |

In the 15 comparisons for failures both readers gave seven Same,
six Partial, one Conflict and one Topic. Among the 26 strict
matches overall, both pointed to the same excerpt on each side in
24. In two comparisons from passes they chose different alternative
excerpts. The reference side had only one position. Neither reader
changed category on identical presentations. Collapsing duplicates
gave **22 strict matches out of 37**.

### Reach and limits

The table counts two Same ratings. The denominator for “all
screened” includes only tasks reviewed, and only the comparisons
shown to the readers count toward completeness.

| Grade | Comparisons | Tasks with any | Tasks with all screened | Groups with any |
| --- | ---: | ---: | ---: | ---: |
| Fail | 7 / 15 | 7 / 13 | 7 / 13 | 7 / 12 |
| Pass | 19 / 26 | 13 / 19 | 12 / 19 | 13 / 19 |
| Combined | 26 / 41 | 20 / 32 | 19 / 32 | 19 / 30 |

One group contained both grades. These tasks were selected for a
specific phrase match, so the two grade rows cannot estimate the
benefit of a search policy. Three of the four reviewed [residual
gaps](ALTERNATIVE_EVIDENCE.md#what-remains-after-the-replay-probes)
in failures had two Same ratings and one had two Partial ratings.
The single reviewed residual gap in passes had two Conflict ratings.
The other 72 residual gaps in failures did not meet the phrase
screen. The review says nothing about their evidentiary sufficiency.

**Additional denominator check after reading.** The 13 failures in
the review had 29 missing fact occurrences before the first attempted
effect. Only 15 were screened. Of the seven failures with a strict
match, only **three** had one for every missing fact position. For
passes the corresponding count was seven of 13 tasks with a strict
match. Even in these cases the question asked about a shared detail,
not the full meaning of the hidden statement. A shared detail could
be incidental to that statement or insufficient for the requested
action. Do not remove any task from the retrieval statistics.

### Audit trail

[Independent labels](scope/readings.csv) join [phrase flags](scope/phrases.csv)
on persona, task and one-based fact_index. Restrict to five words,
specific = 1 and audited = 0. The columns a and b are the two
original categories. Same_listed and same_alternative compare the
chosen positions after restoring orientation. Presentation groups
equal requests and dated text arrays after orientation. Group refers
to the earlier [evidence groups](scope/reuse.csv). Task counts use
distinct persona and task pairs. Compare strict counts against all
screened rows per task, then separately against missing in
[the original effect table](dolphinbench-2026-12-25/alternate.csv).

Both packets contained 41 unique opaque case keys, 32 distinct
requests and no source-list labels or grades. We verified the
counterbalanced inputs, reply IDs, allowed categories, nonempty
reasons, passage positions and full coverage before joining grades.
The private packet and reply digests below identify the actual
reading. Regenerating random case IDs and order changes the digests.

| Reader | Packet SHA-256 | Reading SHA-256 |
| --- | --- | --- |
| A | `cc8079bb4d28b0d46146010bfde0a1d2e250d490b58afb7c3e6d1d3fa9b56881` | `ce3247cda4fa571fb996a274927eec0ebaf7e69b615e6f9db5fe06a5ae3d96bc` |
| B | `75b582c988c93b885c75e1de9fc9957b79704ae94f9ac1ca350879f8806ddcfa` | `3b326d8ebf965811f7b7faf24bc895a6d530a25025e53cb1170fea1aa3c0b0b1` |
