# Did an unlisted passage add distinctive wording?

## Registration · 27 December 2026

A [previous check](dolphinbench-2026-12-25/README.md#alternative-evidence)
found five consecutive words shared between missing facts and
unlisted messages in 22 of 119 failures. Nine repeated at least one
such phrase in the first attempted effect. That check excluded
requests and earlier app replies but allowed shared language from
other facts, listed messages, previews and previous agent wording.
Measure how much of that signal survives these alternatives. Do not
classify the source as sufficient evidence from wording alone.

### Cohort and controls

Use the [same 185 tasks](dolphinbench-2026-12-25/alternate.csv),
309 missing fact occurrences and actual visible spans. Keep the
**first checked effect request** cutoff, including any earlier
application lookups. The [first checked tool request](IDENTIFIER_SCOPE.md)
is a different cutoff. Never merge those cohorts by row number.
Validate tool order by reply ID. Exclude results not yet received,
including tools requested together. Keep the first checked effect
in request order. Keep failed attempts. No model or new search.

First reconstruct every prior per-task count for lengths three,
five and eight, including same-history control hits, visible primary
sources and listed previews. Use the same tokenization, single-string
and single-fragment rule. Reject any discrepancy. Use **five words**
for the main analysis. Three and eight are sensitivity checks only.

### Remove alternative origins in this order

For each missing fact, keep the set of its matching phrases. A fact
survives a step if at least one phrase remains. The phrase repeated
in an argument must itself survive. A different surviving phrase
does not qualify the argument.

1. Drop any phrase also found in a listed primary fragment for this
   task or **any** visible preview before the cutoff.
2. Drop a phrase if it appears in an earlier assistant message or a
   tool request argument before its first display in an unlisted
   primary fragment. Do not credit a source merely for repeating the
   agent's search. Use visible content and argument strings only.
3. Drop phrases shared with another assigned fact ID in the same
   history, including other facts in the current task. Count a
   repeated ID only once in the comparison dictionary.

Report facts, tasks with any and all gaps covered by these strings,
and the same counts for repetition in the attempted effect. Split
passes from failures. Also intersect with the [remaining gaps](dolphinbench-2026-12-25/effect.csv)
after prior replay probes, using original fact positions. Verify
those positions against the archived counts. Never treat a replay
page as text the agent saw. Show how many tasks overlap the earlier
[30-case audit](DOLPHINBENCH_STUDIES.md#check-the-multi-source-diagnosis)
where the public case keys allow it.

Prioritize a separate masked source review if the five-word check
survives on at least six failed tasks across two histories outside
that audit. Otherwise defer a wider review based on these matches.
Keep counterexamples and previously reviewed cases. Never rewrite a
source list, action grade, prompt or search using these results.
