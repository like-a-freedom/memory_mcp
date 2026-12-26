# Which memory changes helped?

The [25 December full run](DOLPHINBENCH_FULL_RESULTS.md) adds evidence
on all 600 tasks. See the [next experiments](DOLPHINBENCH_STUDIES.md).
The paired results below retain their original tasks and judge.

**16 December 2026.** History helped GPT-6 Luna finish more tasks than
empty memory. Several search changes made sources easier to find. No
paired server comparison has established a repeatable gain in completed
tasks. See the [four comparisons and open work](README.md#dolphinbench).

## Where agents lost evidence

The [first diagnosis](DOLPHINBENCH_DIAGNOSIS.md#failure-analysis) classified
16 graded failures with history. Three agents made no read. Six still
lacked evidence after offline expansion. Four could have found it by
reading further. Three already had every listed source on the first pages.

In the [fourth paired trial](DOLPHINBENCH_DISCOVERY.md#evidence-and-actions),
both agents requested a checked action on 28 tasks requiring 63 facts.
The reference saw a complete listed document for 20 facts before acting.
The candidate saw one for 30. Coverage of **every** required fact rose
from 7 to 12 tasks. A read requested alongside an action arrives too late
to inform it.

Of 14 candidate failures, ten had no listed source before the action,
one had partial coverage and three had full coverage. The agent left
26 of 27 offered continuations unread. Following every cursor in a replay
can exceed the live tool budget. Showing a source cannot guarantee the
agent uses it or makes the right application call.

## Supported by the checks

| Hypothesis | Observation | Limit |
| --- | --- | --- |
| [Search at the time of the story](DOLPHINBENCH_RETRIEVAL.md#correction-to-the-first-run) | All 17 future targets were absent at the host date. Supplying `valid_at` restored 9 in the first five results | Eight still missed. This fixed the test setup. The server clock policy stayed the same |
| [Match complete numbers before limiting results](DOLPHINBENCH_RESULTS.md#offline-retrieval-replay) | Nine empty searches returned records. First-page coverage rose from 33 to 37 of 61 facts | 24 facts still lacked a listed source. [Some numbers describe a new request](RECALL_QUERY_EVIDENCE.md) |
| [Use overview to scan long records](DOLPHINBENCH_DIAGNOSIS.md#delivery-experiment) | The first overview exposed 41/61 source references, as many as following all original cursors on that build | A source ID or excerpt can require another read to verify the text |
| [Keep optional clues separate from required terms](DOLPHINBENCH_DISCOVERY.md#fresh-retrieval-results) | On 60 other tasks, short searches found 30/138 facts in the first five with `query` and 67/138 with `hints`. There were 43 gains and 6 losses | Handwritten searches. Median time rose from 101 to 326 ms. [More alternatives appeared without the target](DOLPHINBENCH_DISCOVERY.md#transfer-results) |
| [Stem Cyrillic before transliteration](CYRILLIC_SEARCH.md) and [handle Russian question forms](RECALL_RUSSIAN_QUESTIONS.md#results) | First-five hits on 5,036 SberQuAD questions rose from 1,342 through migration 074 to 1,964 before the question change and 2,448 after it | Alternatives with the target excluded rose from 130 to 944. [Word-form changes alone](RECALL_RUSSIAN_FORMS.md#xquad-results) left XQuAD at 326/1,190 |
| [Bound work on long and frequent terms](RECALL_SEARCH_RELIABILITY.md) | Android replay errors fell from 430/699 to zero. The 269 previously successful responses kept their primary IDs in order | 196 additional first-five hits came from recovered requests. This was a retry on known inputs |
| [Pack pages against the actual byte limit](RECALL_RELEASE_VERIFICATION.md#page-boundaries) | Of 36 boundary cases, 6 fit on one page before and 25 after. All 11 oversized cases still needed two | In 208 other reads the count fell from 2,052 to 2,039 pages. No read grew longer |

## Mixed or unsuccessful

* **Better retrieval alone.** The [fixed-query gains](RECALL_SEARCH_TRANSFER.md#results)
  did not carry over to the [next agent trial](DOLPHINBENCH_RECALL_TRIAL.md#results).
  Both sides saw full sources for 32/61 facts before acting. The candidate
  returned fewer bytes and passed one fewer scheduled task.
* **Broader matching.** [Exact literals](RECALL_LITERAL_EVIDENCE.md),
  [composite terms](RECALL_COMPOSITE_TERMS.md) and [identifier boundaries](RECALL_LITERAL_BOUNDARIES.md)
  protect distinct values. Dropping every number can change the request.
  [Replacing all searches](DOLPHINBENCH_DISCOVERY.md#agent-results) with
  optional clues lost four previously visible facts in the discovery arm.
* **More aggressive ranking.** [Diversity and proximity rules](RECALL_SOURCE_COVERAGE.md)
  lost hits. On the [local model test](RECALL_SEMANTIC_SELECTION.md#can-two-local-models-put-better-sources-first),
  E5 reranking cut short-query first-five hits from 67 to 45. Rank fusion
  reached 59. Appending semantic candidates reached 68 but lost 17 hits
  across the full list. These results concern the tested models and inputs.
* **Broader excerpt matching.** Matching word forms everywhere hid some
  exact passages. The [fallback](RECALL_PASSAGE_VISIBILITY.md) showed
  the intended passage in 26/32 controlled cases, up from 12. It still
  lost one ordinary TyDi answer span.
* **Word order.** [Preserving repeated words](RECALL_QUERY_ORDER.md)
  raised first-five coverage on short searches from 67 to 69 of 138 facts.
  All-fact coverage stayed at 26/60 tasks. Android fell from 286 to 283
  first-five hits. The [3.2.1 patch comparison](RECALL_RELEASE_VERIFICATION.md)
  kept all 1,900 ordinary lists unchanged. With `hints`, TyDi stayed at
  860/1,252 and reduced FiQA went from 358 to 361/648. Neither test ran an agent.
* **Changing the order of earlier results.** In [120 replayed agent searches](RECALL_RELEASE_VERIFICATION.md#what-changed-from-the-agent-trial),
  seven first-page lists changed. Two extra query–fact matches gave
  the same task access to facts its other searches already covered.
  No attempt gained coverage at any of the three measured stages.

## Still a hypothesis

A [separate topic search](RECALL_SEMANTIC_SELECTION.md#follow-up-cost-before-the-first-checked-action)
could have exposed full sources for 38/63 facts instead of 30/63 in the
discovery arm. This simulation added 27 reads and 210,673 bytes. It
assumes every clue in those follow-ups can safely be optional. It says
nothing about eight additional successful tasks.

Test the idea on new data with fixed budgets. Include source-absent
controls and near matches with a different amount, date or identifier.
Keep required terms binding. Freeze the server and protocol before selecting
new agent tasks. Keep task IDs, labels, histories and expected answers out
of production ranking, prompts and embedded guidance.

## Recount the comparisons

Use the [history](dolphinbench-local-2026-12-15.csv),
[server](dolphinbench-servers-2026-12-15.csv),
[recall](dolphinbench-trial-attempts-2026-12-15.csv) and
[discovery](dolphinbench-discovery-attempts-2026-12-15.csv) attempt rows.

1. In the first file select only `memory-3`, `memory-4` and `memory-5`.
   Pair arms by `persona` and `task` within each comparison. Preserve leading zeros.
2. Count `passed = 1` over scheduled tasks per arm. For gains and losses
   require `status = complete` in both arms. Never convert a blank grade to zero.
3. For early coverage require `checked_action_requested = 1` on both
   sides. Sum `prior_facts_with_full_source` and `facts` separately.
   A task has complete coverage when those fields agree on that row.

The four closed response allowances were
[459/500](DOLPHINBENCH_RESULTS.md#response-allowance),
[108/180](DOLPHINBENCH_SERVER_COMPARISON.md#accounting-and-verification),
[333/600](DOLPHINBENCH_RECALL_TRIAL.md#integrity-and-cost) and
[331/600](DOLPHINBENCH_DISCOVERY.md#agent-results). They include judging
and any charged reservations. The first includes earlier diagnostics.
These counts give no dollar cost. Public tables support recounts.
Replaying private histories and judge responses requires the original stores and receipts.
