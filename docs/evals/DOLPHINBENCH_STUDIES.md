# Which changes could improve memory-assisted tasks?

[Observed losses](DOLPHINBENCH_FULL_RESULTS.md) · [Data and definitions](dolphinbench-2026-12-25/README.md)
· [Earlier counterexamples](FINDINGS.md)

These are falsifiable proposals. The 25 December run is closed. No new
inference is authorized by this document. Keep application behavior,
tool descriptions and embedded skills independent of any benchmark.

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

**Evaluation owner.** A [clean simulator check](dolphinbench-2026-12-25/catalog.csv)
confirmed two missing tools (Morgan 085 and 130). Repeat this catalog
check before any new run. Report mismatches separately.
Keep every assigned task and the original grade. A corrected simulator
must have its own revision and run ID. For the 14 flagged readings and
matched unflagged controls, mask the original verdict and have reviewers
record the minimum evidence, permissible equivalents and ambiguity
before seeing the assessment. Distinguish stale references, conflicts
and application failures from a rejected answer. No extra model judge.

**Client owner.** Exercise first search, continuation, direct reads and
refinements on a pinned snapshot. Include a clock change, a later
retraction and ambiguous date windows. [Thirteen requests](dolphinbench-2026-12-25/clocks.csv)
repeated the snapshot's validity time. The [existing guidance](../../skills/memory-recall/SKILL.md)
and the delivered `recall` schema already forbid this. The benchmark
client forwards the schema, not the skill documents. Check the client
against the published schema before dispatch. Compare its proposed
calls with the server's validation on a synthetic matrix. Require zero
disagreements, including a different requested time. Avoid inferring
intent from equal timestamps.
On a refinement, send the handle with the same window and no clocks.
A deliberate time change starts a fresh search. Reject corrective
behavior that drops a filter, silently changes a clock, retries a
database timeout or reveals a withdrawn source.

**Search owner · define quotation behavior before changing it.**
We reproduced a punctuation difference on fresh synthetic data in the
original and revised servers. The
[current contract](../superpowers/specs/2026-12-13-agent-memory-interface-design.md)
requires all terms for double quotes. It does not promise phrase order.
The [skill](../../skills/memory-recall/SKILL.md) warns about this.

1. Store `West orchard fence lighting permit.` four times using plain
   words and the pairs `"…"`, `“…”` and `«…»` around `fence lighting`.
   Also store `Lighting south of the orchard fence needs a permit.` and
   a second copy with straight quotes around `orchard` only. Keep partial
   matches with two topic terms as negative controls.
2. Try `orchard "fence lighting" permit` separately in `query` and `hints`.
   Both matched just two records, the straight-quoted phrase and
   **the reordered record with quotes around another word**. Curly
   quotes or guillemets matched all six records. An isolated
   `search::analyze` with the 4.1.5 project analyzer emitted the straight
   quote as its own token. It dropped the other two quote styles.
   The plain optional search also admitted the partial controls.
   A separate negation check selected only the negative rule.
3. Decide whether paired prose quotes should protect a set of required
   terms or an ordered phrase. Test that decision across English and
   Russian, all three quote styles, repeated words, reordered clauses,
   missing terms, embedded identifier punctuation and unbalanced quotes.
   Require consistent prose behavior and no newly accepted wrong code,
   reversed exclusion or silently optional term. Keep the existing
   behavior until the semantics and counterexamples are settled.

### Matched controls

