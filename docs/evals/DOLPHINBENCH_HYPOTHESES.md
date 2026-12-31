# DolphinBench hypothesis log

**Last updated 31 December 2026.** Start here before you repeat a study.
Each link leads to the evidence or the proposed test. A result applies
only to the stated comparison.

**Current decision.** All 36 study cards have a disposition. We
[implemented changes to recall](DECISIONS.md#recall-changes) and
kept the default page size and ranking. We rejected both
[automatic expansion](DECISIONS.md#result--reject-automatic-expansion)
and [a new client reminder](DECISIONS.md#result--keep-the-client-instruction-unchanged).
All model budgets are closed. There is no new task score.

Keep negative results. Record what changed, the control, the unit, gains and losses,
unresolved cases and the decision. Reopen a question only if the new
test can change that decision.

[Verification](#verification) · [Task results](#task-results) · [Replays](#replays) · [Search](#search) · [Actions](#actions-and-grading)
· [Open questions](#open-questions) · [Earlier tests](#earlier-tests)

## Task results

The [full run](DOLPHINBENCH_FULL_RESULTS.md) on 25 December used Memory MCP
3.4.0, GPT-6 Luna and GPT-6.1 Terra. It confirmed **317 of 600** tasks.
There were 279 failures and four ungraded attempts. The models recorded
[at least 9,039,320 tokens](dolphinbench-2026-12-25/README.md#tokens-and-time).
We used all 600 task keys. Keep these grades fixed.

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| [History helps the same agent](DOLPHINBENCH_CALIBRATION.md#results) | **Supported here.** Of 120 pairs on 3.4.0, 78 passed only with history and one only without it. Nine pairs lacked a grade. | Keep an empty store as a control. This comparison cannot rank memory providers. |
| [Import dropped required messages](DOLPHINBENCH_FULL_RESULTS.md) | **Ruled out for this import.** All 772 links survived. Each of the 1,247 required fact occurrences had a source. | Audit what arrived before the action. Selective capture by a live agent remains open. |
| [Combining messages is harder](DOLPHINBENCH_FULL_RESULTS.md#what-worked-best) | **Observed.** With several facts, the agent passed 120/209 tasks with a shared message and 50/127 that needed several. | Use separate samples. Differences in the tasks can also explain the gap. |
| [A missing link means the action lacked support](DOLPHINBENCH_SOURCE_AUDIT.md) | **Rejected.** Three of six sampled successes had incomplete links. Seven of 24 sampled failures lacked a decisive passage. Ten causes remained unclear. | Inspect the text available before each effect. The sample cannot estimate prevalence. |
| [The simulator or bad requests explain the failures](DOLPHINBENCH_MEASUREMENT_AUDIT.md) | **Partial.** Two failed tasks lacked a required tool. All 13 invalid reads recovered. | Check the catalog again when the simulator changes. Retain the original denominator. |

Use [the same actor and judge](DOLPHINBENCH_LOCAL.md#paired-calibration-without-model-calls)
on both sides of a new comparison. Score direct checks separately.
Do not pool the earlier Luna judgments with Terra judgments.

## Replays

The [279 failures](DOLPHINBENCH_FULL_RESULTS.md#where-the-279-graded-failures-occurred)
fall into three groups before the first attempted change. In 119, the
agent read memory but lacked some links. In 89, it attempted no change
or tried one without a read. In 71, it had every link. These counts
help choose a test. They cannot predict how many tasks a fix will recover.

| Hypothesis | Finding on archived requests | Decision |
| --- | --- | --- |
| [Replace every strict search with hints](DOLPHINBENCH_FULL_RESULTS.md#what-changed-on-the-first-page) | **Rejected.** Across 482 openings, hints gained 381 links and lost 52. Only 97 gains added to what the agent eventually saw before the first checked request. | Keep literal constraints. Count displacement after all reads. |
| [Replace the agent's clues with the full request](dolphinbench-2026-12-25/request-probe.md#results) | **Rejected.** Optional request text found 438/1,014 links versus 644 for agent clues. Nine failures gained evidence only from the request. | Test one omitted condition at a time. Adding the question is a separate test. |
| [Append one missing word from the request](DECISIONS.md#result--reject-automatic-expansion) | **Rejected.** On 482 pre-request openings, the longest eligible extra word gained one complete set in failures against the original optional wording and lost six. | Preserve the caller’s terms. No other word selection on this archive. |
| [Treat every year as an observation filter](DOLPHINBENCH_FULL_RESULTS.md#does-turning-a-year-into-a-date-filter-help) | **Rejected.** On 161 openings the filter gained 12 links and lost 63 relative to keeping the year as a clue. | Check what the year refers to. |
| [Only empty results need another read](DOLPHINBENCH_FULL_RESULTS.md#how-much-would-one-more-read-have-found-before-the-effect) | **Rejected.** Of 42 failures with a possible gain, only 17 began with an empty reply. | Test incomplete and misleading answers. Do not select a continuation with the key. |
| [More text alone resolves the remaining errors](DOLPHINBENCH_FULL_RESULTS.md#reading-a-source-did-not-guarantee-faithful-execution) | **Insufficient.** The agent received a complete listed message per fact in 69/71 failures with all links. | Check exceptions, authorship, time and the actual change. A listed source may omit the decisive clause. |
| [Relaxing the combined query and hints would address most gaps](RECALL_HINT_DIAGNOSTICS.md#how-often-the-full-run-used-these-searches) | **Little exposure.** Before the first required tool request, only 5/119 failures with incomplete links had used this combination. In the separate replay before the first required effect, optional clues closed all gaps on page one in 4/46 failures needing separate sources and in 20/46 after 690 pages. | Investigate selection and ordering on crowded histories. Preserve explicit constraints. The two samples of 119 overlap on 114 keys. |
| [Nearly identical texts crowd the first page](ROUTINE_LOGS.md#what-appeared-on-the-archived-pages) | **Little visible exposure.** Seven of 545 replies with at least two primary texts had a similar pair in the first eight. In 17 of 119 failures with incomplete sources, a hints-only reply had both repeated query words and a selection limit. | Defer page-level duplicate removal. Repeated terms need not imply duplicate content. The counts do not explain individual failures. |
| [Paging the original requests could close most gaps](HINT_EXPOSURE.md#what-the-actual-selections-contained) | **Rejected.** All selected pages contained every missing listed link in 31/119 failures. Hints-only chains covered 26/119. Among 66 without a successful hints-only search, four could reach all links through paging. | Count selected but unseen links separately from retrieval misses. The cutoff here is the first checked request. |
| [The early 512 limit explains most plain hint losses](HINT_EXPOSURE.md#results-for-plain-hints) | **Little evidence.** Only 33/119 failures had a reconstructed plain hint search. Of 57 missing links, 21 were selected, 17 ranked below 64, three matched outside 512, and 16 lacked two matches. | Defer a larger pool. The split at 512 is reconstructed, not directly logged. |
| [One optional read could supply missing links](HINT_EXPOSURE.md#one-extra-page-with-the-original-wording) | **Possible, with risk.** In 66 failures without hints-only searches the extra page covered every gap in 15 tasks. It also exposed 404/432 items outside the listed sources. | Test preserving hard requirements on independent histories. No action estimate. |
| [New query features separate missing sources from noise](COMPLEMENTARY_EVIDENCE.md#archived-plain-searches-with-missing-links) | **Inconsistent.** Counting source occurrences across searches, the signal marked 6/15 needed and 516/1,949 unlisted in failures. In passes it marked 1/21 and 364/1,564. | Unlisted sources can help. Do not rank using reference membership. |
| [Changing a year accounts for most opportunities beyond paging](YEAR_AND_CONSTRAINTS.md#results--a-year-alone-has-limited-reach) | **Limited reach.** Among 12 failures without a successful earlier hints-only search where the optional opening could close all gaps and paging could not, three had a year probe. Both year variants covered the same two. | No year-only intervention. Nine tasks had no applicable probe. Check the role of other identifiers. |
| [A required code hid evidence of a general rule](IDENTIFIER_SCOPE.md#results--the-recognizer-missed-the-positive-controls) | **Inconclusive.** Only three requests had one unambiguous supported code. All ten previously identified action targets were ambiguous. An isolated numeric mismatch also occurred in 15 passing tasks. | Validate identifier recognition independently. Do not remove numbers on this evidence. |
| [An unlisted source supplies distinctive wording](ALTERNATIVE_EVIDENCE.md#which-phrases-survived) | **Worth reviewing.** Five-word matches survived in 14 of 119 failures and 19 of 66 passes before the first attempted effect. Only four of 76 residual gaps in failures had one. | Check whether each passage also preserves the relevant conditions, time and speaker. No inference about grades. |
| [The same passage explains all surviving matches](ALTERNATIVE_EVIDENCE.md#reuse-results--30-groups-for-32-tasks) | **Ruled out.** Outside the prior audit, 32 tasks formed 30 groups with 51 distinct displayed fragments. Eleven groups included a failure without known prior exposure. | Keep shared evidence together in any recount. |
| [A different message can supply the same concrete detail](PASSAGE_REVIEW.md#results--a-shared-detail-does-not-settle-a-whole-task) | **Possible.** Both readers assigned Same in 26/41 comparisons. Both selected the same passage positions in 24 of those 26. Seven of 13 failures had at least one pair of Same ratings. Three had one for every missing position. | The ratings do not establish that both readers meant the same clause. Check conditions and exceptions separately. |
| [More of the same source fills a gap](SOURCE_SPANS.md#results--few-gaps-had-more-text-to-read) | **Limited reach.** A listed source had additional text for four missing positions in three of 119 failures. All 25 distinct alternatives in the reviewed failures were visible in full (27 task–source pairs). | Defer longer reads as a general rule. No claim about the missing text's relevance. |
| [A different message was observed nearby](NEARBY_OBSERVATIONS.md#results--defer-the-date-lookup) | **Limited reach.** Within 24 hours of the first observation, four failures had a new listed source. The earlier week reached three. The six centered hits already appeared in other one-read probes. | Defer a date lookup. The all-anchor ceiling requires inspecting a much larger pool. |
| [Follow an optional search when a cursor exists](ONE_FOLLOW_UP.md#results--keep-the-choice-open) | **Rejected.** Against the optional opening, this closed all gaps in six additional failures but lost eight complete sets. It lost eight in passes as well. | A cursor alone cannot guide this choice. Keep both options. |

## Search

| Product decision | Evidence | Limit |
| --- | --- | --- |
| [Mark clipped prefixes individually](DECISIONS.md#page-replay) | **Implemented.** The previous build left 7,337 of 17,381 clipped excerpts unmarked on the item. The updated build marked every one. | An offset says where text starts. Open the full note to check missing context. |
| [Allow explicit overview page sizes](DECISIONS.md#page-replay) | **Implemented, opt-in.** With 16 instead of eight, 304 of 312 searches took fewer calls to traverse. The first replies used 83.7% more bytes in total. | The server reported `selection_limit` on 293 searches. Paging cannot recover excluded sources. |
| [Make 16 the default for discovery](DECISIONS.md#what-the-first-pages-exposed) | **Keep eight.** The first pages linked all required fact positions in 44/83 failures at 16 versus 31/83 at eight. Across both grades 2,377 of 2,419 extra items fell outside the listed set. | No agent ran in this comparison. The extra context may help or distract. |
| [Preserve the subject when optional wording misses](#quick-check-with-both-topic-words--27-december) | **Implemented as advice.** A combined miss can prompt the caller to keep the required query and omit optional hints. An ambiguous identity needs clarification first. | No automatic retry. A subject match alone cannot establish the remaining conditions. |
| [Use each required posting once for two plain words](DECISIONS.md#two-word-searches) | **Implemented.** The candidate plan used two text scans instead of four. All 72 bilingual comparisons preserved the result. | This says nothing about the cause of the production timeout. |

The 27 December studies below used synthetic histories. Only the
word-overlap comparison asked Luna to make a change. The remaining
comparisons measured sources, passages or decisions from a fixed reader.

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| [Changing prose quotes should preserve all required words](DOLPHINBENCH_QUOTE_CONTROLS.md#revised-server) | **Fixed.** In eight affected searches the server found seven complete sources instead of two. The other 76 searches kept their order. | Keep the fix. [Defer a separate action trial](DOLPHINBENCH_QUOTE_EXPOSURE.md). Even the upper bound of 16 affected tasks falls short of 30 net gains on the recorded traffic. |
| [Ranked recall beats word overlap](WORD_OVERLAP.md#field-changes) | **Inconclusive.** 13 versus 11 correct decisions on 24 pairs. Only two pairs differed. Neither arm solved any of the six linked requests. | Keep both controls. Test multiple reads separately. |
| [One fixed second read recovers missing conditions safely](SECOND_READ.md#results) | **Mixed.** Paging recovered four passage pairs within notes. Searching for the condition recovered five across notes. All four policies exposed new distractions. | Check the final choice and the cost of each extra read. |
| [Decide when to read on from the first reply](READ_CHOICE.md#results) | **Rejected.** Verified answers rose from 40 to 72 on 120 pairs. Eight abstentions became stale answers. | A complete excerpt can still omit a later correction elsewhere. |
| [Add the question to the opening search](FIRST_SEARCH.md#results) | **Rejected.** Both passages appeared in 42/48 answerable variants, up from 32. Only one of four linked histories improved across wordings. | Require gains across paraphrases before changing guidance. |
| [Require the visible team on the second read](VISIBLE_BINDING.md#results) | **Rejected.** The lookup gained 32 verified answers and lost 16 on 192 pairs. Every loss followed a transfer. | A transfer can omit the former team. |
| [Use the team and responsibility as hints](RESPONSIBILITY.md#results) | **Rejected.** Verified answers rose from 160 to 240 of 288. Unsupported choices fell from 192 to zero across 384 pairs. The search gained 96 answers but lost 16 separate destinations. | The new team appeared too late. Bytes and p95 exceeded limits. Keep the two-read budget. |
| [Replace a topic clue with the requested role](OWNER_FIRST.md#results) | **Rejected.** Role verified 184/256 answers versus 128 for each control. It gained 72 and lost 16 against each. All 104 unsupported choices used paraphrases. | Only 28/64 answerable histories worked across all variants versus 32 for each control. P95 also exceeded the limit. Keep both topic words in the next diagnostic. |
| [Turning on local E5 adds source candidates](RECALL_HINT_DIAGNOSTICS.md#paired-check-on-two-disposable-stores) | **Rejected for this path.** Ten source orders matched with embeddings off and on. For a required project and plain hints, at least one independent hint must match before scoring. | Keep the distinction between fact retrieval and source selection. |
| [E5 ranking improves linked evidence safely](RECALL_HINT_DIAGNOSTICS.md#what-the-extra-candidates-bought) | **Rejected here.** Across 256 answerable variants, E5 over the whole project gained 100 and lost six compared with the recorded opening at eight. Unsupported choices rose from 72 to 94 across 320 variants. Old evidence without its replacement rose from 56 to 70 of 192. | Do not replace the first page with E5 or sort by write time. Keep stale-only evidence and unsupported decisions separate. |
| [Filling free slots needs a semantic model](RECALL_HINT_DIAGNOSTICS.md#what-the-extra-candidates-bought) | **Rejected.** Both fill orders gained the same 72 complete sets and added 160 distractions. Every gain came from a project that fit in full. | Test crowded histories at a fixed budget. |
| [The next page holds the other linked note](RECALL_HINT_DIAGNOSTICS.md#was-the-missing-evidence-on-the-next-page) | **Sometimes.** For the two-topic opening, 8/20 crowded histories with separate notes recovered both on page two in both write orders. The other 12 exhausted the search with gaps. | Diagnose missing candidates separately from ordering. Leave unused cursors unclassified. |
| [Changing only the role wording can hide a correction](RECALL_HINT_DIAGNOSTICS.md#what-changed-on-new-prose) | **Limited evidence.** Across two new blocks, 7/12 complete sets became 5/12. One lost a correction and one a standing rule, both in Russian. In both split handoffs neither wording returned the destination. No cursor remained. | The correction loss alone did not replicate. Prioritize missing links across notes. No change to guidance. |
| [A full first page explains the missing links](CROWDED_SOURCES.md#where-evidence-went-missing) | **Partial.** Of 56 hints-only variants, six had complete support on page one. Another 16 needed later pages, 22 lost matching evidence at the 64-source bound and 12 lacked a match. Only two of eight split histories retained both links across all variants. | Check admission before trying to reorder the selected list. No test of the 512-candidate pool yet. |
| [Split the observation window in half](CROWDED_SOURCES.md#what-two-time-windows-bought) | **Rejected.** At eight notes, no new complete evidence sets under any selector. One loss with hints alone and two with strict search. Strict search exposed seven new unopposed old assignments. | Do not automatically bisect time. Both searches may spend slots on the same repetitive material. |
| [Changing repeated prose reduces competition](ROUTINE_LOGS.md#results) | **No complete-set change.** Varying 72 routine sentences per project preserved all 64-note sets in 28 comparisons per mode. Changes in order were confined to one project and disappeared after restoring an overlapping sentence. | Do not assume that removing near-copies would solve this. The effect of repeated headings remains open. |
| [Role labels on routine records displace matching evidence](ROUTINE_LOGS.md#complete-results-per-project) | **Supported on these inputs.** Replacing those labels left the eligible matches unchanged. In each mode complete sets rose from 11 to 19 of 28 at 64 and from 3 to 13 at eight. There were two newly unopposed old assignments at 64 and one at eight. | Investigate why relevant terms lose rank when they occur in many sources. Do not remove terms or edit stored notes as a remedy. |
| [Ties displace needed updates](HINT_SCORING.md#what-the-tied-scores-explain) | **Rejected here.** The 896 stored paths matched. All 36 matching required notes omitted at 64 per mode scored strictly below the cut. | A tie-break change cannot recover these omissions. |
| [Document rarity drives the role-label effect](HINT_SCORING.md#which-inputs-moved-the-linked-notes) | **Limited here.** Reweighting explained one of eight gains at 64 per mode. Counts and pairs in competing records reproduced the other seven at fixed weights. Pair changes alone recovered none. | Keep useful phrase evidence. In two [new controls](HINT_SCORING.md#new-controls--results) adding terms to competing records cost seven complete sets at 64, all with the project required. |
| [One page can favor newly covered hint words or pairs](COMPLEMENTARY_EVIDENCE.md#primary-comparison) | **Stopped before reordering.** Only one of six projects per language showed the signal consistently. For two aspects it marked 8/81 required note occurrences and 192/1,579 distractor occurrences after page one. | Keep current ranking. These synthetic projects share layouts and do not test decisions. |
| [Change wording on the second read with the same required subject](BOUND_REWORDING.md#results--keep-the-cursor-option) | **Rejected.** In 96 comparisons on the same 12 projects, switching gained 13 complete sets, lost 15 and newly exposed six former values without their replacements. | Keep the cursor option. Both phrasings were supplied in advance. No action measured. |

### Quick check with both topic words · 27 December

We reused 16 [owner histories](OWNER_FIRST.md#what-the-reader-could-see)
where the transfer note contains neither topic word. The transfer
appeared on page one in 12 cases and page two in four with the literal
role. With its paraphrase the source was absent from all 16 searches
after exhausting every cursor. The project name alone returned the
transfer on page one in all 16. Paging alone cannot recover these
misses. The public replies cannot identify the internal filter.

We took Together and Missing, short and crowded, for each of the four
projects in original write order. We used the same 3.5.0 binary, grants,
withdrawals and window with embeddings off. At the addressed read's
snapshot we required the project in `query` and used `overview`.
Each search kept both topic words in order and appended the requested
role to `hints`. We varied which wording ran first across stores.
A third search omitted `hints` as a control. We checked source identity
and the exact transfer passage.
All 48 searches ended within two pages (64 search calls). Four workers
took 91 seconds including store setup. No agent or judge ran.

These are selected, previously inspected fixtures with shared layouts.
The [independent prose check](RECALL_HINT_DIAGNOSTICS.md#what-changed-on-new-prose)
then found losses under paraphrase in two of 12 projects. Changing
wording again [lost more complete sets than it gained](BOUND_REWORDING.md#results--keep-the-cursor-option).
Keep the required subject and make any broader read an explicit choice.

## Actions and grading

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| [A general check improves delivery](ACTION_CHOICE.md#results) | **Inconclusive.** 73 versus 72 passes on 91 graded pairs. Unchecked sends fell from three to zero. Both clients made the same three edits without clear permission. | Separate authority from address verification. |
| [Explicit permission checks prevent unsafe changes](PERMISSION.md#results) | **Promising.** Unauthorized writes fell from four to zero. Both arms completed all six authorized changes. The second block failed the clarification criterion. | Retain the veto. Check actual draft delivery before another trial. |
| [A question means work stopped](DRAFT_CLARIFICATION.md#results) | **Rejected.** Eight requests for user input accompanied usable drafts. The wait rule left 18/44 known cases unresolved. | Check delivery separately. Required codes identified all 16 usable drafts and excluded all 32 others in this sample. |
| [An unlisted address blocks drafting](DRAFT_DIRECTORY.md#results) | **Did not replicate.** With both codes available Luna supplied 16/16 drafts with a listing and 14/16 without. Both omissions involved one project. One client skipped both tools. All 32 send controls passed. | Keep the directory check separate from drafting. |
| [Consult the record before asking](DECISIONS.md#result--keep-the-client-instruction-unchanged) | **Rejected for adoption.** Both clients completed 8/8 available cases. Across 48 pairs the reminder gained six and lost two, including a false send claim. Four synthetic projects, structured checks only. | Keep the current instruction. The 262 Luna responses close this budget. |
| [A verification prompt preserves attribution](ATTRIBUTION.md#results) | **No benefit here.** On full evidence, the control passed 28/29 and verification passed 26/29. Three losses involved incomplete citations. | Test source visibility separately from prompting. |
| [Supported statements imply a complete action](ACTION_COMPLETENESS.md#results) | **Rejected.** Eight readings omitted a requirement despite factual support. Fourteen met the minimum with an unsupported addition. | Check the actual change, support, reply restrictions and receipt independently. |
| [An acceptable explanation implies a correct write](WORD_OVERLAP.md#recovery-results) | **Rejected.** Terra accepted the explanations for all nine stale writes. | Check application state against the effective version. Preserve the separate explanation grade. |

## Open questions

The current work stops at the decisions below. These gaps limit what
we can claim. Reopen one only when there is new evidence or a specific
change to qualify. Freeze the comparison and rejection criteria first.
Paid calls need a new budget. Keep answer keys out of search, agent
prompts and product rules.

| Question | Decision now | What could change it? |
| --- | --- | --- |
| Can a rule transfer to another identifier? | Keep [literal boundaries](RECALL_LITERAL_BOUNDARIES.md). The recognizer missed positive controls. | Independent labels for family rules, exact exceptions and namesakes. Count wrong transfers with the target fixed. |
| Does a shared detail preserve all conditions? | Leave unverified equivalents unresolved. | A blind comparison of [faithful restatements](DOLPHINBENCH_STUDIES.md#check-the-multi-source-diagnosis), stale versions and other speakers at the time of each effect. |
| Does a date constrain the note or the fact? | Keep [time filters explicit](DOLPHINBENCH_FULL_RESULTS.md#does-turning-a-year-into-a-date-filter-help). | New examples with different announcement, effective and withdrawal dates. Reject wrong-period actions. |
| Can a second read help? | Offer page size control. Of [76 gaps](dolphinbench-2026-12-25/clue-depth.md), 23 appeared deeper, 22 only in narrower periods and 31 stayed absent on the listed day. | A caller-visible signal that separates these cases without relying on a known answer, losing a correction or admitting a namesake. |
| Did completed tasks improve? | **Unmeasured.** Keep 317/600 as the historical result. | A [fresh paired trial](DOLPHINBENCH_STUDIES.md#p2--qualify-the-leading-intervention) after a safety and cost check. Include harms, missing grades, tokens and p95. |
| Does the database stay within limits at target load? | [Local tests](../performance/RECALL_PRESSURE_4_1_5.md) could not identify the incident query. | A disposable restore with the target load, stage logs and memory counters. Compare cold and warm runs. |

## Earlier tests

The [December development comparisons](README.md#confirmed-task-completions)
used Luna for both roles. Earlier and revised reads tied at 6/9.
Revised search passed 18/30 versus 19/30. Optional discovery passed
16/30 versus 14/30, with four gains and two losses. No server change
has shown a repeatable gain in completed tasks on independent histories.

* [Keep the story clock, exact numbers and overview](FINDINGS.md#supported-by-the-checks).
  Each recovered sources in a specific replay. Optional hints helped
  short searches but exposed more alternatives without the target.
* [Do not repeat blanket reranking](FINDINGS.md#mixed-or-unsuccessful).
  E5 cut first-five hits from 67 to 45. Rank fusion reached 59.
  Revisit only with a different mechanism and independent negatives.
* [A separate topic search](FINDINGS.md#still-a-hypothesis) exposed eight
  more facts in simulation at the cost of 27 reads and 210,673 bytes.
  Its effect on completed actions under a fixed budget remains unknown.

## 30 December 2026 · offline cycle (no code change, no paid calls)

Recounts of the archived 25 December CSVs only. `effect.csv` and
`depth.csv` cover exactly the 185 tasks with incomplete primary links
before the first checked effect, so `seen == facts` is impossible in
them by construction. The 31 December recount uses [the frozen CSVs](dolphinbench-2026-12-25/)
and [the task and position checks](../../crates/eval-harness/participants/dolphinbench/diagnostics/test_run_evidence.py).
H41, H45 and H47 now separate overlapping labels, ungraded runs and read outcomes.

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H37 · failures with all links seen are a separate class | The effect export includes only gaps. The full split has 119 failures with incomplete links, 71 with all links and 89 without a request or a prior read. Of the 71, 69 had all source texts. | Use `observations.csv` and `routes.csv` alongside `effect.csv`. Audit attribution and action choice separately from discovery. |
| H38 · spare budget explains incomplete-link failures | **Trivial in this subset.** All 119 failures in `effect.csv` have `spare > 0`; 77 also have an unused cursor. Spare budget is a property of the attempt, not evidence the agent would spend it. | Keep as a budget-opportunity descriptor only. No intervention. |
| H39 · missing facts are mostly number-bound | There were 145 missing fact positions across 92 tasks. A search contained a number for 76 positions. Every query/source pair had a numeric gap for 54 positions. All terms matched in only one case. | Preserve exact identifiers and check what each number refers to. These observations cannot isolate a single cause. |
| H40 · difficulty is persona-specific | **Weak.** Pass rates: Alex 82/200, Morgan 119/200, Riley 116/200. But fact-count mix differs (Riley has 83 multi-fact tasks vs Alex 49); within 1–2 facts Alex 63/148, Morgan 95/163, Riley 72/116. | Do not tune per persona. Stratify by fact count first. |
| H41 · failures split into disjoint direct/semantic/no-call modes | **Rejected.** Among 279 graded failures, 24 had direct errors, 211 semantic errors and 46 a missing action. Three tasks had two labels. One had only a global failure. In 278 tasks, `action_pass < actions`. | Count distinct persona and task pairs. Check memory reads independently of action labels (H47). |
| H42 · anchor-day visibility is broken | **Ruled out.** All 600 anchor rows have `readable_facts == facts`, none filtered, all same-day. | Import/visibility at anchor is sound. Do not revisit without new evidence. |
| H43 · following a cursor closes gaps | **Low yield.** `continuations.csv`: 24/409 continuations closed a gap (20 hints, 4 query). | Cursor following alone is not a lever. |
| H44 · residual gaps survive paging and windows | **Supported.** In `depth.csv`, 28 of 185 tasks still had gaps after all probes. Of 43 missing positions, 31 belonged to failed tasks. | Report positions and tasks separately. The remainder alone cannot distinguish selection, query formulation and missing evidence. |
| H45 · passing tasks cost more tokens | **Descriptive.** For 317 passes and 279 failures the medians including judge usage were 13,567 and 11,736 tokens. Means were 16,080 and 13,849. Actor-only medians were 12,691 and 10,580. | Exclude the four ungraded attempts from both groups. Use paired trials for cost per completion. |
| H46 · empty reads concentrate in strict query | **Supported.** 276/1,102 reads empty: query 253, query_hints 16, hints 7. Invalid arguments: 13 total (query 7, ids 5, hints 1). | Strict `query` emptiness is the main read failure mode; hints rarely empty. Already covered by the combined-miss guidance. |

Cross-check on `alternate.csv` (185 tasks, 309 unlinked facts): 5-word
matches in unlisted sources total 59, but control facts match 1,133
times over 63,605 comparisons. Short-phrase overlap is mostly noise;
only 8-word matches (19) are plausibly distinctive, and 4 of those
were also sent. Do not rank by phrase overlap.

**Next cycle candidates (untested):** (1) candidate-admission loss
behind `selection_limit` in crowded histories, measured offline by
replaying the current binary on synthetic crowded stores; (2) a
paired offline check of whether `page_size: 16` changes *which*
sources reach the agent before the first effect, using archived
requests only; (3) no-call failure analysis (46 tasks) — what the
agent saw before deciding not to act. No code changes until a
candidate clears its predeclared gate.

## 30 December 2026 · continued cycle (still no code change, no paid calls)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H47 · no-call failures never read memory | **Rejected.** Of 46 tasks with `no_call`, 44 issued reads and 35 had a successful read with primary items. Of 108 calls, 67 were nonempty, 39 empty and two failed. The selectors were `query` (58), `hints` (36), both (8), cursor (4) and IDs (2). | `no_call` concerns the expected action. Check which evidence arrived before the action and whether the agent used it. |
| H48 · a single-word probe on the known day recovers residual gaps | **Diagnostic only.** In `day.csv`, a strict one-run probe found the source in 84/97 residual occurrences (all alpha; numeric/mixed 0), but the day filter was applied post hoc after grading and gives away the location. 108/255 positive probes also returned other primaries. | Not deployable as designed. A caller-visible signal that picks the day without the answer key is required first (open question, unchanged). |
| H49 · `overview` first page beats the original first page | **Marginal.** `depth.csv` (185 tasks): first page gained in 61 tasks, overview in 64; overview-only 3, first-only 0. Both >0 in 61. Selection limit hit in 165/185. | Page detail alone adds almost nothing; paging (`second_added` 17, `later_added` 46) matters more. Consistent with keeping `page_size: 8` default. |
| H50 · residual gaps are unreachable by paging/windows | **Partly rejected.** In `depth.csv`, `residual` counts 97 positions in 66 of 185 tasks before the extra reads. Second pages, later pages and windows recover 10, 20 and 24 of those positions. `left` counts 43 positions in 28 tasks. | The page and window chain alone leaves 63 of the original 309 positions in this export. The 43 remaining after all diagnostics include the benefit of other probes. Keep the two baselines separate. |

Next: build the current binary once and check whether the crowded
synthetic fixtures (`docs/evals/crowded/`) still reproduce the
27 December admission losses (36 matching notes excluded at 64 in
H and B). If a runner is missing, write a minimal offline replay
script under `crates/eval-harness/participants/dolphinbench/` only
if it is pure test tooling, then re-run the same 14 projects and
compare against `crowded/membership.csv`. No product code changes.

## 30 December 2026 · crowded replay on the current binary (offline, no agent)

Replayed the 14 synthetic crowded projects from
`docs/evals/crowded/` with a scratch-only stdio driver (batching
`remember` in groups of 64, `hints` as one string, window
observation [0,78), `valid_at` day 80), current debug binary.
No product code changed.

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H51 · admission loss behind `selection_limit` changed since 3.5.0 | **Unchanged.** H and B each: C first 22 / later 16 / bound 18 (identical to `crowded/membership.csv`); D first 6 / later 12 / excluded 30 (archived: bound 18 + nomatch 12). Total excluded 48/104 required passages, exactly as on 27 December. All 56 H/B wide searches hit the 64-source bound with 8 pages. | Admission is the stable bottleneck. Any fix must change candidate selection, not paging or page detail. |
| H52 · `page_size: 16` rescues the first page | **No.** H/B first-16: 30 passages vs first-8: 28; later 26 vs 28; bound still 48. Only two passages move up; the excluded set is identical. | Keep default 8. `page_size` is a convenience, not an admission fix. |

Next: separate the 30 D exclusions into bound (in core window, lost
at 64) vs nomatch (no lexical match) on the replayed stores, to size
the admission problem before proposing any selection change.

## 30 December 2026 · D exclusions: admission vs nonmatch (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H53 · all 30 D exclusions are admission losses | **Mostly true.** On 18 project/order variants with a D-bound wide search, D was present in the 6-day core window under hints for 14; absent for Durandel and Осмера in both write orders (split-bare layouts). That is 14/18 admission losses, 4/18 true nonmatches, consistent with the archived 18 bound + 12 nomatch split across arms. | Admission fix can at most recover the 14/18 share here. Nonmatch needs wording the note actually contains (the workplace note names neither topic nor role in split-bare). Do not broaden hints blindly: it would spend the same 64 slots on repetitions. |

Next: test whether a core-style narrow window supplied by the caller
(e.g. a date range the user states) recovers the 14 admission cases
in the wide replay, without using the answer key. If yes, the lever
is caller-supplied windows, not server ranking.

## 30 December 2026 · hint composition on replayed crowded stores (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H54 · dropping one hint word helps | **Mixed.** `query=project, hints=role`: first 30, later 8, excluded 58 (worse than B). `query=project` alone: all 96 required passages in the 64 but none in the first 8 (repetitions crowd the top). | Role-only and project-only are worse. Keep a discriminating hint. |
| H55 · dropping the role hint (topic only) helps | **Promising on this synthetic set.** `query=project, hints=topic` vs B (`hints=topic + role`): C first 30 vs 22, D first 12 vs 6, excluded 24 vs 48 of 104. Safety unchanged: A first 16 vs 17, A first without C first 4 vs 4, without D first 12 vs 13, namesake E first 0 vs 0. Role wording no longer matters (both roles identical searches). | Do not adopt yet. Synthetic templates share layouts; the role word may be load-bearing in real histories. Needs independent histories and an agent trial with harms, before any guidance change. |

Next: check the same topic-only change under H (no required query),
and whether it survives non-dense projects only. Then stop hint
composition work until independent histories exist.

## 30 December 2026 · H topic-only and density split (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H56 · a required query on the project beats hints for it | **No difference here.** H with `hints=project + topic` (no role, no query) gives C first 30, D first 12, excluded 24, A first 16, E first 0, identical to B topic-only. | The gain comes from dropping the role hint, not from requiring the project. In these templates every required note names the project, so this does not prove requiring it is safe in general. |

Density split (B vs topic-only, 28 variants each): dense projects
C first 12 vs 24, D first 2 vs 12, excluded 32 vs 8; sparse projects
C first 10 vs 6, D first 4 vs 0, excluded 8 vs 16. Topic-only wins
only when dense (role terms saturate the repetitions); on sparse
projects dropping the role hint loses. The effect is an interaction,
not a general hint rule. Still synthetic only; do not change
guidance until independent histories confirm.

## 30 December 2026 · density interaction mechanism (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H57 · first-page repetition share predicts when to drop the role hint | **Rejected.** On B first pages, repetition count is higher on sparse (4.0) than dense (2.7), yet B loses on dense. Paired first-page required hits: topic-only wins 19 (16 dense, 3 sparse), loses 9 (all sparse). The caller cannot see the candidate pool that saturates. | No first-page signal. Do not add a client-side drop-the-role rule. |
| H58 · the density interaction follows the flag, not project identity | **Supported.** Flipping `dense` for all 14 projects (stores rebuilt, first-page required hits): topic-only vs B on dense 0.857 vs 0.429, on sparse 0.286 vs 0.607, same direction as the original (1.286 vs 0.5; 0.214 vs 0.5). | The mechanism is role-term saturation of repetitions, not template identity. A server-side fix would need to deprioritise repeated boilerplate, which earlier tests (ROUTINE_LOGS) already rejected as a general rule. Keep as research only. |

Hint-composition work is closed for now: topic-only is an
interaction, not a rule. Next independent candidate: S strict-query
definition (single response vs cursor following) and the 512-candidate
pool, which these 78-note stores cannot reach.

## 30 December 2026 · S definition and the 512 pool (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H59 · strict S is a single response; following cursors would help | **Confirmed.** All 56 S searches returned one page (17–64 items, 28 limited), no cursor. In-response required passages: 36/104 (first-8: 9, later in response: 27) — exactly the archived S count. Bound 34, nomatch 34. | S has no continuation path. Do not count S paging as a lever. |
| H60 · at 600 notes the 512 pool, not the 64 selection, drops required notes | **Inconclusive from the public API.** One 600-note Iveroak store (notes at day 300, dense repetitions): H/B with role 0 keep C first, D excluded; role 1 excludes both; topic-only keeps both first; S excludes both. Core window recovers both C and D (5 of 6 notes in core). Exhausted wide searches cap at 64 with `selection_limit` in all arms. | The loss is real at 600 notes and core-narrowing recovers it, but pool (512) vs selection (64) cannot be separated from public responses. Needs internal instrumentation or a store sized to straddle 512 with a controlled match count. Do not claim a pool fix. |

No scheduled pauses: the loop runs continuously until cancelled or
the 24-hour window ends. Next: H61 cost/latency of topic-only vs B
on replayed stores, then a 512-straddling store with exactly 500 vs
520 matching repetitions.

## 30 December 2026 · cost of topic-only (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H61 · topic-only costs more time or bytes | **No.** First recall on replayed stores: median 78–88 ms and ~3.3–3.9 KB for both B and topic-only, 8 items each; topic-only ~4 ms faster (noise). | Cost is not a reason to prefer B. The remaining objection is the sparse loss (H56), not cost. |

## 30 December 2026 · 512 straddle (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H62 · crossing 512 matching notes drops required notes from the pool | **No observable cliff.** Identical wide-search outcomes at 510, 530 and 600 total notes (all repetitions carry both role terms): H/B role 0 keep C first, D excluded; role 1 excludes both; topic-only keeps both first; S excludes both. Core recovers both at every size. | The 512 pool does not present as a public cliff in this layout. Losses are selection-level (64) and hint-composition-level. Do not pursue a pool-size change on this evidence. |

## 30 December 2026 · note position at 600 notes (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H63 · hint composition rescues old notes | **No.** With notes at day 10 of 600, all arms (H, B, topic-only, S, both roles) exclude both C and D; core recovers both. Notes at day 590 behave like day 300 (topic-only keeps both first). | Recency, not hint wording, dominates at this scale. Topic-only helps only when the notes are not buried. A caller-supplied window remains the only recovery shown. |

## 30 December 2026 · write order vs observed time (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H64 · old notes are buried by observed date | **Rejected; write order dominates.** Notes at day 10 written first: all arms exclude both required notes. The same store written in reverse order (notes written last): topic-only keeps both first, H/B role 0 keep C first. Observed dates are identical in both stores. | Ranking follows insertion order here, not `observed_at`. Import order is therefore a retrieval variable. Before any import-order change, test on a DolphinBench-scale store and measure harms (stale notes written last would surface first). |

## 30 December 2026 · notes written last (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H65 · writing the six notes last rescues early-dated notes | **Supported.** Day-10 notes written after all 594 repetitions behave like the reversed store: topic-only keeps both first, H/B role 0 keep C first. Observed dates unchanged. | The lever is write order, not date handling. An import that writes chronologically buries early history under later writes at 600 notes. Test at DolphinBench scale before proposing any import-order change; stale-first risks apply in reverse. |

## 30 December 2026 · DolphinBench scale (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H66 · write-order burial persists at 3,000 notes | **Supported.** Day-10 notes, chronological write: all arms exclude both required notes. Notes written last: topic-only keeps both first, H/B role 0 keep C first, identical to 600. | The effect is not a small-store artefact. Any import-order proposal must first measure stale-note exposure (next test), then a paired agent trial. |

## 30 December 2026 · stale exposure under notes-last (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H67 · notes-last exposes the stale assignment A unopposed | **Not here.** 3,000-note notes-last store, first 8: topic-only shows A, C, D, F; B shows A, C, F. A always appears with its correction C. | Writing the six notes together keeps A opposed. A full reverse import would separate notes from their corrections by write order; that harm is untested and blocks any import-order proposal. |

## 30 December 2026 · reverse-import harm (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H68 · full reverse import surfaces stale assignments unopposed | **Supported.** 3,000 notes, assignment day 10, correction day 2990. Forward: correction first, assignment absent from first 8 (both T and B). Reverse: assignment first, correction absent, in both arms. | Reverse import is unsafe as a general fix. The write-order gain (H64–H66) is bought by inverting staleness. Any import-order change needs a validity-aware ranking, not a write-order trick. |

## 30 December 2026 · cursor cannot undo reverse import (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H69 · paging recovers the correction in a reverse-written store | **Rejected.** Exhausting all 8 pages (64 sources) in the reverse store: assignment rank 1, correction absent entirely (T and B). | Write order decides admission to the 64, not just page order. Paging cannot repair an inverted import. |

## 30 December 2026 · admission chooses between assignment and correction (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H70 · forward import keeps both assignment and correction in the 64 | **Rejected.** Forward store: correction rank 1, assignment absent from all 64. Reverse store: assignment rank 1, correction absent. | Admission keeps exactly one side of a correction pair in this layout. The choice follows write order. A validity-aware ranking (prefer the later-observed version when both match) would be a server change; no evidence yet that it is safe for namesakes and exceptions. |

## 31 December 2026 · caller-visible time filters (offline)

Method note: this session rebuilt the replay harness in scratch on the
current binary with an isolated `surrealkv://` store per run and
observation dates in the past (day 1 = 2015-01-01, day 3000 = 2023-03-14).
An earlier `mem://` attempt accumulated records across runs and future
dates returned empty windows; those runs were discarded.

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H71 · `window` / `valid_at` / `known_at` rescue the correction pair on the first page | **No, on the first page.** 3,000-note forward store (A day 10, exception X day 1500, C day 2990): baseline, `window` 2980+, `window` 1-20, `window` 1490-1510, `valid_at` day 20 and day 2995 all return 8 repetitions first. `known_at` in the past returns 0 (recording axis). Strict `query` by value does recover one side: `south` gives C alone, `north` gives X then A. | Time filters are not a first-page fix. Strict value queries work when the caller already knows the value. |
| H72 · following cursors inside a known window recovers the side | **Yes, with a known range.** Exhausting cursors: `window` 2980+ (22 items) contains C, `window` 1-20 (21) contains A, `window` 1490-1510 (22) contains X, `valid_at` day 20 (21) contains A. The unfiltered baseline exhausts all 64 with no marker. First pages are still repetitions. | Windows are a recovery lever only when the caller knows approximately when the fact was observed. That knowledge is the hard part in real tasks; do not present windows as a general admission fix. |
| H73 · strict queries leak the namesake project | **No leak here.** Two projects, same topic and role, 300 days each: `Iveroak south` returns only C, `Durandel east` returns only A2. Hints first pages return repetitions only, so hints leakage was not assessed on page one. | Requiring the project in `query` isolates histories in this layout. A validity-aware server ranking would still need this project check before preferring the later version. |

## 31 December 2026 · `valid_from` at write time (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H74 · declaring `valid_from` on A (day 10) and C (day 590) changes baseline admission | **No.** 600-note forward store, with and without `valid_from`: identical outcomes. Baseline exhausts 64 with no marker in both; `valid_at` day 20 recovers A in both (21 items). | `valid_from` alone is not a ranking lever on this path. Do not add it to imports expecting admission to change. |

## 31 December 2026 · linking a correction to its predecessor (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H75 · `based_on` from C to A keeps the pair together in baseline search | **No.** 600-note store, C written with `based_on` pointing at A's source id vs without: identical. Baseline exhausts 64 with no marker in both. | Attribution links do not affect admission here. Do not rely on `based_on` to co-retrieve a correction. |

## 31 December 2026 · requiring the project in `query` (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H76 · `query=project, hints=topic` admits the correction as well as hints-only | **No.** 600-note store (A day 10, C day 590), all 64 exhausted: `query+hints topic` and `hints topic+role` admit neither marker; `hints topic` alone and `query project` alone admit C only. A is admitted by none. | Requiring the project in `query` costs C here, unlike H56's 78-note set. The effect depends on crowding, not on the wording alone. Do not generalise either direction. |

## 31 December 2026 · correction recency threshold (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H77 · a correction 150 or 300 days before the end still enters the 64 | **No.** 600-note stores, A day 10, C day 300/450/590, all 64 exhausted: hints-only topic admits C only at day 590; `query+hints` admits none at any position. | Admission here is sharply recency-bound: only the most recent correction survives. A server-side validity ranking would need to rescue corrections that are not the newest writes, which the current selection does not. |

## 31 December 2026 · threshold bracket (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H78 · C is admitted only within the last ~10 writes | **Too strict.** Hints-only topic admits C at day 540 (60 later repetitions) and at 560/575/595; at day 595 C is in the first 8. Combined with H77, the admission edge for a single correction lies between 150 and 60 later repetitions. | The recency effect is a broad gradient, not a cliff at the tail. Do not quote a precise cutoff; the bracket 60-150 later writes is what this layout supports. |

## 31 December 2026 · two recent corrections (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H79 · only the newest correction enters the 64 | **No.** 600-note store, C1 day 540 and C2 day 590: hints-only topic admits both in the 64; `query+hints` admits neither. | Recent corrections do not displace each other here. The `query` requirement, not competition between corrections, is what excludes them in this layout. |

## 31 December 2026 · distinctive wording (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H80 · a unique word in the correction rescues it under generic hints | **Only if the caller supplies it.** C day 300 with `quixotic` in its text: generic `hints topic` still admits neither marker in 64; `hints topic quixotic` and `query quixotic` return C alone on page one. Without the word, all three return 0 or nothing. | Distinctiveness helps only as a caller-supplied term, same oracle limitation as windows (H72). It is not a reason to expect generic discovery to find mid-history corrections. |

## 31 December 2026 · repetition density (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H81 · thinning repetitions (every 2nd or 4th day) lets generic hints admit C day 300 | **No.** Stores of 602, 302 and 152 items: hints-only topic exhausts 64 with no marker in all three. | Total count is not the driver at this scale. What matters is how many writes follow the note (H77/H78), not how many notes exist overall. |

## 31 December 2026 · write order with mid dates (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H82 · notes with mid dates (A day 10, C day 300) written after all 600 repetitions are buried by their dates | **Rejected.** Written last, hints-only topic puts C then A first in the first 8. `query+hints` still admits neither in the 64. | Write order, not observed date, drives admission (confirms H64/H65 on the isolated harness). The `query` requirement excludes both even when they are the newest writes. |

## 31 December 2026 · query vs hints on the first page (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H83 · adding a second term anywhere excludes the newest notes | **Partly.** Notes written last, first 8: `hints topic` and any `query` alone (project, topic, or both words) put C then A first. `query + hints` (either split) and `hints project topic` return only repetitions. | The exclusion follows combining terms across query and hints, or pairing hints, not term count in `query`. A strict two-word `query` is the only combined form that keeps the notes on page one here. |

## 31 December 2026 · chronological first page (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H84 · a strict `query` puts the notes on page one even in chronological order | **No.** 600-note chronological store (A day 10, C day 300): all seven forms (hints, query+hints splits, two-word query, single-word queries, paired hints) return 8 repetitions first. | The query advantage in H83 exists only when the notes are the newest writes. In chronological imports, no selector form rescues a mid-history note on page one. |

## 31 December 2026 · all forms in the 64 (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H85 · strict `query` admits a mid-history correction in the 64 | **No.** Chronological 600-note store, C day 300: `query project`, two-word `query`, and `hints topic` all exhaust 64 with no marker. | In chronological imports the mid-history correction is unreachable by any of these selector forms. Only caller-known windows/terms (H72, H80) or write order (H82) recover it. |

## 31 December 2026 · `include_partial` (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H86 · `include_partial` adds the mid-history notes to a strict query | **No.** Chronological 600-note store, `query project` with `include_partial` true, false, or omitted: identical first 8 (repetitions) and limitations. | `include_partial` does not rescue buried notes on page one. |

## 31 December 2026 · detail level (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H87 · `detail` changes which sources are selected | **No.** Chronological 600-note store, `query project` at overview, standard, brief and full (no `page_size`): each returns the same 64-item selection starting with repetitions. (`page_size` outside overview is rejected, so it was omitted.) | Detail is presentation only here. It does not rescue buried notes. |

## 31 December 2026 · window axes (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H88 · `recording` or `event` windows recover the mid-history correction | **No.** `recording` from 2015 behaves like baseline; `event` 290-310 returns 0 (`explicit_occurrence_days_only`). Following the `observation` 290-310 window recovers C (22 items), as in H72. | Only the `observation` axis recovers here, and only with a known range plus paging. `recording` and `event` are not substitutes. |

## 31 December 2026 · snapshot pinning (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H89 · a reused `snapshot` returns the same selection after new writes | **Yes.** After 100 new repetitions, recall with the old snapshot returns the identical first 8 ids; a fresh recall returns different ids. | Snapshots pin the selection. That stability also freezes out later corrections: pinning is a consistency tool, not a recovery tool. |

## 31 December 2026 · snapshot taken before a correction (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H90 · a snapshot taken before C is written still surfaces C later | **No.** Old snapshot: 8 repetitions. Fresh recall after writing C (day 300, newest write): C first. | Reusing a snapshot after new writes hides corrections written in between. Refresh the snapshot when the history may have changed; do not treat a pinned selection as current. |

## 31 December 2026 · direct `ids` access (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H91 · `ids` fetches a note that admission excluded | **Yes, subject to filters.** C (day 300) is absent from all 64 generic searches, but `recall` with its source id returns it in `full` detail. A window that excludes its observation date returns `{status: "unavailable"}` (corrected 31 December by H194: `ids` respects windows and clock cutoffs; the earlier note that a window was ignored was wrong). | `ids` bypasses admission and selection, but the caller must already know the id and must still meet time filters. It is a verification path, not a discovery fix. |

## 31 December 2026 · `retract` (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H92 · retracting the stale assignment removes it from hints search | **Yes, from search; and from content reads.** Notes written last: before retract, first 8 are C then A; after retracting A, first 8 are C then repetitions. `recall` by `ids` returns `{status: "unavailable"}` for A (corrected 31 December: H173 showed retracted sources are not returned by `ids`; the earlier note that `ids` still returned A was wrong). | `retract` removes the source from discovery and hides its content from `recall`. The record is preserved internally but is not readable through the agent surface. It requires knowing the stale id, so it is a maintenance action, not a discovery fix. |

## 31 December 2026 · cross-project leakage (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H93 · hints-only mixes two projects with the same topic and role | **Yes.** Notes written last for Iveroak and Durandel: `query Iveroak` returns only Iveroak notes (C, A). `hints topic` alone returns all four notes (C2, C, A2, A) on page one. | Hints-only discovery is not project-scoped. Requiring the project in `query` isolates histories, at the admission cost shown in H76/H83. |

## 31 December 2026 · page size inside a narrow window (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H94 · `page_size: 16` puts C on page one inside a narrow window | **Yes, when the window is small.** Observation window days 295-305 (12 items): `page_size 8` shows no marker, `page_size 16` shows C. | `page_size` is not useless in general (H52 was the unfiltered 64). Inside a caller-known narrow window it can avoid paging. It still needs the known range. |

## 31 December 2026 · exception ordering (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H95 · strict value queries preserve the exception before the assignment | **Yes.** 3,000-note chronological store: `query project north` returns X (day 1500) then A (day 10); `query project south` returns C alone. | Strict value queries keep both the exception and its context. They need the caller to know the value, as in H71/H80. |

## 31 December 2026 · duplicate correction (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H96 · writing C three times at day 300 rescues it | **No.** One or three copies at the same position: hints first 8 are repetitions in both. | Duplication at the same write position does not help. Only a later write position does (H82). |

## 31 December 2026 · `identity` assertion (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H97 · declaring the same `identity` on A and C rescues both | **No.** With and without the identity assertion, hints first 8 are repetitions. | Identity metadata does not affect admission here. |

## 31 December 2026 · `origin` metadata (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H98 · `origin: user_statement` rescues the notes | **No.** Identical first 8 with and without the origin field. | Metadata fields tested so far (`valid_from`, `based_on`, `identity`, `origin`) do not change admission. Write position and caller-supplied terms/windows are the only levers found. |

## 31 December 2026 · note length (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H99 · a long correction (40 repeated topic phrases) rescues itself | **No.** Short and long C at day 300: hints first 8 are repetitions in both. | Length and repeated topic terms do not override write position. |

## 31 December 2026 · reverse date order (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H100 · writing newest dates first surfaces the mid-history notes | **No.** Descending-date writes (C and A mid-sequence, ~300 writes after each): hints first 8 are repetitions. | The effect tracks writes after the note, in either direction. Reversing the import alone does not rescue mid-history notes; it only moves which end is buried (see H68). |

## 31 December 2026 · window boundaries (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H101 · `from` is inclusive and `before` exclusive | **Confirmed.** Single-day windows: from day 300, before day 301 returns exactly 2 items including C; from day 301 returns 1 item without C; from day 299, before day 300 returns 1 item without C. | Window bounds behave as documented. A caller who knows the day can isolate one note exactly; a caller who is off by one day loses it. |

## 31 December 2026 · `valid_at` is a cap, not a window (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H102 · `valid_at` at or after C's date admits C in the 64 | **No.** Exhausting cursors at day 299, 300 and 301: each returns 64 items, C absent in all. | `valid_at` caps the observed range but the 64-item selection still favours the newest writes. It recovers a note only when the cap leaves few items (H72, day 20). Do not treat `valid_at` as a targeted filter. |

## 31 December 2026 · `known_at` in the future (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H103 · `known_at` after all writes changes the selection | **No.** Identical first item with and without `known_at` 2030. | `known_at` only excludes writes recorded after it. It cannot surface older notes. |

## 31 December 2026 · misspelled project name (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H104 · a one-letter typo in the project name still matches | **No.** `Iveroax` in `query` alone, `query`+hints, or paired hints returns 0 items in all forms. | Matching is literal for the project term. A typo is a hard miss; no fuzzy fallback was observed. |

## 31 December 2026 · case sensitivity (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H105 · project matching is case-sensitive | **No.** `Iveroak`, `iveroak`, `IVEROAK` and `IverOak` all return 8 items. | Case is folded; spelling is not (H104). |

## 31 December 2026 · word forms (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H106 · inflected forms of the topic word miss | **No.** `scaffold`, `scaffolds`, `scaffolded` and `scaffolding` all return 8 items. | Word forms are folded for this English topic. Spelling variants still fail (H104). |

## 31 December 2026 · empty selectors (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H107 · an empty or whitespace-only selector returns everything | **No.** Empty arguments and whitespace-only `query`/`hints` return `invalid_arguments`. | Selector-less recall is rejected. There is no browse-all path through `recall`. |

## 31 December 2026 · `page_size` bounds (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H108 · `page_size` outside 1-64 is clamped | **No.** 0 and 65 return `invalid_arguments`; 1 and 64 are accepted. | Bounds are enforced, not clamped. |

## 31 December 2026 · cursor combinations (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H109 · a cursor can be combined with fresh hints or a new `page_size` | **No.** Cursor alone returns the next 8; adding `hints` or `page_size` returns `invalid_arguments`. | Cursors are exclusive. Changing the search means a new recall, not a cursor variant. |

## 31 December 2026 · cursor validity (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H110 · a fabricated or foreign-store cursor is accepted | **No.** Both return `cursor_invalidated`; the issuing store's cursor returns the next page. | Cursors are bound to their issuing store. Do not reuse cursors across servers or after restart. |

## 31 December 2026 · duplicate `remember` (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H111 · remembering identical text twice stores it once | **No.** Two calls return two distinct source ids, both `stored`; `query south` returns 2 items. | Content is not deduplicated. Re-imports create duplicates, which then compete in admission like any other write. |

## 31 December 2026 · `idempotency_key` (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H112 · retrying with the same `idempotency_key` stores once | **Yes.** Both calls return the same source id; `query south` returns 1 item. | Idempotency works on the key. Without a key, identical content duplicates (H111). |

## 31 December 2026 · key reuse with different content (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H113 · the same `idempotency_key` with different content overwrites | **No.** Returns `idempotency_conflict`; the second note is not stored (`query north` returns 0). | A key is bound to its first request. Reuse with changed content is rejected, not applied. |

## 31 December 2026 · batch limit (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H114 · a 65-item `remember` batch is partially stored | **No.** Returns `invalid_arguments`; nothing is stored (recall returns 0). | Batches are all-or-nothing at the 64 limit. Splitting is required; no partial writes. |

## 31 December 2026 · per-item batch results (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H115 · one bad item rejects the whole batch | **No.** A 3-item batch with a whitespace-only middle item stores items 0 and 2 and rejects item 1 with `invalid_content`. | Item-level failures are reported per index. Only batch-level problems (count, size) reject everything (H114). |

## 31 December 2026 · date-only `observed_at` (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H116 · a calendar date is accepted as `observed_at` | **No.** Date-only returns `invalid_timestamp` per item; RFC 3339 with offset stores. | Importers must emit full instants. Date-only sources are silently dropped per item, not converted. |

## 31 December 2026 · date-only window bounds (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H117 · window bounds accept calendar dates | **Yes.** `from`/`before` as `YYYY-MM-DD` return the same 2 items (including C) as instant bounds, echoed as midnight UTC. | Window bounds are date-friendly, unlike `observed_at` (H116). A note at 09:00 falls inside its calendar day either way. |

## 31 December 2026 · window without `axis` (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H118 · a window without `axis` is rejected or inferred | **Disclosed, not silent (corrected 31 December during V3).** Bounds without `axis` leave the filter unapplied and omit `window` from the reply, but the response includes `limitations` with `ambiguous_axis` and guidance that the range was not applied and to set `window.axis`. A bogus axis returns `invalid_arguments`. | Omitting `axis` never silently drops the filter: candidates are returned with partial coverage and an explicit `ambiguous_axis` limitation. Callers should set `axis` explicitly and check the echoed `window`. |

## 31 December 2026 · inverted window (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H119 · `from` after or equal to `before` returns an empty set | **No.** Both return `invalid_arguments`. | Inverted or empty ranges are rejected, not treated as empty matches. |

## 31 December 2026 · strict argument shape (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H120 · unknown fields or a date-only `valid_at` are ignored | **No.** Both return `invalid_arguments`. | Recall arguments are strict: unknown fields and non-RFC 3339 `valid_at` are rejected. Clients must not send `namespace` or other transport fields. |

## 31 December 2026 · unknown `ids` (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H121 · an unknown id errors the whole `ids` recall | **No.** A fake id returns a placeholder item with `status: unavailable`; real ids in the same call still return content. An empty `ids` list returns `invalid_arguments`. | Unknown ids are per-item `unavailable`, not errors. Callers must check each item's status instead of assuming a returned item has content. |

## 31 December 2026 · duplicate `ids` (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H122 · duplicate ids are deduplicated | **No.** `[id, id]` returns 2 items. | `ids` preserves the request list. Callers should deduplicate before calling. |

## 31 December 2026 · `retract` edge cases (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H123 · retracting an unknown id errors | **No.** Unknown id returns per-item `status: unavailable`. Empty `ids` and missing `reason` return `invalid_arguments`. | `retract` reports unknown ids per item, like `ids` recall (H121). |

## 31 December 2026 · double `retract` (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H124 · retracting twice errors | **No.** First call: `retracted`. Second call: `already_retracted`. | `retract` is idempotent by status. Clients can retry safely. |

## 31 December 2026 · duplicate hint words (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H125 · repeated hint words change the result or error | **No.** `scaffold`, `scaffold scaffold` and `scaffold foreman foreman` all return 8 items. | Hint duplicates are tolerated. Distinctness guidance is about coverage, not validity. |

## 31 December 2026 · punctuation in `query` (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H126 · question marks and quotes break matching | **No.** `Iveroak`, `Iveroak?`, `"Iveroak scaffold"` and `Iveroak scaffold?` all return 2 items. | Punctuation is ignored for these terms. The literal-term warning applies to numbers, signs and codes, not to `?` or quotes here. |

## 31 December 2026 · numeric literals (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H127 · `7` also matches `A7`, `-7` and `7%` | **No.** Each query returns exactly its own note: `7` only MARKER-7, `A7` only MARKER-A7, `-7` only MARKER-M7, `7%` only MARKER-P7. | Numbers, signs and units are literal in `query`, as documented. |

## 31 December 2026 · numeric hints (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H128 · `hints: 7` matches every note containing the digit 7 | **No.** `hints 7` returns only MARKER-7; `hints A7` returns only MARKER-A7. | Hints treat numbers and codes as whole tokens here, same as `query`. |

## 31 December 2026 · date text in `query` (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H129 · a date in `query` filters by observed date | **No.** `2015-10-27` returns only the note whose text contains that date; an absent date returns 0. | Dates in `query` are literal text. Time filtering belongs in `window` (H88/H101). |

## 31 December 2026 · Russian word forms (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H130 · Russian inflections miss | **No.** `леса`, `лесу`, `лесов` and `Иверок` each return both Russian notes. | Russian word forms are folded like English ones (H106). |

## 31 December 2026 · future `observed_at` (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H131 · a note observed in the future is returned by default recall | **No.** Stored with `observed_at` 2030, but default hints recall returns 0 (default `valid_at` is server now). | Future-dated observations are invisible until `valid_at` reaches them. Importers must not date notes ahead of the server clock. |

## 31 December 2026 · reaching future notes (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H132 · a future window shows a future note without `valid_at` | **No.** `valid_at` 2031 returns the 2030 note; a `window` 2029-2031 with default `valid_at` returns 0. | `valid_at` gates future observations; `window` alone does not override it. Both are needed to see future-dated notes. |

## 31 December 2026 · window plus `valid_at` (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H133 · combining `window` and `valid_at` shows the future note | **Yes.** With both, the 2030 note is returned (n=1). | The two filters compose: `valid_at` lifts the now-cap, `window` narrows the range. |

## 31 December 2026 · undated notes (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H134 · a note without `observed_at` is visible in `observation` windows | **No.** Visible to plain hints, but an `observation` window returns 0. | Undated notes are excluded by dated windows (`dated_observations_only`). Imports that omit dates lose window recovery. |

## 31 December 2026 · future `valid_from` (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H135 · a note with future `valid_from` is hidden until then | **No.** With past `observed_at` and `valid_from` 2030, default recall returns it (n=1). | `valid_from` does not gate visibility here; `observed_at` vs `valid_at` does (H131/H132). |

## 31 December 2026 · `valid_at` before `valid_from` (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H136 · `valid_at` before the note's `valid_from` hides it | **No.** Returned at day 200, 300 and 301 alike. | `valid_from` is not enforced as a validity gate in these recalls. Do not rely on it for time-travel queries. |

## 31 December 2026 · `snapshot` with `valid_at` (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H137 · `snapshot` can be combined with a new `valid_at` | **No.** Returns `invalid_arguments`. | A snapshot pins its own cutoffs. To change `valid_at`, start a fresh recall. |

## 31 December 2026 · `snapshot` with `window` (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H138 · `snapshot` rejects a repeated `window` | **No.** Reusing the snapshot with the same `axis`/`from`/`before` returns 8 items. | Windows may be copied with a snapshot (unlike `valid_at`, H137). The pinned cutoffs still apply. |

## 31 December 2026 · `snapshot` with a different `window` (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H139 · a different window with a snapshot is rejected | **No.** Accepted (n=8). Which window applied could not be distinguished from first pages alone. | Do not assume the new window takes effect; copy the original window or start fresh. |

## 31 December 2026 · `ids` with `snapshot` (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H140 · `ids` rejects a `snapshot` | **No.** Both return the note (n=1). | `ids` verification may reuse a snapshot. |

## 31 December 2026 · `ids` with search terms (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H141 · `ids` can be combined with `query` or `hints` | **No.** Both return `invalid_arguments`. | `ids` is an exclusive selector, like `cursor`. Verification uses `ids` alone (plus optional `snapshot`/`window`). |

## 31 December 2026 · `include_partial` with `hints` (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H142 · `include_partial` works with `hints` | **No.** Returns `invalid_arguments`. | `include_partial` is query-only, as documented. Hints searches always use the partial-match path. |

## 31 December 2026 · `include_partial` on a strict query (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H143 · `include_partial: true` adds related sources | **Not here.** `query hoist L-4` with true, false or omitted all return only the exact note. | No related addition was observed in this layout. Do not expect `include_partial` to surface neighbours that miss a required term. |

## 31 December 2026 · detail length caps (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H144 · strict `query` marks truncated items | **Flagged at page level (corrected 31 December during V6).** A 2,018-character note returns 300 characters at `brief`, 1,200 at `standard`, full at `full`. The item itself has no `partial_match` or `preview_offset`, but the page carries `limitations: ["truncated"]`, `next_source_offset` 300 or 1,200, a `cursor`, and guidance to call recall with the cursor alone. `overview` uses `source_preview` and `preview_offset` (0 when the clipped prefix starts at the original start). | Strict truncation is disclosed by page metadata and a text cursor, not by an item flag. Callers must check `limitations`/`next_source_offset`/`cursor` or request `detail: full`. |

## 31 December 2026 · overview excerpt window (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H145 · `overview` returns a prefix only | **No.** For a term deep in a long note, `overview` returns a 300-char excerpt starting at `preview_offset` 1106, containing the term. | Overview excerpts are term-centred. A present `preview_offset` (even 0) marks clipped text; verify by `ids` with `full` detail. |

## 31 December 2026 · cursor continues a long source (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H146 · a cursor moves to the next source | **No, for split sources.** `brief` on a 1,300-char note returns 300 chars with a cursor; following it returns the next 300 chars of the same note. | A cursor first exhausts the current source. Check `source_offset`/`next_source_offset` before assuming the next page is a new source. |

## 31 December 2026 · `other_matches` (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H147 · a split first source previews later hits in `other_matches` | **Not observed here.** `brief` with a long and a short note returns one 41-char item with a cursor and no `other_matches` key. | Later hits are reached through the cursor in this layout. Do not rely on `other_matches` previews appearing. |

## 31 December 2026 · page offsets (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H148 · `start_index` tracks the selection position | **Yes.** Pages advance `start_index` 0, 8, 16 with `page_size` 8; `source_offset` stays 0 when sources are not split. | `start_index` is the selection cursor in item units. `source_offset` is only for split-source continuation (H146). |

## 31 December 2026 · `coverage` (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H149 · `coverage` distinguishes complete from partial replies | **Not observed.** Paged, windowed and no-match replies all report `coverage: partial`. | Do not use `coverage` alone as an exhaustiveness signal. Use the presence of a cursor and `selection_limit` instead. |

## 31 December 2026 · `selection_limit` threshold (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H150 · `selection_limit` appears only above 64 matching items | **Confirmed.** Stores of 10, 63 and 64 repetitions: no `selection_limit`. 65 and 100: `selection_limit` present. | The 64 cap is on matching items, not total store size. `selection_limit` means matches were dropped, not merely paged. |

## 31 December 2026 · `truncated` (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H151 · `truncated` appears whenever a page is full | **No.** A 5-item store returns all 5 with no `truncated` and no cursor. | `truncated` marks remaining matches beyond the page, not a full page by itself. No cursor plus no `truncated` means the selection is exhausted. |

## 31 December 2026 · `guidance` on empty results (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H152 · empty results carry recovery guidance | **Yes.** A no-match `query` returns guidance about literal numbers/dates, windows and trying hints; a paged match returns cursor guidance. | Empty results are actionable, not silent. Agents should follow the guidance before concluding absence. |

## 31 December 2026 · `partial_match` flags (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H153 · every hints item is flagged `partial_match` | **Yes.** All 8 hints items carry `partial_match: true`; strict `query` items carry no such field. | Hints results are leads, not confirmations. Verify each by `ids` with `full` detail. |

## 31 December 2026 · `query` term combination (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H154 · `query` matches any of its terms | In this two-term test, `hoist L-4` matched only the note containing both terms. `hoist zzzznomatch` matched none. | Keep required codes in `query`. Longer queries can return a `partial_match` lead. Verify all required terms before relying on it. |

## 31 December 2026 · `hints` term combination (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H155 · `hints` matches any one term | `hints` with `hoist load` found only the note containing both terms. A three-term hint can retain a match with one missing term. | Inspect the evidence. The two-term result does not establish a general requirement for every hint. |

## 31 December 2026 · hint count (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H156 · an unmatched hint term is ignored | `scaffold` and `scaffold foreman` each found eight sources. `scaffold zzzznomatch` found none. | An unmatched word can eliminate a short match. In the bilingual four-term control, unquoted hints admitted three additional sources missing one term. |

## 31 December 2026 · hint word order (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H157 · hint order must match the source order | **No.** `maximum load` and `load maximum` both return both notes; only the order flips. | Hint order is a ranking signal, not a phrase requirement. Keep source order as a preference, not a constraint. |

## 31 December 2026 · `query` word order (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H158 · `query` order changes which notes match | **No.** Both orders return both notes, in the same (newest-first) order. | `query` order does not affect matching here. Unlike hints (H157), it did not even change ranking. |

## 31 December 2026 · ranking: recency vs term frequency (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H159 · repeating the search term promotes an older note | **No.** The newer note with one occurrence ranks before the older note with three, in both `query` and `hints`. | Write recency dominates term frequency in this layout. Consistent with H64/H82: later writes win. |

## 31 December 2026 · ancient date, newest write (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H160 · an `observed_at` from 2010 ranks last | **No.** Written after 100 repetitions, the 2010 note is first in hints. | Ranking follows write order even when dates say otherwise. Date-based re-ranking is not happening. |

## 31 December 2026 · same-date tie (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H161 · equal `observed_at` keeps write order | **No.** Second-written note ranks before the first. | Ties break by recency of write, newest first. |

## 31 December 2026 · batch internal order (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H162 · batch items keep submission order in recall | **No.** Items submitted 1, 2, 3 return as 3, 2, 1. | Recall reverses write order within a batch too. Import order is the ranking order, reversed. |

## 31 December 2026 · undated item fields (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H163 · omitting `observed_at` fills it from the write time | **No.** The item has `recorded_at` but no `observed_at`. | Observation and recording times stay distinct. Undated imports stay undated (see H134). |

## 31 December 2026 · `recording` window for undated notes (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H164 · undated notes are unreachable by windows | **No.** A `recording` window covering the write time returns the undated note. | Undated notes need the `recording` axis, not `observation` (H134). |

## 31 December 2026 · attribution round trip (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H165 · `source_ref`/`interpretation`/`origin` survive to `full` detail | **Yes.** Returned under `attribution` with `declared_origin`, `interpretation`, `interpretation_status: unverified` and `source_ref`. | Attribution is preserved and marked unverified. It is metadata, not a ranking lever (H98). |

## 31 December 2026 · `corrects` on an agent connection (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H166 · an agent can supersede a source with `corrects` | **No.** Returns per-item `correction_unavailable`. | Corrections require an authorized claim path. Agents express corrections as new observations (see H92 `retract`). |

## 31 December 2026 · `based_on` to an unknown id (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H167 · `based_on` accepts any id string | **No.** Returns per-item `reference_unavailable`. | Evidence links must point at stored sources. Dangling references are rejected at write time. |

## 31 December 2026 · identity aliases (graph, offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H168 · an asserted alias finds notes that only use the canonical name | **Yes, via the declared name.** With `identity: {name: "Iveroak", aliases: ["Ive"]}`, `query: "Ive"` returns both notes mentioning `Iveroak`, including one with no identity assertion, and the response reports `subject.Resolved` with the binding. When the notes contain neither name nor alias, `query: "Ive"` returns 0. | Alias resolution expands to the declared name for lexical matching; it does not make unrelated text findable. Names resolve only where the content states them. |

## 31 December 2026 · shared alias across identities (graph, offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H169 · the same alias on two names picks one | **No.** `Ive` on both `Iveroak` and `Durandel` makes `query: "Ive"` and `hints: "Ive scaffold"` return 0 items with `ambiguous_subject` and guidance to confirm the intended identity. Canonical names still match nothing because their notes omit the names. | The alias graph is a namespace, not a synonym soup. Ambiguous aliases must be disambiguated by a unique name or the caller's confirmation. |

## 31 December 2026 · identity assertion validation (graph, offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H170 · empty, duplicate or self aliases are accepted | **No.** Empty aliases, alias equal to name after normalization, duplicate aliases and blank name all return per-item `invalid_identity` on `identity`. An unknown field inside `identity` returns `invalid_item` on `identity`. | Identity assertions require a name and at least one distinct nonblank alias. Invalid assertions are rejected per item without failing siblings. |

## 31 December 2026 · `based_on` visibility (graph, offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H171 · evidence links survive to `recall` | **Yes.** `ids` and `query` detail `full` return `attribution.based_on` with the cited source id and add `unverified_basis` to `limitations`. | `based_on` is visible provenance, not a verified derivation. Callers must still check the cited source. |

## 31 December 2026 · `based_on` co-retrieval (graph, offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H172 · a `based_on` link pulls the cited source into search results | **No.** Querying a term unique to C returns only C (with its `based_on` attribution); querying only A returns A; a shared term returns both because both contain it, not because of the link. | Links are provenance metadata for recall, not traversal edges. The graph does not expand search results along `based_on`. |

## 31 December 2026 · retracted source read surface (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H173 · a retracted source stays readable by `ids` | **No.** After `retract` succeeds, `recall` with `ids` at full or standard detail returns one entry `{status: "unavailable"}` and omits the id. `query` and `hints` return 0 items. A second `retract` returns `already_retracted`. | Withdrawal removes a source from all agent reads. An `unavailable` id entry does not say whether the id never existed or was withdrawn. |

## 31 December 2026 · `retract` reason validation (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H174 · an empty or oversized reason is accepted | **No.** Empty, whitespace-only and 4,097-byte reasons return `invalid_arguments` on `reason`; a 4,096-byte reason succeeds. | Reasons are mandatory bounded audit text. |

## 31 December 2026 · retraction cascade along `based_on` (graph, offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H175 · withdrawing a cited source leaves its dependents readable | **No.** With A referenced by C and E, and C referenced by D, retracting A hides A, C, D and E on `ids` (all `unavailable`) and on query; citing the withdrawn A returns `reference_unavailable`. Each dependent can still be retracted individually (`retracted`, not `already_retracted`). | `based_on` is a dependency edge for withdrawal: retraction cascades transitively to all dependents. The link graph is real for lifecycle even though it does not expand recall (H172). |

## 31 December 2026 · observation vs recording windows (bitemporal, offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H176 · an old observation recorded today is found by a `recording` window for 2020 | **No.** Note observed `2020-01-10`, recorded `2026-12-31`: the `observation` window for January 2020 returns it (with `dated_observations_only`); the `recording` window for January 2020 returns 0; the `recording` window for today returns it. | The two clocks are independent filters. A caller asking "what was recorded in 2020" cannot find a backdated observation recorded now. |

## 31 December 2026 · `valid_at` observation cutoff (bitemporal, offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H177 · `valid_at` before `observed_at` still returns the source | **No.** Note observed `2020-01-10`: `valid_at` `2019-01-01` and `2020-01-09` return 0 items / `unavailable` by `ids`; `valid_at` equal to the observation timestamp includes it. | `valid_at` is an inclusive cap on observation time. It filters even direct `ids` reads when the cutoff precedes the observation. |

## 31 December 2026 · `known_at` recording cutoff (bitemporal, offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H178 · `known_at` before `recorded_at` still returns the source | **No.** With `known_at` one second before the note's `recorded_at`, `query` returns 0 and `ids` returns `unavailable`; one second after includes it. | `known_at` is a hard transaction-time cap across search and direct reads. Together with `valid_at` it gives as-known-then queries. |

## 31 December 2026 · `valid_at` between versions (bitemporal, offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H179 · `valid_at` selects the version current at that date | **Partly.** Two observations (`north` on 2020-01-10, `south` on 2020-06-10) both matching `bay safety`: before both returns 0; between returns only `north`; after both returns **both** (`south` then `north`). | `valid_at` cuts off future observations but does not resolve supersession: an older observation remains visible after a later one exists. Callers must compare dates and corrections themselves; there is no "current version" filter. |

## 31 December 2026 · snapshot with another clock (bitemporal, offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H180 · `snapshot` composes with `known_at` or `valid_at` | **No.** Sending `snapshot` with `known_at` returns `invalid_arguments` on `snapshot`: "A snapshot replaces both valid_at and known_at." | A selection pins both cutoffs. To change a clock, start a new selection without the snapshot. |

## 31 December 2026 · snapshot excludes later writes (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H181 · an old snapshot still shows sources written after it | **No.** A note written after the snapshot's `snapshot` is absent from a later search on that snapshot even with its unique word, and `ids` with the snapshot returns `unavailable` for its id. A fresh query sees it. | Snapshots pin both the cutoffs and the known set for search and `ids`. They are reproducible views, not live views. |

## 31 December 2026 · cursor keeps its selection across writes (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H182 · a new matching write appears in later cursor pages | **No.** With four notes, page 1 (`page_size: 2`) returned the newest two; after writing a fifth, following its cursor returned the remaining original two, not the new note. A fresh search returned the new note first. | A cursor is bound to the original selection and snapshot. Mid-pagination writes are invisible until a new search. |

## 31 December 2026 · snapshot after retraction (bitemporal, offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H183 · an old snapshot still returns a source retracted after it | **No.** A snapshot taken before `retract` no longer returns the source by query, and `ids` on the same snapshot returns `unavailable`. | Current withdrawal rules override pinned cutoffs. Snapshots do not restore retracted content. |

## 31 December 2026 · ambiguous window axis (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H184 · a window mentioning two clock words applies one of them | **No.** Query containing both `observed` and `recorded` with a window and no `axis` returns `limitations: ["ambiguous_axis"]`, guidance to repeat on the snapshot with an explicit axis, and the unfiltered item. No `window` is echoed. | Ambiguous wording leaves the range unapplied and discloses it. The caller must set `window.axis`. |

## 31 December 2026 · inferred window axis (bitemporal, offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H185 · a word like `recorded` sets the window axis | **Yes, and it filters by that clock.** Query `scaffold recorded` on a note observed 2020-01-10 and recorded today: with `window` 2019–2021 and no axis, the response reports `axis: "recording", inferred: true` and returns 0; with the same window today it returns the note; explicit `axis: "observation"` for 2019–2021 returns it with `inferred: false` and `dated_observations_only`. | The axis can be inferred, but the caller must verify `window.axis` and `inferred`. A date word in the query also acts as a required literal term in the note (see H184's content match). |

## 31 December 2026 · selector byte limit (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H186 · the 4096-byte selector limit counts characters | **No, it counts UTF-8 bytes across `query` and `hints` jointly.** 4096 ASCII bytes in `query`, 2048+2048 split, and 2048 Cyrillic `я` (4096 bytes) are accepted; 4097 ASCII bytes, a 4097-byte split and 2049 Cyrillic characters are rejected with `invalid_arguments`. | The limit is byte-based across both fields. Long Russian queries hit it roughly twice as early as ASCII. |

## 31 December 2026 · `ids` bounds (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H187 · `ids` beyond 64 or long ids are accepted | **No.** 64 ids and a 128-byte id are accepted (returning `unavailable` for unknown ids); 65 ids, a 129-byte id, a blank id and an empty list return `invalid_arguments` (empty list reports the selector field). | The 1–64 ids and 128-byte-per-id bounds are enforced strictly. |

## 31 December 2026 · attribution field validation (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H188 · blank or oversized attribution and unknown origin are accepted | **No.** Blank or 8,193-byte `interpretation`/`source_ref` return per-item `invalid_content` on that field; unknown `origin` returns `invalid_origin`; `user_statement` stores; 65 `based_on` ids return `invalid_item` on `based_on`. | Attribution fields have per-item validation and are rejected independently of sibling items. |

## 31 December 2026 · idempotency key bounds (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H189 · long or blank batch keys are accepted | **No.** A 512-byte key stores; 513 bytes and blanks return `invalid_arguments` on `idempotency_key`. | Retry keys are nonblank and at most 512 bytes at the request boundary. |

## 31 December 2026 · quoted phrase order (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H190 · a quoted phrase requires the words in that order | **No.** Notes containing `north bay` and `bay north` both match `"north bay"`, `"bay north"` and `«north bay»`; an absent second word (`"north zzz"`) returns 0, while unquoted `north bay` also returns both. | Quotes require every word in the pair to occur in any order, not adjacency or order. They constrain presence, not wording. |

## 31 December 2026 · negation in `hints` (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H191 · `not south` or `-south` in hints excludes the south note | **No.** `scaffold not south`, `scaffold without south` and Russian `scaffold не south` return 0 because all tokens become required; `scaffold -south` returns the **south** note (minus is not negation); quoted `"scaffold south"` returns the south note. Plain `scaffold note` returns both. | There is no negative filter syntax in `hints`. Words like `not`/`without` are literal required terms, and a minus sign does not exclude. Callers must filter out unwanted notes after reading them. |

## 31 December 2026 · `include_partial` on small stores (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H192 · omitted `include_partial` adds related partial sources when a strict query misses | **Partly (corrected 31 December during V7).** Two-term queries (`scaffold report`, `Iveroak north`) return either the strict match or 0 with no `partial_match`. With three descriptive terms (`Scaffold inspection report west`), omitted, `true` and `false` all return partial-only leads marked `partial_match` with `partial_matches_only` and guidance; for a nonempty strict selection only `true` adds related partial leads. | Partial fallback depends on the query layout and selection state. Callers must check `partial_match` and `partial_matches_only`; do not assume omission suppresses partial leads on a miss. |
| H193 · `include_partial: true` reorders or mixes related sources after strict matches | **No reorder, but it does add (corrected 31 December during V7).** Strict matches stay first in the same order under omitted, `true` and `false`; on the 3-note layout `true` appends the related south note with `partial_match: true` and guidance, while omitted and `false` return only the strict note. | `include_partial: true` expands a nonempty strict selection with `partial_match` additions without reordering the strict matches. Partial results are not limited to `hints`. |

## 31 December 2026 · `ids` with a window (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H194 · `ids` ignores a window that excludes the source's date | **No.** A source observed 2020-01-10 fetched by `ids` with an `observation` window for 2019 returns `{status: "unavailable"}` and `dated_observations_only`; the matching query returns 0. Without a window it is available. | `ids` bypasses search admission but not time filters. Withdrawal, clocks and windows all apply to direct id reads. |

## 31 December 2026 · `valid_at` and `known_at` together (bitemporal, offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H195 · both cutoffs combine as an as-known-then query | **Yes.** Source observed 2020-01-10 and recorded today: `valid_at` 2020-02-01 with `known_at` after recording returns it; the same `valid_at` with `known_at` one second before recording returns 0; `valid_at` 2019 with `known_at` now returns 0. | A result must satisfy both clocks (`observed_at <= valid_at` and `recorded_at <= known_at`). This is the only supported way to ask what was known at a past instant. |

## 31 December 2026 · code punctuation (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H196 · codes differing by punctuation or spacing match each other | **No.** `TS-9(4)` returns only the `TS-9(4)` note, not `TS-9(4)0`; `AB-17` returns only `AB-17`, `AB 17` only `AB 17`. | Alphanumeric code punctuation, parentheses, signs and spacing are exact. Keep codes in the source spelling as the skill says; a hyphenated code does not match a spaced variant. |

## 31 December 2026 · malformed arguments (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H197 · null fields and malformed windows are accepted or defaulted | **No.** A null `query`/`window` returns `invalid_arguments` on `input`; a malformed date, malformed timestamp or equal `from`/`before` returns `invalid_arguments` on `window`. | Nulls must be omitted, not sent. Window bounds must be valid inclusive-start / exclusive-end dates or RFC 3339 instants with `from < before`. |

## 31 December 2026 · item validation (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H198 · empty content or unknown fields are stored partially | **No.** Empty or whitespace content returns `invalid_content` on `content`; missing/null content or an unknown field returns `invalid_item`; a date-only `observed_at` returns `invalid_timestamp` on `observed_at`. All are per-item rejections. | Content and item shape are validated per position; bad items reject cleanly and do not block valid siblings. |

## 31 December 2026 · window and clocks combined (bitemporal, offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H199 · a window overrides the cutoffs or an invalid window still returns the note | **No.** Source observed 2020-01-10, recorded today: `valid_at` 2020-02-01 plus an `observation` window for January 2020 returns it; the same window with axis `recording` returns 0; an `observation` window for 2019 returns 0. | Windows and clock cutoffs apply together as a conjunction. An observation window older than a source's observation date excludes it even when `valid_at` is later. |

## 31 December 2026 · snapshot with a new window (offline)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| H200 · adding a window on a reused snapshot is ignored because the snapshot pins filters | **No.** A snapshot taken without a window, reused with an `observation` window for January 2020, returns the source and the same snapshot id; with a 2019 window it returns 0. | The snapshot pins clocks and the known set, not the window. Reusing a snapshot with a different window is the supported way to re-slice the same pinned history. |

## 31 December 2026 · hypothesis collection complete (H1–H200)

The collection ends at H200. The verification entries below record
offline MCP tests. No model ran and the task score has not changed.

## Verification

The experiments started at `b68e69ab`. Each check from V12 to V25
extends the preceding one. The table records the original branch names
and test commits for provenance. Some branches have since been retired.
The maintained cases run in the `agent_contract` integration target.
The individual experiments below describe what the server returned in
each fixture. Future rankings may change.

| Check | Branch | Test commit |
| --- | --- | --- |
| V1 | `verify/valid-from` | `eb797685` |
| V2 | `verify/valid-at-supersession` | `aab0d139` |
| V3 | `verify/window-axis` | `fe388f0d` |
| V4 | `verify/based-on-lifecycle` | `3683276a` |
| V5 | `verify/alias-ambiguity` | `933bf559` |
| V6 | `verify/strict-truncation` | `97b06932` |
| V7 | `verify/include-partial` | `00ef0567` |
| V8 | `verify/coverage` | `4489894f` |
| V9 | `verify/alias-clocks` | `0e3e486d` |
| V10 | `verify/pinned-dependencies` | `d44bfa5a` |
| V11 | `verify/crowded-provenance` | `526404e7` |
| V12 | `verify/crowded-window` | `e520beea` |
| V13 | `verify/recording-recovery` | `a02d9ecc` |
| V14 | `verify/recording-control` | `d52cd714` |
| V15 | `verify/recording-split` | `601c7bc4` |
| V16 | `verify/bounded-split` | `935375be` |
| V17 | `verify/paged-split` | `f7319ce0` |
| V18 | `verify/undated-split` | `2bd6ff16` |
| V19 | `verify/long-split` | `d8976f7d` |
| V20 | `verify/split-withdrawal` | `78ab8c7a` |
| V21 | `verify/alias-window` | `1677bb84` |
| V22 | `verify/alias-split` | `fcc27c81` |
| V23 | `verify/canonical-split` | `954b0f52` |
| V24 | `verify/alias-collision` | `b3b5154e` |
| V25 | `verify/canonical-namesake` | `83c7ee70` |

### V1 · future `valid_from` on ordinary observations (H135/H136)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| V1 · future `valid_from` gates an ordinary observation | **Verified, intended; no gap.** On branch `verify/valid-from`, `agent_verify_bitemporal_valid_from.rs` stores a plain observation observed 2020-01-10 with `valid_from` 2030: `remember` returns `warning: ambiguous_valid_from`, and `recall` by id returns the source by default and at `valid_at` 2029 and 2031, while `valid_at` before `observed_at` hides it. A single structured assertion (`subject: Atlas; dimension: budget; value: 30`) accepts `valid_from` without warning. Spec: `valid_from` is the known start of validity for applicable claims; ambiguous scope keeps the hint with a warning and leaves starts unknown. `AT_REVISION` therefore uses `t_ref`/observation clock for plain observations and only gates a claim-backed source by `valid_from_hint`. | Keep the current separation. `valid_from` is claim validity, not source visibility; callers should not expect it to hide an ordinary observation. |

### V2 · `valid_at` does not select a current version (H179)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| V2 · `valid_at` hides superseded observations | **Verified, intended; no gap.** On branch `verify/valid-at-supersession`, `agent_verify_bitemporal_valid_at.rs` stores `bay safety north` (observed 2020-01-10) and `bay safety south` (observed 2020-06-10). `valid_at` 2020-01-01 returns 0; 2020-03-01 returns only north; 2021-01-01 returns both with no supersession or conflict limitation. The older observation stays visible after the later one exists. | Keep the current cutoff semantics. `valid_at` bounds observation time, not a current-version pointer; callers must compare dates, conflicts and corrections themselves. |

### V3 · window without `axis`, inferred axis and two clock words (H118/H184/H185)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| V3 · omitting `axis` is silently unapplied | **Contradicted H118; current behavior is disclosed.** On branch `verify/window-axis`, `agent_verify_bitemporal_window.rs` shows a window without `axis` leaves the item unfiltered and omits `window`, but returns `limitations: ["ambiguous_axis"]` and guidance containing "not applied" and "window.axis". An explicit `axis: "observation"` applies the range with `inferred: false`. A single clock word (`recorded`) infers `axis: "recording", inferred: true` and filters by that clock; two clock words (`observed recorded`) leave the range unapplied with `ambiguous_axis` and return the candidate. H118 was corrected in place. | Keep the current disclosure. The earlier H118 "silently unapplied" note was stale; callers still set `axis` explicitly and verify the echoed `window`. |

### V4 · `based_on` links and withdrawal lifecycle (H121/H167/H172/H173/H175)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| V4 · `based_on` expands search or breaks withdrawal cascade | **Verified, intended; no gap.** On branch `verify/based-on-lifecycle`, `agent_verify_based_on_lifecycle.rs` shows a `based_on` citation appears under `attribution.based_on` with the `unverified_basis` limitation, but does not expand search: unique terms return only the note that contains them and a shared term returns both by text. Retracting A hides A, its dependent B and transitive C as `{status:"unavailable"}` on `ids` and removes all three from search; a later write citing A is rejected with `reference_unavailable` on `based_on` (retryable false), identical to citing an unknown id; B can still be retracted individually with `retracted`. | Keep provenance and lifecycle behavior. `based_on` is a dependency edge for withdrawal and disclosure, not a search-traversal edge; unavailable and unknown references stay indistinguishable. |

### V5 · ambiguous alias across two identities (H168–H171)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| V5 · ambiguous alias returns results or insufficient guidance | **Verified, intended; no gap.** On branch `verify/alias-ambiguity`, `agent_verify_alias_ambiguity.rs` binds alias `Keeper 12` to both `Mara Hale` and `Nora Lane`. `query: "Keeper 12"`, `query` plus `hints: "gate log"`, and `hints: "Keeper 12 gate log"` all return 0 items, `subject.Ambiguous` with both identities, limitation `ambiguous_subject`, and guidance to confirm the intended identity using a unique name on the same snapshot and window. Querying the unique canonical name `Mara Hale` resolves the subject and returns the note containing that name. | Keep suppression plus guidance. The caller must disambiguate; returning candidate items before confirmation would attribute the wrong identity. |

### V6 · strict query truncation disclosure (H144)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| V6 · strict `query` truncation is unmarked | **Contradicted H144; current behavior is disclosed.** On branch `verify/strict-truncation`, `agent_verify_strict_truncation.rs` stores a 2,018-character note. `brief` returns 300 characters and `standard` 1,200; both pages include `limitations: ["truncated"]`, `next_source_offset` 300 or 1,200, a `cursor`, and guidance to call recall with the cursor alone. `full` returns the whole note with no `truncated`, offset or cursor. Following the brief cursor returns the next 300 characters with `source_offset: 300` and `next_source_offset: 600`. `overview` for a prefix hit sets `preview_offset: 0` and `source_preview`. H144 was corrected in place. | Keep page-level truncation disclosure. Callers check `limitations`, `next_source_offset` or `cursor`; item-level `preview_offset`/`partial_match` are not set on strict hits. |

### V7 · `include_partial` expansion and partial-only misses (H192/H193)

| Hypothesis | Finding | Decision |
| --- | --- | --- |
| V7 · `include_partial` is inert or only affects ordering | **Partly contradicted H192/H193; behavior matches the spec.** On branch `verify/include-partial`, `agent_verify_include_partial.rs` stores three scaffold notes. For `Scaffold inspection report north`, omitted and `include_partial: false` return only the strict note, while `include_partial: true` keeps it first and appends `Scaffold inspection report south tower.` with `partial_match: true` and guidance. For the miss `Scaffold inspection report west`, omitted, `true` and `false` all return the same two `partial_match` leads with `partial_matches_only` and "Only partial_match leads" guidance. H192 and H193 were corrected in place. | Keep the current contract: `include_partial` requests or suppresses additions to a nonempty strict selection; on an empty strict selection, partial-only leads are disclosed regardless of the flag. Callers check `partial_match` and `partial_matches_only`. |

### V8 · distinguish search coverage from selection overflow (H149–H152)

On `verify/coverage`, three MCP contract tests passed. The same snapshot
reported `coverage: partial` for 65 matches capped at 64, an exact fit of
64 and a single earlier observation. Only the overflow reported
`selection_limit`. A separate empty numeric search also reported partial
coverage and gave refinement guidance. A missing cursor does not prove
that the search exhausted the store. Check the limits before scoring absence.

### V9 · check alias resolution on both clocks (H169, H181, H195)

On `verify/alias-clocks`, the MCP test `alias_clock_separates_late_knowledge_from_later_observations`
passed. A January binding resolved Observer 47 to Mara. After a later write
added a June binding for Nora, the same January 2021 cutoff gave two
candidates and no items. Moving only valid time to March 2020 or restoring
the first read's knowledge time independently recovered Mara's binding.
Keep both cutoffs when replaying identity decisions.

### V10 · verify a multi-parent withdrawal on a pinned read (H175, H183)

On `verify/pinned-dependencies`, the MCP test
`pinned_dependency_withdrawal_spares_an_independent_sibling` passed.
The first read at 1 February 2020 returned four January observations.
A report cited two sources and a summary cited the report. Withdrawing
one source made that source, the report and the summary unavailable on
the original snapshot. The independent witness remained readable. A
second supporting edge does not keep a dependent report visible.

### V11 · isolate the effect of a citation at the selection limit (H75, H91, H159)

On `verify/crowded-provenance`, two paired MCP tests passed. Each store
had a basis and 63 peers observed on 1 January 2020, then an update
observed on 3 January. At 4 January, both `query` and `hints` admitted
the update and excluded the basis without a link. Adding only
`based_on: [basis]` reversed both outcomes. The update stayed readable
by ID on the same snapshot. The test knew that ID from the write receipt.

The observation queries sort by `derived ASC` before recency. H75's
600-note result does not generalize to this boundary. Score admission
separately for derived and direct evidence. These tests do not establish
that promoting derived evidence improves task accuracy.

### V12 · probe beyond the latest visible observation (H71, H72, H101, H200)

Branch `verify/crowded-window` extends V11. Five tests passed, including
the two original controls. A second search on the same snapshot used
the latest visible observation plus one nanosecond as its inclusive lower
bound. Both selectors found the excluded 3 January update without its ID
or date as input. The hint result retained its citation to the 1 January
basis. Both clocks stayed fixed.

When the last write had the same observation time as the 64 visible
records, the second query returned nothing. This probe can find a later
observation. It cannot rule out a late write about the same period.

### V13 · recover a later write by recording time (H88, H164, H199)

On `verify/recording-recovery`, all six crowded-store tests passed.
With identical observation times, the strict query recovered the linked
update by starting one nanosecond after the latest visible `recorded_at`
on the same snapshot. The observation window returned zero. The query
used neither the update ID nor its timestamp. The returned update cited
the basis. H88 used a different range and write order. This result is
limited to a write later than every visible record.

### V14 · move one direct observation past the update (H82, H88, H100)

On `verify/recording-control`, all seven crowded-store tests passed.
Swapping only the final two writes left the linked update outside the
selection. The V13 recording probe now returned zero. One later direct
observation is enough to defeat the probe. Do not treat an empty tail
as evidence that there are no omitted updates.

### V15 · split recording history at a visible timestamp (H72, H88, H101, H200)

On `verify/recording-split`, all nine crowded-store tests passed. Two
extra strict searches split the original snapshot at the upper median
of the 64 visible recording timestamps. One window ended before the
pivot and the other started there. The result sets were disjoint and
contained all 65 IDs, including the omitted update, both when it was
written second and when it was written next to last. Neither window
reported overflow. Both clocks stayed fixed.

This uses no answer key. Two windows can still overflow on a larger or
uneven history. Measure additional calls before recommending this to agents.

### V16 · bound repeated recording splits on 129 observations (H72, H88, H150)

On `verify/bounded-split`, 204 MCP contract tests passed, including
11 crowded-store cases. Workspace Clippy passed with the CI feature set.

The 129 observations shared an observation time. The linked update was
written second. Each overflowing window split at its visible upper median
recording time, with the newer side read first. After two extra queries
two windows still needed work. Only 32 IDs belonged to finished windows.
After six extra queries, the finished windows contained all 129 distinct
IDs, including the update. The initial query counts separately. Setup
reads used to construct the store do not enter the search.

This is a test-only search strategy. It assumes dated, distinct recording
times and short overview items. It does not handle tied pivots, missing
dates or paged slices. It gives no evidence about task scores or the
cost of processing the extra text.

### V17 · count cursor calls inside recording windows (H109, H148, H182)

On `verify/paged-split`, 13 focused tests passed. The first request
still returned 64 rows. With eight rows per follow-up page, completing
the two windows took nine more calls, including seven cursor reads.
At eight calls only the 32-row window was complete. The last call
completed the other 33 rows, including the early linked update.
All pages retained both cutoffs. The V15 two-call cost requires large
enough pages.

### V18 · compare recording and observation windows without observed dates (H134, H164)

On `verify/undated-split`, 15 focused tests passed. All 65 records
lacked observation dates. The first 64 direct matches had recording
timestamps. Two recording windows recovered all IDs including the linked
update. An observation window from 2000 returned zero and disclosed
`dated_observations_only`. This does not cover missing recording times.

### V19 · verify long linked evidence after window refinement (H144, H145, H194)

On `verify/long-split`, 16 focused tests passed. A newer recording
window exposed a linked update missing from the first 64 results. Its
overview marked clipping and omitted the final destination. A full
read by the preview ID on the same snapshot and window returned the
exact multilingual text and the citation to the earlier basis. Counting
an ID as a recovered answer would overstate what the preview showed.

### V20 · recheck a dependency outside the selected window (H175, H183, H200)

On `verify/split-withdrawal`, 17 focused tests passed. The newer
window contained the update and excluded its basis. After withdrawal
of that older basis, repeating the pinned search lost exactly the update.
Full verification on the same window and snapshot returned unavailable.
A client must not keep relying on a cached preview after withdrawal.

### V21 · isolate an alias from its observation (H168, H200)

On `verify/alias-window`, the initial expectation failed. Observer 47
found Mara's February report without a window. With the same snapshot
and a February lower bound, the alias returned zero items and no subject.
Mara Hale still returned the report. The January identity binding was
outside the window. The focused test passed with this observed result.
Splitting by time can remove a match even without overflow.

### V22 · measure alias loss across recording slices (H168, H200)

On `verify/alias-split`, 19 focused tests passed. The unwindowed alias
returned 64 matches and reported overflow. The older recording window
returned 32 including the identity binding. The newer window returned
zero. Replacing the first page with the union loses 32 visible results
and still misses the linked update. V15 and V16 apply to literal searches.
Keep the original evidence and check subject resolution in every slice.

### V23 · retry with the name from a single binding (H168, H169)

On `verify/canonical-split`, 20 focused tests passed. The first page
supplied one binding and its canonical name. Using that name in the
newer window returned 33 rows. Adding them to the initial page and
deduplicating by ID recovered all 65 records including the update in
one extra request. This fixture has one person and no namesakes.
The test measures ID recovery only.

### V24 · check conflicting alias bindings on a single snapshot (H169, H195, H200)

On `verify/alias-collision`, all 214 contract tests and workspace
Clippy passed. At a March validity cutoff, Observer 47 was ambiguous
and returned no items. The January window resolved to Mara and the
February window to Nora on the same snapshot. A client cannot combine
these results under one person. Preserve ambiguity from the broad
query and compare binding sources before combining evidence.

### V25 · check a canonical retry against a namesake (H168, H169)

On `verify/canonical-namesake`, Observer 47 had one January binding.
Retrying the canonical name in February returned reports about two
different people. The reports cited different sources. The matching
name alone cannot attribute either report to the alias. A citation
identifies a basis and does not by itself prove identity. Treat V23 as
a way to find leads only.

All 22 focused tests and Clippy passed. Two existing candidate-pool
tests hit the stdio deadline at default concurrency. All 215 contract
tests passed with four test threads and unchanged deadlines.

## 31 December 2026 · checks retained on master

[Run the regressions](DOLPHINBENCH_P0.md#recall-regressions). The
`agent_contract` target covers V1–V11, V18–V22, V24–V25 and H195.
The tests use one stdio client and separate stores. V11 checks access
to a source omitted from the selection. The history probe records which
source lost its place. V12–V17 and V23 remain experiments. No automatic
window splitting or retry with a canonical name was added.

### Write order and citations

The [history probe](../../crates/eval-harness/participants/dolphinbench/diagnostics/history_probe.py)
ran on Memory MCP 3.8.0 with the same executable throughout
(`a2d587618ba8b874c7728835a909533176fb04521ea74d7f1d1be60b6ad37576`).
It placed an assignment at index 10 and a correction at index 590 or
2,990 in the Iveroak history. Indices start at zero. Observation dates
were fixed. Each store had its own snapshot. Within a store both queries,
the ID reads and the narrow windows shared that snapshot.

The following ranks held for both history sizes and both hint variants
(topic alone or topic with role). Each search selected 64 items. A dash
means the source was absent after all pages.

| Write order | Original assignment | Correction |
| --- | ---: | ---: |
| Chronological | — | 1 |
| Reverse | 1 | — |
| Both changes written last | 2 | 1 |

All six stores returned both sources by ID. Searching the nine-day
window around each observation also found that source. This control
uses dates supplied by the fixture. It does not show that an agent
could choose those dates. The 72 timed first-page reads ran alongside
other tests, so they support no latency comparison.

In the separate 65-source Orchard pair, the independent update ranked
first. With a single `based_on` link it dropped out and its basis ranked
64th. Both `query` and `hints` showed this change. A direct read still
returned the update and its citation. Keep the positive disclosure and
access checks. Leave the observed ranks free to improve.

### Replay after integration

I ran the 22 collection, preparation and replay commands for 15 public
studies in H5–H20. Both runs used the 3.8.0 executable identified above
and DolphinBench revision `81cb6f8405b40a9e76089cef650806a80af06ea2`.
The comparison used the earlier run on `verify/analysis` (`2a2f4d4f`).
All 4,016 table rows agreed on outcomes. The 23 decision flags also
agreed, including the decisions against adopting a strategy.

For H12, H12b, H14, H15, H17 and H19, I matched each returned ID to
its input receipt. All 11,164 positions on 3,208 pages from 672 histories
had the same source, content and order. The 64 H7 views and 24 H11 pairs
also matched their earlier packet hashes.

Timing fields differed in 3,616 rows. Size fields differed in 30 rows.
On 16 pages in H17 and H19, the fractional part of `recorded_at` used
three or six digits. That accounts for the byte differences and their
effect on totals and medians. These runs do not establish a speed change.

### Scope of the results

The archive checks reconcile calls and fact positions with the original
task outcomes. Five private studies reproduced their exports byte for
byte with the [registered controllers](DOLPHINBENCH_P0.md#replay-a-registered-study).
These checks add no agent attempts or grades. Whether a different
retrieval rule improves completed actions remains open.
