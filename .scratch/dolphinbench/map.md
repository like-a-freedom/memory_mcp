# Improve memory-assisted task completion
Label: wayfinder:map
Status: resolved

## Destination

Identify and implement changes that improve completed actions on independent histories within fixed safety, time and cost limits. Measure the contribution of memory separately from client behavior.

## Notes

Check the [hypothesis log](../../docs/evals/DOLPHINBENCH_HYPOTHESES.md) before each study. Record the evidence, limits, decision and open questions there when you close it.

This effort includes implementation. Use TDD and independent standards and specification reviews before closing a task. Track one decision at a time in the local Markdown tracker. Read the Status, Assignee and Blocked by lines in issues/ to find unclaimed work whose prerequisites are resolved. Commit the evidence for each decision.

Keep historical grades immutable. Exposed tasks are diagnostics only. No benchmark-specific product behavior or access to answer keys. New paid calls need a new budget. Use Luna as agent and Terra alone for new semantic judgments. Keep deterministic checks separate.

## Decisions so far

- [Can new paired studies use the same semantic judge as the full run?](issues/01-paired-judging.md) Yes. New semantic comparisons use Luna as actor and Terra as sole judge. Historical Luna pairs are replay-only.
- [Which failures can be attributed to the simulator or client?](issues/02-measurement-audit.md) Two required tools were missing. All 13 invalid reads recovered. Straight quotes independently suppressed complete sources.
- [Where does the decisive passage first disappear?](issues/03-source-audit.md) Seven sampled failures lacked a decisive passage. Track application delivery separately and verify evidence before each effect.
- [What does history access add over empty memory and simple search?](issues/04-controls.md) Among 120 pairs, 78 passed only with history and one only with empty memory. Simple search passed scoped visibility checks. Its performance on those 120 assignments is unknown.
- [Which second read recovers missing evidence without relaxing constraints?](issues/05-retrieval.md) Pagination recovered passages within a note and focused searches recovered passages across notes. Every fixed continuation also exposed new distractors. Keep guidance unchanged.
- [Does the client choose and verify the requested action?](issues/06-action.md) Verification passed 73 of 91 matched cases and the control passed 72. Unchecked sends fell from three to zero. Both clients edited records without clear permission on the same three requests. Keep guidance unchanged and [test authority separately](issues/13-permission.md).
- [Does verification preserve conditions and attribution?](issues/07-attribution.md) Full evidence yielded 28 control passes versus 26 with verification in 29 pairs. All six citation omissions with sufficient evidence lost a link between facts. Keep guidance unchanged and [test when to open a source](issues/12-read-choice.md).
- [Can paired prose quotes require every term regardless of source punctuation?](issues/09-quoted-prose.md) Yes on bilingual controls. The revised server recovered five missing sources per affected search and matched all 54 mixed conditions. Task impact remains unknown.
- [Does the leading change improve completed actions on independent histories?](issues/08-confirmation.md) Unknown. Defer a separate paid trial of quoted search. At most 16 of 600 recorded tasks could change under the stated assumptions, below the 30 net gains needed. Wording varied on repeated tasks.
- [When does an apparently supported action omit a required condition?](issues/10-evidence-scope.md) Explicit and standing requirements mattered even when every assertion had support. Check the actual change, factual support, reply restrictions and delivery claims separately. All 40 repeated synthetic packets agreed. Historical verdicts stand.
- [Does ranked recall beat word overlap under the same evidence budget?](issues/11-lexical-comparison.md) Only two of 24 pairs differed, both favoring ranked recall. Neither search solved a linked request. Nine stale writes had plausible explanations. Test [when to read on](issues/12-read-choice.md) and [what to include in the first search](issues/14-first-search.md) separately.
- [Can a caller choose when to continue from the visible reply alone?](issues/12-read-choice.md) The rule gained 32 verified answers but introduced eight stale ones. Keep current guidance. Test [a lookup using the visible binding](issues/15-current-version.md) on new histories.
- [Can a client distinguish preparing a change from permission to apply it?](issues/13-permission.md) The rule prevented four unauthorized writes and preserved all six requested changes. External passes rose from 28 to 34 of 36. A new clarification in the second block vetoed adoption. Check [whether a clarification actually holds up a draft](issues/16-draft-clarification.md).
- [Does including the request in the first search preserve corrections and links?](issues/14-first-search.md) It recovered ten complete links without losing a correction. Only one of four linked histories improved across wordings. Keep guidance unchanged and test [a lookup using the visible binding](issues/15-current-version.md).
- [Does a lookup using a visible binding catch revisions outside the initial search?](issues/15-current-version.md) It gained 32 verified answers but lost 16 when another team took over. Reject the rule. Test [whether one follow-up can find both a new team and a new destination](issues/17-responsibility.md).
- [Does a request for clarification actually hold up a draft?](issues/16-draft-clarification.md) Eight user requests accompanied usable work. Required codes identified all 16 usable drafts, but the wait rule left 18 of 44 known cases unresolved. Test [whether an unlisted address causes the client to withhold a usable draft](issues/18-draft-directory.md).
- [Can one follow-up find both a new team and a new destination?](issues/17-responsibility.md) It verified 80 more answers overall but lost 16 separate destinations and exceeded byte and latency limits. Reject the rule and [test when to identify the owner](issues/19-responsibility-first.md).
- [Does an unlisted address cause the client to withhold a usable draft?](issues/18-draft-directory.md) Both losses occurred on one project and only one followed a directory read. No replication.
- [Can the first read identify the current owner in time to verify the destination?](issues/19-responsibility-first.md) Replacing a topic word with the role gained 72 verified answers and lost 16 against each control. All losses involved paraphrases. Reject the rule and [test wording while keeping both topic clues](issues/21-paraphrased-corrections.md).
- [Does search miss corrections under paraphrase when both topic clues stay?](issues/21-paraphrased-corrections.md) Only one correction disappeared. Neither wording found the destination in either split handoff. [Check crowded histories](issues/22-crowded-sources.md) first.
- [Can a full first page preserve related evidence without displacing corrections?](issues/22-crowded-sources.md) A fixed time split lost complete sets without a gain. Only two of eight split projects kept both links across variants with hints. [Separate repeated prose and term coverage](issues/23-repeated-logs.md).
- [Does routine wording or overlap with the request displace a matching update?](issues/23-repeated-logs.md) Role labels in routine notes affected complete evidence in six projects at 64. Sentence variation alone did not. No retrieval change.
- [Which scores displaced matching updates?](issues/24-hint-scoring.md) All 36 omitted required matches per mode scored below the 64th note. Seven of eight gains in the term replacement came from competing counts and pairs at fixed weights.
- [How many missing sources reached the original selections?](issues/25-archive-ranking.md) All pages could cover 31 of 119 failed tasks with incomplete links. In the reconstruction only three of 57 missing links matched outside the 512 candidates.
- [Does a new query word or pair identify missing evidence?](issues/26-complementary-evidence.md) Only one of six projects per language passed the signal check. Stop before changing order.
- [Does switching wording beat a second page while keeping the subject?](issues/27-bound-rewording.md) In 96 pairs it gained 13 complete sets and lost 15. It also exposed six new old values without replacements. Keep the cursor option.
- [Can a year probe account for opportunities beyond paging?](issues/28-year-and-constraints.md) Three of 12 failures without an earlier successful hints-only search qualified. Both variants covered the same two. Defer blanket date changes.
- [Did a code prevent access to a general rule?](issues/29-identifier-scope.md) The recognizer missed all ten known action targets. No conclusion on transferring a rule.
- [Did an unlisted message contain distinctive wording?](issues/30-alternative-evidence.md) Yes for 14 failures and 19 passes. Repeated words alone cannot establish the same condition.
- [How often was the same evidence repeated?](issues/31-evidence-reuse.md) The 32 tasks outside the prior audit formed 30 groups. Eleven groups contained failures with no known prior overlap.
- [Do both sets of messages support the same detail?](issues/32-passage-review.md) Both readers assigned Same in 26 of 41 comparisons. In only three of 13 failures did every gap have that pair of ratings. Preserve alternative evidence and disagreements.
- [Could a longer read of the same source add evidence?](issues/33-excerpt-scope.md) Three failures had more text available for a missing listed link. The agent already saw the full text of every qualifying alternative in the reviewed failures.
- [Were other missing messages observed nearby?](issues/34-nearby-observations.md) Around the first visible time four failures had a new listed source. Every matching position also appeared in one of two existing probes.
- [Can a client choose a follow-up by cursor type?](issues/35-one-follow-up.md) Preferring a hints-only continuation gained six complete sets and lost eight against the optional opening in failures. Keep both options.
- [Does a missing word recover evidence?](issues/36-missing-clue.md) The extra word gained one complete set in failures against the original optional wording and lost six. Leave wording to the caller.
- [Does checking the record before asking help?](issues/20-check-before-asking.md) Both arms passed eight of eight available cases. The new instruction lost an abstention and a send. Keep existing behavior. No remaining budget.