The [public Hermes results](DOLPHINBENCH_FULL_RESULTS.md#how-the-public-results-compare)
give useful context. They cannot isolate the value of this store. The
earlier [30-pair pilot](DOLPHINBENCH_RESULTS.md) also used a different
judge. **Implemented and checked offline.** The
[scheduler](../../crates/eval-harness/participants/dolphinbench/study.py)
uses Luna as agent and Terra for new semantic comparisons. Old paired
Luna grades remain replayable. See the [paired preview](DOLPHINBENCH_LOCAL.md#paired-calibration-without-model-calls).
No new paired outcomes have been measured.

1. **Calibrate on 120 pairs.** Freeze 40 keys per history by the
   scheduler's existing release-hash order, without using outcomes.
   Record the three source layouts and prior exposure for analysis.
   All keys are exposed. These pairs can estimate disagreement and
   cost for planning, with no claim of generalization or five-point power.
2. **Measure history access.** Compare full and empty stores via
   `--contrast memory`. Use the same dated prompt, binary, grants, tool
   schemas, application state, seven calls, eight responses, Luna at low
   effort and Terra. Alternate order within each history. Reset both
   arms and keep incomplete pairs. Report wins, losses, ties and unresolved
   outcomes per history. If the history arm rarely wins, check whether
   the client reads and uses evidence before changing ranking.
3. **Measure retrieval separately.** On independent histories compare the
   full system with a simple lexical search over the same raw messages.
   Match clocks, permissions, withdrawal rules, tool description, payload
   and call limits. Verify equivalent visibility before running. A win
   over an empty store alone cannot show an advantage over basic search.
4. **Account for both arms.** Keep [separate token counters](dolphinbench-2026-12-25/README.md#tokens-and-time)
   and timed phases for import, interaction and grading. Record median
   and p95 on completed attempts, failures and timeouts separately.
   Quote dollars only with verified rates or billing records. Require
   a new spending limit before either comparison.

### Check the multi-source diagnosis

The [75 failed cases](DOLPHINBENCH_FULL_RESULTS.md#where-the-75-multi-source-failures-occurred)
already have stored-source and action checks. Before changing search,
have two reviewers independently inspect 24 cases, six each from
the routing, zero-link, partial-link and full-message groups. Use the
same hash order within each group. Hide verdicts and group labels.
Add six matched successes as controls. Record the first point where
the necessary passage was missing or contradicted. Check import,
visibility at the requested time, returned text, app state and final
action in order. Allow alternative sources and an unresolved verdict.
Reconcile differences before testing a fix. This deliberate sampling
cannot estimate prevalence.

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
Create matched histories where an exception and a rule are in the same
message, in separate messages or where the exception is absent. Vary
which one the opening search returns. Keep distractors with the same
names but a different scope. Compare a second search for the specific
unresolved condition with another search for the whole request. Use
the same available tools, agent, two-read ceiling and byte cap. Give
both clients the option to stop. Require any new answer to cite the
correct passage and to handle absent evidence without guessing.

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
   Separate empty and incomplete nonempty openings in the experiment.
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
a different cutoff. At the effect cutoff, prioritize three separate tests
for the 76 gaps left by the initial probes in failures.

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

Reconstruct the 15 chat-only replies (nine documents, six reviews or
comments) and eight reported capability gaps (six pull requests and
two emails) as independent matched examples. Vary whether the tool is
absent, can only comment or actually performs the requested change.
Check the effect in the simulated application and the destination.
Count correct abstention separately. Keep the two genuine catalog
omissions in the measurement audit.

Use paired requests with identical content but different goals, such as
draft versus send, lookup versus change, and present state versus past
decision. Include forbidden writes, missing tools and cases fully
answerable from live state. Freeze the same catalog and workspace per
pair. Compare current behavior with a client that checks the requested
effect, the need for history and the final application receipt.
Measure completed deliveries, omitted or repeated actions, unnecessary
reads and unauthorized effects. Reject any extra unauthorized write.
Do not require a history lookup on every turn.

### 3. Preserve conditions, time and attribution

**71 failures despite links to all facts.** Give both agents identical
evidence and live state, with no free access to the rest of the history.
Change only a pre-action verification step. Ask which source supports
each material condition, who it applies to, and which dates and
exceptions belong together. Include inconsistent records, later
corrections, indirect speech, relative dates and unknown authors.

Measure unsupported assertions, missing qualifiers, timezone errors,
actor swaps and decisions that exceed the supplied evidence. Include
tasks where the right behavior is to abstain. If both agents fail with
the observed excerpts, repeat offline with the complete original
sources and score that as a separate diagnostic. Only test a change
to server presentation when the missing context was actually in the
source. Keep generation changes and retrieval changes in separate arms.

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
