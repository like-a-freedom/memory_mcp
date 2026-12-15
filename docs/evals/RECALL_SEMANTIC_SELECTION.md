# Which search puts usable sources within reach?

15 December 2026 UTC · Local experiments on previously inspected data

**Decision.** Keep the current ranking of source observations. Give the
caller a clearer way to follow up an unbound search with optional clues.
An additional topic search could supply a full source for eight more facts
in the discovery arm. The agent would have to choose to ask, read the
response and act correctly. The [closed comparison](DOLPHINBENCH_DISCOVERY.md#agent-results)
still has 14 and 16 passes out of 30. The following experiments used
no agent, judge, remote inference, submission or new task grades.

## What the agent can do next

When a search without a resolved subject returns nothing or only partial
matches, `recall` now suggests `hints` alone **if every term is optional**.
Keep any required terms in `query`. Reuse the snapshot and any applied
window. Never infer that a code or value can be discarded. The server
does not run another search automatically. A resolved subject, a strict
hit on an earlier page or an existing discovery request rules out this
suggestion.

On [234 recorded openings](recall-guidance-openings-2026-12-15.csv)
the message changed on 66 empty and 86 partial-only ordinary searches.
All 16 discovery requests kept their guidance. After normalizing opaque
handles, every other response field matched. Total guidance bytes across
these openings rose from 48,127 to 56,045. Both versions use the same
[identifier boundaries](RECALL_LITERAL_BOUNDARIES.md#a-code-counts-once).

### Follow-up cost before the first checked action

Take the [28 paired tasks](DOLPHINBENCH_DISCOVERY.md#evidence-and-actions)
on which both agents requested a checked action. Preserve each arm's
successful text openings whose results had already reached the agent.
Keep tasks without any openings. Reopen at the original clocks in
isolated copies and verify all IDs and text offsets against the history.
The earlier snapshots are local to the original servers. Use a fresh
snapshot for each reopened selection and reuse it for the follow-up.

For the 61 eligible openings out of 94, suppose the caller could treat
all terms as optional. Keep the original result. Add one `hints` request
with exactly those words, the same detail, snapshot and window, omitting
`include_partial`. This assumption gives an opportunity estimate. A
caller with mandatory constraints cannot safely make it. Count the
first response separately from following every discovery cursor. A
listed fact has a source ID in a primary item or additional preview.
A full fact has one whole source reconstructed from primary fragments
at known offsets. Both measures count each task–fact pair once.

| Original searches | Extra reads | Extra bytes | Listed / 63 | Full / 63 | Tasks with all full / 28 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Reference, 46 | 0 | 0 | 20 | 20 | 7 |
| Reference, add first page | 34 | 272,489 | 36 | 32 | 12 |
| Reference, through last page | 567 | 3,273,628 | 40 | 40 | 16 |
| Discovery, 48 | 0 | 0 | 30 | 30 | 12 |
| Discovery, add first page | 27 | 210,673 | 38 | 38 | 16 |
| Discovery, through last page | 510 | 2,704,217 | 43 | 43 | 19 |

[Coverage by task](recall-followup-facts-2026-12-15.csv) and
[read costs](recall-followup-cost-2026-12-15.csv) include empty pages.
Bytes measure compact UTF-8 structured responses. The discovery arm
added 95 distinct IDs within tasks on first pages and 1,210 through
exhaustion. The extra 483 reads beyond the first pages put five more
facts in reach.

Twelve of the fourteen failed discovery attempts belong to this paired
subset. Before action they covered five of 19 facts. The first page of
a follow-up could raise that to 11, and exhausting every follow-up to 15.
The number of tasks with all required sources listed would move from
three to six to eight. Searching deeper cannot address failures where
the agent already had every listed source.

In the [comparison by task](recall-followup-comparison-2026-12-15.csv)
`hints` refers to `65cde6e6`, `literals1` to `c93e906a`, `whole1` to
`b005fb4d` and `guide2` to the guidance in `cf5e36fd`. The
`five`, `first` and `end` columns count listed facts after five
positions, the first response and the last page, respectively.

The [earlier replay](DOLPHINBENCH_DISCOVERY.md#offline-follow-up) using
`65cde6e6` found 42 instead of 38. The difference comes from four facts
on **one already successful task**. A single identifier could previously
admit a source using two word fragments even when the exact code was
absent. [Correcting that behavior](RECALL_LITERAL_EVIDENCE.md#earlier-searches-replayed)
removed the match. The failed subset retained the same coverage. This
is why a score alone cannot decide which behavior to ship.

### When a source was already visible

The [exposure rows](recall-source-exposure-2026-12-15.csv) include
every attempt with a checked action request, 28 reference and 30 discovery.
Only responses received before that request count. `first_positions`
counts distinct source IDs in order across all responses, `best_positions`
takes the earliest slot in any one response. The positions in each row
follow the fact order. Zero means absent. Content bytes include repeated
items and any supplementary previews.

In three failed discovery attempts, one linked observation covered all
required facts for that attempt. It first appeared at position 1, 2 or
23. All three failed a semantic check. Reviewing the recorded judgments
identified omitted numeric details, a missing system name, and a
first-person statement carried over without clear attribution. In the
last case the linked text did not establish the speaker's name. Finding a
name elsewhere does not establish that it belongs to that speaker.

This led to a change in [capture](../../skills/memory-capture/SKILL.md)
and [recall](../../skills/memory-recall/SKILL.md) guidance in `4e6bde51`. Preserve
who said what, the applicable scope, values, units and exceptions.
Record uncertainty when attribution is unclear. The closed trial
provided runtime tool descriptions and results. It did not supply these
skills. This analysis cannot measure their effect on an agent.

### Detail and reading cost

Repeat the optional follow-up with each public level of detail. The last
row adds `ids` reads for every incomplete first-page overview source, in
order, on the same snapshot with `detail: "full"`, through completion.
The [rows](recall-followup-detail-2026-12-15.csv) also include the
reference arm and the original detail mix. No label selects a source.

| Discovery arm | Extra reads | Extra bytes | Listed / 63 | Full / 63 | Tasks with all full / 28 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Brief | 27 | 31,111 | 36 | 30 | 12 |
| Standard | 27 | 147,617 | 38 | 37 | 15 |
| Full | 27 | 237,074 | 38 | 38 | 16 |
| Overview | 27 | 124,441 | 38 | 31 | 13 |
| Overview then open all incomplete IDs | 60 | 403,031 | 38 | 38 | 16 |

Standard supplied one fewer complete source than full and saved 37.7%
of response bytes. Overview made sense for comparing leads. Fetching
every incomplete source after that cost more than using full from the
start. The optimum depends on how many sources the agent actually needs.

### What does one extra read buy?

In a second replay, limit the caller to one additional page per task
for the main comparison. Start with the same 28 paired assignments,
94 text searches, 63 facts per arm and original responses before the
first checked action. The one-page options use `hints` and standard
detail. The full-request condition uses the original user text,
including action instructions, without any harness prefix.

An eligible search is an ordinary unbound opening on which the server
suggested trying optional clues. As above, follow that suggestion only
under the assumption that **all terms may be optional**. Reopen with
the recorded cutoffs and apply each follow-up to that snapshot and
window. Preserve earlier evidence even if it is absent from the reply.
No future action or fact label chooses a request. First freeze the
responses, then join the source links. Leave assignments without a
qualifying read in the denominator.

* **A** uses the agent's words at the first eligible search.
* **B** uses the full user request at that same opportunity.
* **C** uses the full request at the first successful text search,
  even if that search already used hints or found a strict match.
* **D** uses the agent's words at every eligible search.
* **E** takes both A and C, at most two additional reads per task.

| Arm and option | Reads | Extra bytes | New IDs | Listed / 63 | Full / 63 | All full / 28 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Reference, original | 0 | 0 | 0 | 20 | 20 | 7 |
| Reference, A | 18 | 99,025 | 75 | 29 | 28 | 10 |
| Reference, B | 18 | 60,973 | 45 | 27 | 25 | 8 |
| Reference, C | 22 | 77,325 | 61 | 27 | 25 | 8 |
| Reference, D | 34 | 180,432 | 125 | 32 | 31 | 11 |
| Reference, E | 40 | 176,350 | 118 | 30 | 28 | 10 |
| Discovery, original | 0 | 0 | 0 | 30 | 30 | 12 |
| Discovery, A | 21 | 110,268 | 78 | 38 | 37 | 15 |
| Discovery, B | 21 | 85,110 | 77 | 36 | 34 | 13 |
| Discovery, C | 26 | 101,935 | 89 | 36 | 34 | 13 |
| Discovery, D | 27 | 147,617 | 90 | 38 | 37 | 15 |
| Discovery, E | 47 | 212,203 | 129 | 38 | 37 | 15 |

The main comparison is A to B in the discovery arm. The full request
lost three facts across three tasks and gained none. In the 12 failed
tasks, complete sources would go from 5 of 19 to 10 with A or 8 with
B. All required sources would be complete on five or three tasks,
respectively. Repeating the follow-up at every eligible search helped
on reference searches. It added no complete facts over A on discovery
searches. This gives no reason to cap all real tasks at one extra read.

In a post hoc budget check, charge one additional actor response per
extra read, with all original responses retained. A would fit within
the eight-response limit in every discovery attempt in the subset.
D would exceed that limit in two attempts. In the reference arm A
would exceed it once, D three times. This checks only available space.
A real extra round might change later calls, costs and decisions.
No agent used these extra responses in the closed trial.

The [per-task rows](recall-followup-budget-2026-12-15.csv) count new IDs
once per task. `gain` and `loss` compare complete facts with A.
`first` gives the earliest position of any linked ID on each additional
page, separated by `|`. Zero indicates no linked ID, or no read when
`calls` is zero. No request exceeded the input budget. The replay checked
both clocks, the snapshot and the applied window through the public
interface. It also checked source IDs and offsets against the frozen
mappings. Option D reproduced every earlier standard row for size,
positions and coverage. This check uses the code at
`5ac81622` and the same three previously inspected histories. The
private response projection has SHA-256
`8e96b99685ea26673262d658f994d422e625fbb601d05a4baf55da58b0f58fa8`.

## Can two local models put better sources first?

Freeze the comparisons before scoring. Reuse the
[60 retrieval tasks](DOLPHINBENCH_DISCOVERY.md#fresh-retrieval-results),
each with one short and one verbatim query and the same history cutoff.
Keep all 138 required facts in each denominator. Search only within the
task's own history. There are 13,537 observations in total. Keep separate
IDs for repeated text. Neither labels, tool calls nor expected facts
enter model inputs or tie breaks.

| Method | Candidates and ordering |
| --- | --- |
| L | [Topical discovery](RECALL_COMPOSITE_TERMS.md#replay-of-previously-opened-searches) in original order, up to 64 sources |
| EL | Reorder L by E5 cosine similarity |
| E | E5 over the whole eligible history, keep 64 |
| F | Add reciprocal ranks from L and E with offset 60, absent contributes zero, keep 64 |
| U | First 16 of L then first 16 of E, deduplicate by ID |
| CL | Score all of L with the pair model |
| C8 | Score the first eight of L with the pair model, keep the rest in place |
| CU | Score U with the pair model |

Cosine ties retain corpus order for E and original order for EL. Fusion
breaks ties by L rank then E rank. Pair scores use stable descending
order. Rank refers to source position, independent of response size.
[Task rows](recall-semantic-history-2026-12-15.csv) list one-based ranks
for the first source per fact, in order, separated by `|`. Zero means no
listed source. Gains and losses compare the same facts to L at five.
Intervals show the middle 95% of 10,000 paired resamples of tasks within
each history, seed 20261215, in percentage points. They describe this
sample and have no correction for multiple comparisons.

| Short | First | First five | Gains / losses | Interval, pp | All in five / 60 | First twenty | All positions |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| L | 25 | 67 | — | — | 26 | 93 | 114 |
| EL | 18 | 45 | 7 / 29 | −28.6 to −4.0 | 18 | 82 | 114 |
| E | 18 | 45 | 7 / 29 | −28.7 to −3.6 | 19 | 74 | 90 |
| F | 25 | 59 | 9 / 17 | −16.5 to 4.5 | 24 | 93 | 114 |
| U | 25 | 68 | 1 / 0 | 0.0 to 2.4 | 27 | 97 | 97 |
| CL | 28 | 68 | 12 / 11 | −9.6 to 11.2 | 27 | 96 | 114 |
| C8 | 26 | 66 | 5 / 6 | −8.5 to 5.9 | 28 | 93 | 114 |
| CU | 27 | 68 | 12 / 11 | −9.6 to 11.2 | 28 | 93 | 97 |

| Verbatim | First | First five | Gains / losses | Interval, pp | All in five / 60 | First twenty | All positions |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| L | 42 | 64 | — | — | 23 | 84 | 90 |
| EL | 19 | 39 | 3 / 28 | −29.9 to −7.3 | 15 | 75 | 90 |
| E | 21 | 45 | 13 / 32 | −29.0 to 1.6 | 16 | 73 | 100 |
| F | 36 | 59 | 15 / 20 | −17.9 to 10.5 | 22 | 101 | 110 |
| U | 44 | 74 | 10 / 0 | 0.8 to 15.9 | 26 | 98 | 101 |
| CL | 5 | 19 | 5 / 50 | −47.6 to −16.5 | 10 | 65 | 90 |
| C8 | 10 | 60 | 8 / 12 | −14.0 to 6.7 | 24 | 84 | 90 |
| CU | 12 | 48 | 15 / 31 | −28.1 to 5.3 | 19 | 100 | 101 |

**U can only fill vacancies in the first five.** It preserved the L
prefix, using 300 slots instead of 293 on short queries and 300 instead
of 235 on verbatim queries. Thirteen empty verbatim searches now had
leads. Of the ten additional hits at five, eight came from one history.
Through exhaustion U lost 17 hits on short searches. F increased
verbatim coverage at twenty at the expense of the first five.

A separate [pre-action calculation](recall-followup-ranks-2026-12-15.csv)
used the earlier `65cde6e6` ordering on the 61 follow-ups. For each read
keep the first five IDs even if already seen. Combine these with the
original exposures. On discovery searches L, EL, E and F reached
42, 35, 35 and 37 facts out of 63. Using E to supplement L reached no
additional facts in that arm. One historical cutoff admitted only
3,854 of 5,128 observations. The excluded 1,274 never entered scoring.
This calculation uses a different binary and a fixed count of positions.
Its results do not replace the first-page measurements above.

### Model controls and cost

Use the CPU providers from v3.2.0 locally. Score the exact input text and
source body. Only candidate ordering used scores. The side experiment
does not add an observation embedding, index or fallback to `recall`.

* [Multilingual E5 small](https://huggingface.co/intfloat/multilingual-e5-small/tree/614241f622f53c4eeff9890bdc4f31cfecc418b3)
  used 384 components, query and passage prefixes, masked mean pooling
  and normalization. At the project's 384-token setting, 344 observations
  required overlapping 307-token chunks with 30 tokens of overlap.
  Average the chunk vectors and normalize again. No query required chunks.
* [Multilingual MiniLM pair scorer](https://huggingface.co/cross-encoder/mmarco-mMiniLMv2-L12-H384-v1/tree/1427fd652930e4ba29e8149678df786c240d8825)
  used 512 tokens and the raw logit. The tokenizer clipped 201 of 3,379
  short pairs and 277 of 3,008 verbatim pairs in L. Only one of the 50
  verbatim losses at five had a clipped original top source. Repeating
  the comparison after excluding every clipped pair on both sides gives
  67 to 67 short and 63 to 26 verbatim. Truncation alone does not
  explain the decline.

The [clipping analysis](recall-semantic-clipping-2026-12-15.csv)
compares ranks on the full and length-restricted sets. A missing original
source has no token count or clipping flag.

All inputs and outputs matched in order, number and dimensions, with
finite values. Check the same local weights independently using
PyTorch 2.15.0 and Transformers 5.27.0, including long inputs. Across
33 E5 vectors the maximum absolute component difference was below
0.0000002. Across 34 pair scores the largest absolute difference was
below 0.0000067. These are sample checks.

In this unoptimized ARM64 test build, the median query embedding took
28 ms short and 74 ms verbatim. Encoding 13,537 passages took about
52 minutes of summed provider time. Summing [measured serial pair costs](recall-semantic-cost-2026-12-15.csv)
per search, the median for C8 was 2.33 s short and 2.47 s verbatim.
For CL it was 17.64 s and 19.84 s. Those figures exclude loading the
model, storage and search. Local workload varied. They cannot predict
optimized server latency.

## Transfer to public question collections

The difference between finding supporting observations and matching a
question to a document matters. Repeat the same model and ordering
choices on three existing public collections. Keep the original question
order and every query, including searches for unavailable documents.
Use `hints` on the [identifier build](RECALL_LITERAL_BOUNDARIES.md#public-duplicate-search)
before the additional overlap check. Read every lexical cursor.
Score only the text available in each corpus. Count a question once if
any labeled document appears in the first five. In the rows for each
collection, zero denotes an absent label in the selected list. MRR@5
averages the reciprocal of the first matching rank, with zero outside
the first five. No task completions or official leaderboard scores
follow from these comparisons.

### English and Russian passages

Use the [mixed TyDi QA store](RECALL_TYDI_TRANSFER.md) with 1,207
passages. The [per-question rows](recall-semantic-tydi-2026-12-15.csv)
use `C16` for the same pair scorer applied to the first sixteen
lexical results. Each language contributes its own questions to the
pooled counts. Gains and losses compare the first five to L.

| Method | First | Five, English / 440 | Five, Russian / 812 | Five / 1,252 | Gains / losses | Twenty | MRR@5 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| L | 753 | 365 | 495 | 860 | — | 883 | 0.6399 |
| EL | 834 | 367 | 517 | 884 | 24 / 0 | 886 | 0.6847 |
| E | 1,095 | 437 | 777 | 1,214 | 358 / 4 | 1,236 | 0.9178 |
| F | 998 | 435 | 739 | 1,174 | 314 / 0 | 1,232 | 0.8563 |
| U | 937 | 428 | 712 | 1,140 | 280 / 0 | 1,231 | 0.8167 |
| C8 | 839 | 366 | 505 | 871 | 12 / 1 | 883 | 0.6826 |
| C16 | 843 | 367 | 509 | 876 | 17 / 1 | 883 | 0.6862 |

Repeat every lexical opening on its original snapshot restricted to
the day excluding the labeled source. No excluded passage appeared.
The column `other_day_first` counts primary results on that opening.
Another passage appeared on 247 English and 482 Russian questions.
Unrestricted nearest-neighbor search always offers some other lead in
this control because both days contain many passages. A lead only
indicates a candidate for inspection.

The [model card](https://huggingface.co/intfloat/multilingual-e5-small)
lists Mr. TyDi among the supervised data. This corpus has a related
task family. Training independence is unknown for these collections.

### Financial questions

Repeat on the [reduced FiQA store](RECALL_LITERAL_EVIDENCE.md#independent-transfer).
It retains 4,994 documents. The construction included all labeled
positives among the initial 5,000. The [648 rows](recall-semantic-fiqa-2026-12-15.csv)
use the count of eligible labeled documents before search. This experiment
used the previously inspected sample and the same reciprocal-rank offset.

| Method | First | Five / 648 | Gains / losses | Twenty | All positions | MRR@5 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| L | 246 | 358 | — | 445 | 480 | 0.4452 |
| EL | 287 | 395 | 73 / 36 | 463 | 480 | 0.5055 |
| E | 309 | 439 | 138 / 57 | 517 | 578 | 0.5530 |
| F | 332 | 461 | 125 / 22 | 544 | 588 | 0.5892 |

The lexical count increased by one since the earlier study, using the
later executable. Adding a second ranking method recovered many sources
for these questions. It still lost 22 lexical hits at five.

### Duplicate questions on Android

Use [all 699 Android questions](RECALL_COMPOSITE_TERMS.md#unseen-questions)
with the 22,996 accepted documents in the original order. Keep the two
rejected documents absent. Check all stored texts and every lexical
first-page ID sequence against the previous experiment before ranking.
The [rows](recall-semantic-android-2026-12-15.csv) include `mixed`, the
number of query tokens containing both an ASCII digit and a letter.
There are 59 queries with such tokens. The remaining 640 form the
other subgroup. Scores never use this split.

| Method | First | Five / 699 | Gains / losses | Twenty | All positions | MRR@5 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| L | 191 | 286 | — | 352 | 404 | 0.3265 |
| EL | 231 | 322 | 63 / 27 | 385 | 404 | 0.3789 |
| E | 239 | 336 | 103 / 53 | 411 | 484 | 0.3943 |
| F | 244 | 364 | 92 / 14 | 440 | 507 | 0.4134 |

| Query group | Method | First | Five | Gains / losses | MRR@5 |
| --- | --- | ---: | ---: | ---: | ---: |
| Mixed tokens, 59 | L | 17 | 26 | — | 0.3410 |
| | EL | 17 | 25 | 1 / 2 | 0.3395 |
| | E | 20 | 25 | 6 / 7 | 0.3686 |
| | F | 22 | 30 | 6 / 2 | 0.4184 |
| Other, 640 | L | 174 | 260 | — | 0.3252 |
| | EL | 214 | 297 | 62 / 25 | 0.3825 |
| | E | 219 | 311 | 97 / 46 | 0.3967 |
| | F | 222 | 334 | 86 / 12 | 0.4129 |

Fusion found 78 additional duplicates at five on balance. The other
640 queries account for 74 of these. In the small mixed group both
E5-only approaches lost one hit on balance, while fusion gained four.
Mixed tokens indicate spelling. They do not establish that a specific
identifier must be present in a correct answer.

## Implications for use

Fusion improved first-five coverage on all three public question
collections. It lost eight facts on short personal-history queries and
five on verbatim queries, on balance. A system that always returns
plausible text risks adding unrelated observations when a required
source is missing.
Adding candidates also has a cost in response bytes, reading time and
verification. Keep strict terms, visibility rules and historical cutoffs
intact. Test any future change on fresh histories, with source-absent
controls and a separate assessment of completed actions.

Source identifiers, excerpts, original histories and embeddings stay
out of the published rows. The model revisions and CPU providers pin this local
comparison. It does not install a new search provider in the server or
change the scoring rules of a participant. See the [excerpt study](RECALL_PASSAGE_VISIBILITY.md)
for a separate check on what the agent can read after selection.
