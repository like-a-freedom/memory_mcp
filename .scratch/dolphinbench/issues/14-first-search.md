# Does including the request in the first search preserve corrections and links?
Type: task
Label: wayfinder:task
Status: resolved
Assignee: like-a-freedom
Blocked by: 11

## Question

In the [fixed-search comparison](11-lexical-comparison.md) the ranked reply lacked a required note on six requests, even before applying the page limit. Could the missing information be recovered with clues the user already supplied? This is separate from [whether to read on](12-read-choice.md) after the first page.

Compare a topic alone with the same topic followed by the user's verbatim question. Use one ranked search per arm. Neither arm may see labels, expected values, later turns or hints derived from outcomes. Fix the two constructions, server profile, timing and measurement rules before collecting results. Hold permissions, snapshot, both clocks, result limit and visible byte budget constant. Do not change the ranker.

Use fresh, independently authored histories with matched topics and paraphrased questions. Include updates, links across notes, current assignments with no correction, no answer, similar names and proposed changes that never took effect. Separate clues present in the question from clues available only after reading a note. Mirror insertion order without changing effective dates. Keep variants of one history together.

Score all necessary passages in the visible page and in the full reply separately. Report each direction of change, newly displaced evidence, stale assignments shown alone, unrelated matches, bytes and median and p95 search time. Stop on any scope violation. Reject the change if it introduces stale-only evidence or loses a previously complete case. Require a replicated coverage gain within predeclared cost limits before considering a client change.

Work offline first. A visible passage alone cannot establish that the agent would use it. Any test of actual edits requires independent histories, frozen outcomes and a new budget.

## Answer

**Keep current guidance.** [The first search](../../../docs/evals/FIRST_SEARCH.md#results) found all required notes in 32 of 48 answerable variants with the topic and 42 with the question appended. The gain held across both wordings and both insertion orders in only one of four linked histories. Robust coverage stayed at four of six histories in the first block and rose from four to five in the second. The first block failed the replication requirement.

No required passage was lost. Neither search exposed an obsolete value alone. Both cost limits passed, but unrelated visible notes rose from 36 to 58. The six remaining misses had the binding and lacked the value even in the full reply. Test [a lookup using the visible binding](15-current-version.md) on independent material. This study measured no actions.

- Protocol at `5268793b`, independently authored histories and separate annotations at `61616904`. The two reviews led to checks for truncation, references, immediate stops and journal integrity, plus a payload definition before collection at `c9a1eba3`.
- All 31 checks including real stdio passed, as did Ruff. The digest regression detected removal of the digest check. Offline replay and a separate recount verified the [public reports](../../../docs/evals/FIRST_SEARCH.md#how-to-check-the-results) at `f26274ed`. No paid calls, product changes or regrading.
