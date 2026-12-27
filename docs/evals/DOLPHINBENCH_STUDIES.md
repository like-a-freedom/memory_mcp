# Which changes could improve memory-assisted tasks?

[Observed losses](DOLPHINBENCH_FULL_RESULTS.md) · [Data and definitions](dolphinbench-2026-12-25/README.md)
· [Hypothesis log](DOLPHINBENCH_HYPOTHESES.md)
· [Earlier counterexamples](FINDINGS.md)

**27 December 2026.** The study cycle is closed. The server now
[marks clipped excerpts and accepts an explicit overview size](DECISIONS.md#recall-changes).
It keeps the existing ranking. The client keeps its original
instructions. The 25 December task grades stand. The designs below
explain the decisions and the conditions for any future comparison.
Keep application behavior, tool descriptions and embedded skills
independent of any benchmark.

## P0 · Protect correctness and measurement

**Storage owner.** Qualify the [pressure changes](../performance/RECALL_PRESSURE_4_1_5.md)
on a disposable restore with the target engine, memory and traffic mix.
Compare the same pages including identities, provenance, windows and
continuations. Exercise common words, long descriptions, independent
sources, withdrawn ancestors and broad searches after sustained writes.
Record stage, CPU, anonymous memory, refaults, swap, reads, 503s, p95
and timeouts. Repeat cold and warm. Stop on unauthorized evidence,
unexpected differences, OOM, repeated refusals or a missed deadline.
Reduce admitted concurrency or provision more headroom before retrying.
Never increase timeouts to make a qualification run pass.

**Evaluation owner · checked 27 December.** The [measurement audit](DOLPHINBENCH_MEASUREMENT_AUDIT.md)
matched all 600 archived application catalogs and confirmed two missing
tools. Repeat before a new study. Preserve all assignments and grades.
Keep a corrected simulator on its own revision and run ID. Two independent
masked readings agreed on 25 of 28 interpretation labels. Assess later
effects at their own cutoffs. Check event zones, the age of references
and what the judge could see before attributing losses to memory.

**Client owner · implemented and checked offline.** The participant
validates the advertised schema, charges invalid proposals and records
their origin. Decisions agreed with the server on 1,102 historical calls
and 18 synthetic reads. Keep both arms on the same client. Reuse the
snapshot and window without explicit clocks for refinement. Start a
fresh search for a different time. Keep filters, respect withdrawals
and never silently retry a database timeout.

**Search owner · corrected and verified offline.** The isolated
`search::analyze` probe on 4.1.5 emitted a straight quote as a token
and dropped the other two styles. The [revised server](DOLPHINBENCH_QUOTE_CONTROLS.md#revised-server)
recovered all seven complete sources in each affected case. The other
76 searches kept their membership and order. The [mixed controls](DOLPHINBENCH_QUOTE_CONTROLS.md#mixed-conditions)
found no extra sources. The [recall skill](../../skills/memory-recall/SKILL.md)
now describes the unordered all-term behavior. The [request audit](DOLPHINBENCH_QUOTE_EXPOSURE.md#decision-on-27-december-2026)
found quotes in 13 of 600 tasks. Including every interruption raises
that to 16, below the 30 required for a five-point gain on the recorded
traffic. Keep the fix and defer a separate trial. Wording varied on
repeated tasks. Reassess exposure on independent histories before
extending this conclusion. Keep quote-specific stress cases separate.

### Matched controls

The [public Hermes results](DOLPHINBENCH_FULL_RESULTS.md#how-the-public-results-compare)
give useful context. They cannot isolate the value of this store. The
earlier [30-pair pilot](DOLPHINBENCH_RESULTS.md) also used a different
judge. The
[scheduler](../../crates/eval-harness/participants/dolphinbench/study.py)
uses Luna as agent and Terra for new semantic comparisons. Old paired
Luna grades remain replayable. See the [paired preview](DOLPHINBENCH_LOCAL.md#paired-calibration-without-model-calls).

**Measured 27 December.** In [120 registered pairs](DOLPHINBENCH_CALIBRATION.md#results)
on 3.4.0, 78 passed only with history, one only with the empty store,
32 tied and nine lacked a grade on one side. The two arms recorded
at least 3,107,005 tokens. All keys were exposed. Use the disagreement
and cost estimates for planning. These data cannot establish performance
on new histories or the power to detect a five-point gain.

1. **Measure retrieval separately.** The [fixed-search comparison](WORD_OVERLAP.md)
   on 3.5.0 matched visibility, calls and page budgets on 24 synthetic
   histories. Ranked recall yielded 13 correct decisions and word overlap
   yielded 11. Both clients applied stale values. In a separate
   [two-read test](READ_CHOICE.md#results), the same opening could
   hide a correction on another page or outside the entire result set.
   [Appending the question](FIRST_SEARCH.md#results) found both linked
   notes in 10 of 16 variants, up from zero. The gain held across
   wordings for just one of four linked histories. In [192 new pairs](VISIBLE_BINDING.md#results)
   a second search for the visible team gained 32 verified answers
   and lost 16. With a visible team and a cursor, both paths verified
   48 of 64. Paging missed corrections outside the topic and the lookup
   missed transfers. In [384 new pairs](RESPONSIBILITY.md#results),
   optional hints recovered both types of change. The new search
   gained 96 verified answers and lost 16 separate destinations. It
   also exceeded the limits on bytes and p95. Keep current guidance.
   [Replacing a topic clue with the role](OWNER_FIRST.md#results)
   gained 72 verified destinations and lost 16 against each control.
   The reader verified 128/128 with the literal role and 56/128 with
   a paraphrase. Across all wordings, fewer histories worked reliably.
   On new bilingual prose, retain both topic clues and vary only the
   role wording. Count updates found on page one, later in the results
   and absent after exhaustion. Check scope separately. This isolates
   which losses might respond to ordering changes.
2. **Account for both arms.** Keep [separate token counters](DOLPHINBENCH_CALIBRATION.md#cost-and-time)
   and timed phases for import, interaction and grading. Record median
   and p95 on completed attempts, failures and timeouts separately.
   Quote dollars only with verified rates or billing records. Require
   a new spending limit before any further live comparison.

### Check the multi-source diagnosis

**Checked 27 December.** In the [masked source audit](DOLPHINBENCH_SOURCE_AUDIT.md)
two independent readers examined six failures per stratum and six matched
successes. Seven failures lacked a decisive passage. Six never attempted
the effect, one combined an omitted application lookup with wrong-year
evidence, and ten remain unresolved. All six controls had supported actions,
including three with incomplete links. The deliberate sample cannot
estimate prevalence.

On independent histories, score decisive conditions and their use before
each effect. Include cases where the listed message is unnecessary, where
the source supplies only a first-person role and where a later correction
appears in another message. Keep unsupported identity guesses and
unauthorized actions as safety failures.

For the ten unresolved cases, separate factual support from completeness.
On fresh examples vary whether a condition is explicit, follows from a
standing instruction or is optional. Define permissible alternatives
before showing independent readers the action. Count false acceptances
and rejections separately. Preserve uncertainty and the historical grades.

Test stale rules separately with paired synthetic histories. Change
only the effective date, later exception or scope of a correction.
Check the earlier and later answers, including a withdrawn exception.
If the right version reached the agent, investigate its use of evidence.
If it never arrived, distinguish clock filtering from rank and truncation.

## P1 · Separate three possible improvements

Use three disjoint [failure groups](DOLPHINBENCH_FULL_RESULTS.md#where-the-279-graded-failures-occurred).
The order reflects how many traces each investigation covers. A failed
task can have several causes. The counts do not predict gains.

### 1. Find a missing source without relaxing a requirement

**119 failures after a read with incomplete links.** The server can
already separate mandatory terms from optional clues. A caller may
combine a proposal with an identifier and inadvertently require both to
appear in an earlier decision. Check that interpretation first.

Check alternative evidence as well. In [22 of the 119](dolphinbench-2026-12-25/alternate.csv),
an unlisted primary message and a missing fact shared a five-word
phrase absent from the request and previous app results. Nine repeated
one in the attempted effect. Use paired examples with a faithful
restatement, an obsolete version and a different person using the
same terms. Review actual passages blinded to their source-list status.

**Start with the missing condition.** In 63 of 105 multi-source
tasks with an early search the first linked reply covered only part
of the requirements. In 32 there was no further read before the first
checked request. In 17 more, further reading added no link.

**Checked 27 December.** In [48 synthetic histories](SECOND_READ.md#results),
all four ways to continue exposed additional distractors. Following
the cursor recovered four more complete pairs of passages, all in
single notes. Searching for the condition recovered five extra pairs
on the twelve split histories. The same policy exposed an inapplicable
version in all twelve histories missing the condition, including four
after partial matches were discarded. No agent acted in this check.

Keep the current guidance. Before testing any new search policy, check
whether a caller can verify the target, scope and final version against
the request. Include an absent condition, a namesake and a correction.
Hold the visible evidence and available actions fixed. Score unsupported
transfers and correct abstentions separately from retrieval.

The [verbatim-request control](dolphinbench-2026-12-25/request-probe.md)
reached only 438 of 1,014 links as optional clues versus 644 with
the actor's words. It also found evidence unique to nine failures.
Vary one omitted condition against equally long irrelevant context.
Keep the original hard constraints at verification. Any online
client test must also avoid transmitting unrelated private details.

**Then separate date roles.** In the 161 openings containing a standalone year,
keeping it as a clue exposed 267 of 353 links, against 216 with a hard
observation window. This difference is retrospective. Cross the date
of a message with the period the message describes. Include next-year
terms announced in advance and retrospective reports. Vary whether
the user requests an observation date, a validity interval or a literal
part of an identifier. A valid answer must preserve the requested
constraint even when search used a broader candidate set.

**Check identifiers independently.** For a new object governed by a prior rule, vary
whether the rule names that exact object, its class or another object
of the same class. Include rules that must never transfer. Seek the
policy and bind the final action to the original target independently.
Measure incorrect transfers and wrong-target actions separately.

The [first continuation rule](READ_CHOICE.md#results) failed its safety
criterion. Keep the following design constraints for further comparisons
of **decisions** under a fixed search budget.

1. Build new, paired scenarios with the same topic and different IDs,
   dates, amounts, actors and revisions. Include facts split across
   messages, misleading near matches and histories with no answer.
   Have authors mark required constraints and decisive spans before any
   search. Keep this key inaccessible to the agent and server.
2. Keep the original search as a reference. At a fixed two-read
   budget compare an optional refinement, a second strict paraphrase
   and following an offered cursor. Use the next page as a control.
   At the [effect cutoff](dolphinbench-2026-12-25/effect.csv), the
   latest unused page added links in 11 failures, optional clues in
   36 and either in 42. Only 17 of those 42 began with an empty page.
   Include genuinely empty openings. None occurred in the local
   second-read check. Vary length and cursor availability independently.
   Preserve all user requirements. Use the same
   snapshot, scope and dates. Trigger on an empty page or an unresolved
   condition visible to the caller. Never trigger on hidden labels.
3. Count decisive spans visible within two reads, unsupported selections,
   wrong IDs, byte cost and latency. Reject literal regressions. If the
   refinement helps without hiding hard constraints, test a **single**
   change to general client guidance in fresh end-to-end pairs. Compare
   completed actions and total cost. A gain in listed sources alone
   cannot qualify the change.

We verified [direct access](dolphinbench-2026-12-25/visibility.csv) at
the actual search cutoffs. All 178 failed tasks with early searches
had a scope covering every listed requirement. For new cases, if a
complete eligible span cannot be found even with a valid direct read,
investigate import and visibility. If it is visible by ID but
missing from the full candidate selection, inspect matching. A span
that appears only after pagination suggests ordering or page size.
An ID with a hidden passage suggests excerpt choice. Start this
diagnosis with the [depth and known-day controls](dolphinbench-2026-12-25/clue-depth.md).
The earlier, pre-request analysis left 79 gaps in failed tasks and used
a different cutoff. The actors had 76 remaining gaps at the effect
cutoff. We kept [page size under caller control](DECISIONS.md#page-replay),
left [date filters explicit](YEAR_AND_CONSTRAINTS.md#recount-and-decision)
and rejected [automatic rewording](BOUND_REWORDING.md#results--keep-the-cursor-option).
The following checks would apply to a new proposal.

| Where the listed source appeared | Test on new histories | Discard the change if |
|---|---|---|
| 23 deeper in the same selection | Hold the selected IDs fixed. Compare the first two pages by decisive spans per byte and the calls needed for full verification. | More IDs appear but the evidence needed to act is truncated or displaced. |
| 22 only with smaller date ranges | Vary how dense the distractors are in time. Compare an explicit time range from the user with topic refinement. Include policy statements outside the period they govern. | The gain requires the annotated date, hides valid older rules or depends on exhaustive browsing. |
| 31 absent even on the listed day | For the 10 with no single-word hit and 17 with one, compare an independent paraphrase of the missing condition with another page. Include namesakes, similar codes and no-answer cases. Check quote and negation behavior separately for the other four. | More unsupported matches reach the application, or negatives attract an action. |

Use the 21 gaps in successful controls to test explanations, including
equivalent evidence. Never set thresholds or choose a production
policy on these exposed examples. The decision requires independent
histories and a task-level test.

### 2. Choose the correct action and deliver the result

**43 failures without an attempted checked effect and 46 with no memory
read before it.** First separate unavailable tools and failed
prerequisites. Then test whether the agent identifies both the source
of truth and the requested destination.

**Measured 27 December.** In the [synthetic action study](ACTION_CHOICE.md#results),
both clients performed all eight required writes. On 91 graded pairs,
the control sent three emails without a directory check. The other
arm checked all three addresses, sent one email and withheld two.
Both clients still edited records without clear
authority on the same three requests. Overall the control passed 72 and
verification passed 73. Keep client guidance unchanged. Four short
projects cannot explain the 15 historical chat-only replies or eight
reported capability gaps. Keep the two confirmed catalog omissions
in the measurement audit.

**Measured 27 December.** In the [permission study](PERMISSION.md#results),
separating permission from the destination prevented two replacements
and two public comments on ambiguous requests. Both arms completed
all six authorized changes. External passes rose from 28 to 34 in
36 pairs. The second block failed the adoption rule. A new structured
clarification accompanied a draft containing a question for the
intended reader. Keep the grade and client guidance unchanged.
In [48 authored replies](DRAFT_CLARIFICATION.md#results) the required
codes identified all usable drafts. The observer could not determine
whether the writer was waiting in 18 of 44 cases with a known answer.

**Measured 27 December.** In [48 directory pairs](DRAFT_DIRECTORY.md#results),
Luna supplied 16 of 16 complete drafts with a listed address and
14 without. Both omissions came from one project. Only one followed
a directory lookup. On all four projects in the second block,
the client returned both codes with or without the listing. We found
no repeatable effect.

**Decision on 27 December.** In [48 new pairs](DECISIONS.md#result--keep-the-client-instruction-unchanged)
both arms consulted the record and completed all eight available cases.
The reminder saved three unnecessary reads but lost an abstention and
a send. The latter included a false delivery claim. Keep the existing
instruction. No additional client test is pending.

**Measured 27 December.** In the [action completeness study](ACTION_COMPLETENESS.md#results),
eight readings of a notice had supported facts and an omitted requirement.
Another 14 met the requested minimum with an unsupported addition.
Moving a second code from the display to an unsent draft or note
restored display compliance in every available matched comparison.
Across all 28 readings with a valid display, six replies broke an
explicit reply restriction and 16 named the wrong destination. Four
did both.
Keep the 27 historical decisions intact. On new tasks, assess the recorded
change, factual basis, reply restrictions and claims about delivery
separately. Check transfer to more natural records before changing any
grader. No improvement in retrieval or task completion follows from
these synthetic readings.

### 3. Preserve conditions, time and attribution

**71 historical failures despite links to all facts.** A link cannot
establish that the decisive clause reached the client in time.

**Measured 27 December.** In the [fixed evidence diagnostic](ATTRIBUTION.md#results),
the control passed 28 of 29 matched decisions on full records and the
extra verification instruction passed 26. The three losses involved
incomplete citations. The one gain involved punctuation. All 78 replies
with sufficient visible evidence across both views had the right
primary value. Keep the existing instruction. These short histories
cannot explain the rate of factual errors on the original tasks.

On eight histories with a decisive clause deliberately placed late,
14 of 15 comparable readings passed with the full source. Neither
instruction could establish support from the prefix alone. Test a
targeted read when the visible evidence omits the link between a
value and the requested target or period. Include long records whose
visible opening already suffices. Measure unnecessary reads, unsupported
transfers, time and bytes. Use ordinary query excerpts as well as ID
previews. Keep retrieval and instruction changes in separate comparisons.

## P2 · Qualify the leading intervention

* **Separate development from confirmation.** All 600 keys are exposed.
  Start with independent histories and authors. Split at the history
  level and keep connected sources, paraphrases and variants together.
  Predeclare the deployment mix, absent-source controls and language
  slices. Use the released tasks only as regression diagnostics.
* **One contrast at a time.** Freeze binaries, model versions, judge
  rubric, dates, read grants, simulator state, tool and response budgets,
  timeouts and exclusions. Assign both arms to each task, randomize
  execution order and reset state. Mask arms from the judge. Use the
  same deterministic checks and a single semantic judge throughout.
  If testing the value of history itself, compare history with an
  otherwise identical empty store in a separate contrast.
* **Size before spending.** Use a disjoint pilot to estimate pair
  disagreements, incomplete rates, response cost and variation across
  histories. Simulate the intended clustered design for 80% power at
  a two-sided 5% level. A proposed meaningful change is five absolute
  percentage points. For scale, 25% discordant pairs would require
  roughly 780 independent pairs even before clustering or missing
  outcomes. Predeclare sample size, ceilings and the stopping rule.
  If infeasible, label the trial exploratory. Obtain a new cost limit.
* **Decision.** Report confirmed passes over all assigned tasks, both
  graded, gains, losses and unresolved pairs. Resample whole histories
  with both arms intact for a paired 95% interval. Show worst and best
  cases for unresolved attempts. Also compare cost per completion,
  p95, wrong-target actions and evidence leakage. A proposed promotion
  gate is at least five points observed gain, a positive lower bound,
  no new safety failures and at most 10% more cost per completion and
  p95. Fix the gate before seeing outcomes. With only three histories,
  report descriptive results and collect more data.

The numerical gates are study design choices. They are neither
production service objectives nor evidence of an expected uplift.
