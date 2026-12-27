# Can the caller choose one follow-up from the visible search history?

## Registration · 27 December 2026

The [earlier replay](DOLPHINBENCH_FULL_RESULTS.md#how-much-would-one-more-read-have-found-before-the-effect)
found opportunities in 42 failures with either an optional opening
or the most recent unused continuation. We know the counts and have
used the per-position flags in the [date check](NEARBY_OBSERVATIONS.md).
This is a retrospective screen, with no independent holdout.

**Hypothesis.** Once a search using only optional clues has offered
a continuation, follow that search. Otherwise try the opening words
as optional clues. A cursor following a mandatory query might retain
the very restriction that excluded another message.

* Keep the same 185 tasks and original reads before the first
  attempted checked effect. This externally supplied boundary and
  the gap cohort are diagnostic. Neither is a proposed trigger.
* Freeze choices before combining them with gains. Use tool replies
  in order, ignoring errors and direct source reads. Track pending
  search cursors by chain. A successful continuation consumes its
  parent cursor and inherits the opening selector. Ignore exhausted
  chains. A hints-only chain has hints and no query at its root.
* Choose the latest pending hints-only cursor, else the optional
  opening. Compare with always using the optional opening and with
  following the latest pending search cursor of any kind, falling
  back to that same opening. Use the existing replay at each
  selection's own scope. One additional page per task per rule.
  Never choose by phrase, ID, result count, grade or reference text.
* Count additional primary links, tasks gaining any and tasks
  reaching all. Compare paired gains and losses of full coverage
  and individual positions against each control. Keep failures and
  passes separate. Report the available call budget and exclude
  no-call cases from the feasibility decision. We cannot recover
  exact byte or token costs of all continuations from link counts.

Consider an independent test only for at least three extra failures
with full coverage against **each** control, gains spanning at least
two histories per comparison and no lost full sets in either grade.
Show links lost even when completeness does not change. Otherwise
defer. Never use these cases for improving the rule. No new searches,
changes to grades, product defaults or model calls.

## Results · keep the choice open

The proposed rule reached all missing positions in 27 failures.
Against repeating the opening as optional clues, it gained six
complete sets and lost eight. It also lost complete sets among
passes. **Defer the rule.** There is no reason here to prefer a
continuation solely because its search used optional clues.

### One extra page

All 119 failures and 65 of 66 passes had at least one unused tool
call. The one pass without a spare call had one missing position
and none of the three pages covered it. The table covers the 184
attempts with room, one hypothetical read each. Each cell reports
failures / passes. A link counts one missing fact position reached
through a listed primary source.

| Read | Cursors used | Links added | Tasks gaining a link | Tasks reaching all links |
| --- | ---: | ---: | ---: | ---: |
| Opening as optional clues | 0 / 0 | 58 / 38 | 36 / 25 | 29 / 23 |
| Latest search cursor, else optional opening | 77 / 48 | 41 / 32 | 24 / 18 | 21 / 17 |
| Latest hints-only cursor, else optional opening | 52 / 34 | 53 / 33 | 31 / 21 | 27 / 19 |

Each comparison below starts from a control and switches to the
hints-only cursor rule. Each cell is **gained / lost**. Loss means
foregoing an opportunity on the other page. All earlier reads stay.

| Grade | Control | Positions | Tasks reaching all | Histories with gains in complete sets |
| --- | --- | ---: | ---: | ---: |
| Fail | Optional opening | 14 / 19 | 6 / 8 | 2 |
| Fail | Any search cursor first | 12 / 0 | 6 / 0 | 2 |
| Pass | Optional opening | 6 / 11 | 4 / 8 | 3 |
| Pass | Any search cursor first | 5 / 4 | 4 / 2 | 2 |

**Full sets hide some losses.** In 21 failures both the optional
opening and the proposed rule reached every position. In 84 neither
did. Switching to the rule lost nine positions in four of those 84
tasks, accounting for nine of the 19 losses in the first row. No
other row had lost positions with unchanged completeness.

The rule clears the gain threshold only against the second control
in failures. A pending search can use different wording, filters or
a different snapshot from the opening. The comparison does not
isolate the effect of a cursor or establish that a client could use
a handle later. It cannot tell when another read is worthwhile on
the full 600 tasks. The selection already requires a missing link.

### Recount

[Choices](spans/choices.csv) were frozen in `dc8d5595`. Pending lists
one-based tool reply positions with unused search cursors. Optional
lists the hints-only subset. Latest and chosen take their respective
maxima, using zero for the opening fallback. We verified all pending
positions against the archived continuation keys, including the
fallback cases.

Join [one-read hits](spans/follow_up.csv) to [gaps](spans/gaps.csv)
by persona, task and fact_index. Each of the three flags marks
whether the corresponding page contained a listed primary source.
For each rule count flags, tasks with any flag and tasks where all
positions have flags. For paired counts compare the flags first,
then compare completeness per task. Use [the effect table](dolphinbench-2026-12-25/effect.csv)
for spare. The plain latest flag in [window hits](spans/window_hits.csv)
has no fallback. When there is no cursor, use opening for both
cursor rules. No actor, judge or MCP calls were needed here.

Run this Python example from the repository root to reproduce the
link, task and complete-set counts, then the paired gains and losses
in complete sets. The last three counts give histories with full-set
gains, tasks losing links while still incomplete and positions lost
in those tasks. Grade 0 means failure and 1 means pass.

```python
import csv
from collections import Counter
from pathlib import Path

def read(name):
    with (Path("docs/evals") / (name + ".csv")).open() as f:
        return list(csv.DictReader(f))

def key(row):
    return row["persona"], row["task"]

tasks = {key(r): r for r in read("dolphinbench-2026-12-25/effect")}
pages = read("spans/follow_up")
for grade in ("0", "1"):
    gaps = {k: int(t["missing"]) for k, t in tasks.items()
            if t["passed"] == grade and t["spare"] == "1"}
    assert Counter(key(r) for r in pages if key(r) in gaps) == gaps
    full, links = {}, {}
    for rule in ("opening", "any_cursor", "optional_cursor"):
        links[rule] = {(key(r), r["fact_index"]) for r in pages
                       if key(r) in gaps and r[rule] == "1"}
        hits = Counter(k for k, _ in links[rule])
        full[rule] = {k for k in hits if hits[k] == gaps[k]}
        print(grade, rule, sum(hits.values()), len(hits), len(full[rule]))
    proposed = full["optional_cursor"]
    for rule in ("opening", "any_cursor"):
        gained = proposed - full[rule]
        losses = links[rule] - links["optional_cursor"]
        partial = [k for k, _ in losses if k not in full[rule] | proposed]
        print("vs", rule, len(gained), len(full[rule] - proposed),
              len({persona for persona, task in gained}),
              len(set(partial)), len(partial))
```
