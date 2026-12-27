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