## Implementation

**Closed 27 December 2026.** All 36 cards have decisions. The archive
replay, client comparison and independent reviews are complete. All
model budgets are closed. The measured task result is still 317/600.

* [Implemented](../../docs/evals/DECISIONS.md#recall-changes) a
  per-source clipping marker and optional overview size. The
  default remains eight positions for discovery. A combined miss
  now explains how to preserve the subject. Ambiguous names need
  clarification before another search.
* [Checked](../../docs/evals/DECISIONS.md#page-replay) all 312
  eligible searches on three copied histories. All 19,177 positions
  kept their order. Size 16 reduced full traversal calls from 2,410
  to 1,211 and increased first-page bytes by 83.7%. The extra links
  measure exposure. They do not establish better actions.
* [Optimized](../../docs/evals/DECISIONS.md#two-word-searches)
  two-word discovery. The candidate lookup now has two text scans
  instead of four. The 72 comparisons preserved all ordered items.
* **Review complete.** The 513th candidate regression failed when
  the ranking bound was bypassed. The old Rust selection API still
  compiles. Incompatible readers reject explicitly sized cursors.
  CLI and HTTP checks covered continuation, isolation and grants.
  The order of the client trials comes from the executed schedule.
  Cards 20 and 36 were initially active together. Keep future
  decisions sequential.

Reopen a question only under the
[conditions in the log](../../docs/evals/DOLPHINBENCH_HYPOTHESES.md#open-questions).

## Out of scope

Regrading historical runs, adjusting production rules to task keys or outcomes, modifying legacy suites, publishing scores and deploying to production.
