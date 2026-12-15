# Finding historical evidence with incomplete search terms

15 December 2026 · Local retrieval and paired agent study · Closed

The new server completed **16 of 30** tasks against **14 of 30** on the
same assignments. Four wins and two losses leave the effect on completion
uncertain. Before the first checked action, coverage improved from 20
to 30 of 63 facts on the 28 comparable pairs. A separate [60-task search
test](#fresh-retrieval-results) more than doubled top-five source coverage.
These studies have different tasks, searchers and endpoints.

Can the agent find a prior decision when the new request also names a
destination, amount, date or action that was absent from the source?
Keep exact constraints available. A related source is a lead. It cannot
confirm a missing condition, the identity of an unbound name or permission
to act.

## Comparisons

Use the three frozen histories and release from the
[closed trial](DOLPHINBENCH_RECALL_TRIAL.md). Work on private clones.
The reference executable is `092aa025`, SHA-256
`a399b2e57a07c0bb0d397f9b7edc85d303b43150011df403e6a93cc26c9ae8e3`.
Production code, tool descriptions and participant instructions must
remain independent of the dataset. Leave the evaluator, applications,
prompts, histories, stored grades and model budgets unchanged.

* **Development.** The 29 mutually graded pairs and their 114 successful
  query openings are known. Compare original and discovery searches
  using identical text and recorded clocks. Use overview in both arms
  to give each source one position. Report the two sets of agent queries
  separately. A task–fact pair uses its best rank across the issued calls.
  Keep the original calls with their actual details as a compatibility
  check. No replay changes a grade or measures agent adoption.
* **Fresh retrieval.** Exclude the 115 tasks in the cumulative schedule
  with SHA-256
  `eb1850629717e56cdca3fb67dede1d2bf50b220b3adcdb654a6133d1d5624184`.
  Within each history sort remaining tasks by the SHA-256 key used by
  [study.py](../../crates/eval-harness/participants/dolphinbench/study.py).
  Take the **last** 20 per history. Reserve the beginning of each list
  for independent agent comparisons. Freeze the executable before reading
  these 60 prompts. Write one compact subject-led keyword query from
  each initial request alone, following the reference tool's guidance.
  Use the original language, aim for three to six distinctive words and
  preserve relevant identifiers. Omit delivery instructions and proposed
  new values. Freeze all queries before issuing any or inspecting sources
  or target links for these tasks. Reuse identical words, reference date,
  overview detail and one search in each arm. Also compare the raw request
  without the harness prefix as a sensitivity check. The compact query
  comparison is primary. Histories and possibly sources overlap development.
* **Controls.** Check exact numbers, near-colliding identifiers, unrelated
  subjects, negation, absent evidence, duplicate terms, names, dependency
  visibility, withdrawals, cutoffs and continuation. Record regressions.
  A hard constraint failure blocks promotion. Never score a suggested
  alternative as a verified answer.

## Measures

Use one listed source per required task–fact pair as the minimum evidence
of reachability. Join the reference links only after saving the ranked
results. A single source can support multiple facts. The primary measure
is the fraction of these pairs with a listed source among the first five
distinct IDs. Report ranks one and twenty, tasks with a source for every
fact, gains and losses, empty returns and the fraction of returned top-five
positions occupied by listed sources. Other sources may also be useful.
Include unavailable targets, errors and missing reads in denominators
and report them separately. Count only actually delivered IDs and follow
continuations to depth twenty. Record first-page payload and latency.
Summarize uncertainty for the primary difference with a paired task
bootstrap within each of the three histories, 10,000 draws, seed 20261215.
The interval is conditional on these histories.

Report achieved task outcomes only from independently scheduled agent
runs with a common judge and matched resource limits. A twofold change
in a retrieval measure cannot establish a twofold change in completed
actions. The previous candidate completed 18 of 30 assignments. On that
sample even perfect completion would be 1.67 times the observed rate.

## Transfer beyond histories

Use the [mixed TyDi QA store](RECALL_TYDI_TRANSFER.md) as a secondary
retrieval check. This fixture has been used in prior research. Keep all
1,252 English and Russian questions, with identical question text,
reference date and overview detail. Alternate arm order. Compare the
first five distinct IDs on the first page with the source passage. Then
repeat each search on its snapshot with an observation window that
excludes that passage. Count scope violations and the frequency of
nonempty alternatives separately. Other documents may discuss the topic.
The benchmark supplies no labels for their usefulness. Never treat a lead
as confirmation. Report errors and latency. This is a source retrieval
check without answer generation.

## Independent agent comparison

The new authorization covers 600 GPT-6 Luna responses in total. Apply the
[local server comparison protocol](DOLPHINBENCH_LOCAL.md) with
`--contrast server --per-persona 10 --turn-limit 8 --max-responses 600`.
Use the **first** ten remaining keys per history after the 115 exclusions
above. Verify that none of the 30 pairs overlaps the 60 fresh retrieval
tasks. Use the same frozen reference and candidate for both comparisons.
The actor chooses how to search. There are no extra instructions, forced
calls or private inputs to either server. Keep identical application state,
tools, checks, dates, native participant and isolated Codex CLI
0.179.0-alpha.3 (SHA-256
`c8eba1e4adf1d85cbce1284669bc4b21f06391d6a0ae9d041c6e3d8c0391d310`).
Alternate the starting arm within each history. Give each attempt an
independent workspace, read-only history copy and conversation.

Charge up to 480 responses for the 60 actor attempts, reserving the full
allowance on interruption. Only the remaining balance can go to the
tool-free Luna judge. Reuse an identical judge request by digest. No Azure
or external submission. Keep all assigned tasks, including ungraded ones.
Do not replace, retry or extend attempts.

The primary agent outcome is confirmed all-check passes out of 30 per
arm. Report missing grades separately, the three history totals, paired
gains and losses, and a two-sided exact binomial test on discordant graded
pairs. Compare source exposure before checked actions, retrieval costs and
use of the new option as secondary diagnostics. A preview is not a full
read. Never attribute a task outcome to one retrieval choice from these
observational diagnostics alone.

## Frozen executables

The candidate is `ecaf6bc0` with SHA-256
`4f0296369705e319e18023611416246f34b86181018cae5ab8e74f7d416ee66a`.
Both programs are default-profile locked debug builds. The participant
tree is unchanged since `d00466c5`. Verify executable hashes, the previous
schedule, store inventories and disjoint task sets before joining outcomes.
Use new private directories for this study. Keep the archived binaries
and traces unchanged.

The private, numbered prompt list (only the initial requests, interleaved by
history in ascending key order within the last 20) has SHA-256
`8b878967247110a0ca020719111863e5b673b0f665eaa38cefdeb23395ee56bb`.
The 60 manually written search strings in the same order, UTF-8 with one
LF per line, have SHA-256
`604aac4ab6ce7d6b5da7674d4a12a891538e737a20691f10f629ce566750f94c`.
Both were locked before running either search on those requests. All
90 assignments are distinct and excluded from subsequent fresh sets.

## What changed in recall

The [implementation](../../crates/memory-mcp/src/memory/episode_store/observations/hints.rs)
keeps explicit requirements in `query` and accepts optional `hints` for
discovery. A leading resolved name stays binding. Topical search needs
two distinct overlapping analyzed words, or one additional word with a
required search or resolved subject. Quoted and negated clues can keep
the stricter match. See the [caller guide](../../skills/memory-recall/SKILL.md).

The design draws on [lexical evidence retrieval](https://arxiv.org/abs/2611.33124)
and [time-aware search](https://arxiv.org/abs/2410.10813). The scorer
uses the positive IDF formula from
[Lucene BM25](https://lucene.apache.org/core/9_12_1/core/org/apache/lucene/search/similarities/BM25Similarity.html)
within at most 512 visible candidates. It rewards adjacent words and
can credit a matching observation period or whole numeric tokens. A
time cue does not date the underlying event. Direct evidence precedes
derived records. No model or corpus-specific dictionary participates.
All discovery results are explicitly partial, even an exact overlap.

## Recorded requests and controls

Both programs returned the same primary and supplementary items, ordering,
offsets, limitations and cursor presence on 114 original openings (110 full,
two standard and two overview). Opaque token values and guidance were
excluded. All 192 strict control probes passed on each executable. All 106
additional probes of the candidate passed. They covered exact constraints,
nearby codes, unit boundaries, absence, scope and invalid combinations.
The embedded recall guide and temporal reference matched the files on disk.

The [development table](dolphinbench-discovery-development-2026-12-15.csv)
keeps the two historical query sets separate. Each uses the same 29 tasks
and 61 task–fact pairs, with one best rank per fact over a task's openings.
The mode is applied to the original text at overview detail in both arms.

| Queries issued by | Mode | First | Top 5 | Top 20 | All facts top 5 | All facts top 20 | Listed positions in top 5 |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Earlier baseline, 53 calls | query | 6 | 19 | 31 | 6 | 9 | 13/163 |
| Earlier baseline, 53 calls | hints | 16 | 38 | 47 | 14 | 18 | 31/262 |
| Earlier candidate, 61 calls | query | 8 | 22 | 32 | 9 | 11 | 15/152 |
| Earlier candidate, 61 calls | hints | 20 | 39 | 49 | 16 | 22 | 38/300 |

Top five gained 20 and lost one with the first set, gained 17 and lost
none with the second. Among the second set's previously failed tasks the
count rose from 1 to 10 of 22 facts. These queries guided development.
No new completion credit follows from these changes.

The rows also retain exploratory builds in order. Broad matching alone
(`plain`) reached 24 and 30 facts in the top five. Alternative weighting
(`idf`, `weighted`) changed the tradeoff between first rank and top five.
Adding time and then whole-value evidence (`dated`, `value`) brought the
counts to 32 and 34. Batched identity resolution (`bulk`) preserved all
114 ordered top-20 lists and reduced median time from 676 to 348 ms.
Adjacency (`adjacent`) gained depth but lost one first position on the
second set. Its top-20 lists match the frozen candidate (`trial`).
These successive versions do not isolate independent causal effects.

Across all 114 calls, empty first pages fell from 37 to zero. Median
first-page time grew from 86 to 382 ms (p95 383 to 777), and median
compact UTF-8 JSON size grew from 2,246 to 4,972 bytes. Local timings
include concurrent tests. They describe costs on this machine.

## Fresh retrieval results

The primary comparison found a listed source among the first five for
**67 of 138 facts (48.6%)**, up from **30 (21.7%)**. That is 2.23 times
the reference coverage, or +26.8 percentage points. The stratified 95%
percentile bootstrap interval was +11.5 to +41.7 points. The unit sampled
was a task with all its facts in both arms. Every fact had a stored source.
All 240 openings completed, and each returned excerpt matched its original
text at the reported offset.

| Short request | Facts | First, query → hints | Top 5 | Top 20 | Gained / lost at 5 | All facts top 5, tasks |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Alex | 48 | 4 → 13 | 6 → 22 | 8 → 33 | 18 / 2 | 2 → 7 |
| Morgan | 34 | 1 → 4 | 2 → 12 | 7 → 16 | 10 / 0 | 2 → 6 |
| Riley | 56 | 5 → 8 | 22 → 33 | 33 → 44 | 15 / 4 | 9 → 13 |
| Total | 138 | 10 → 25 | 30 → 67 | 48 → 93 | 43 / 6 | 13 → 26 |

For 14 additional tasks all facts had a source within five. One task
lost that property. Extending the search to twenty brought the number
of covered tasks from 19 to 36 of 60. The additional results cost time
and reading. Only 32 of 293 top-five positions contained a listed source
with hints, compared with 16 of 185 in reference searches. Multiple
facts can point to the same position. An unlisted source may still help.

| Request | Mode | Empty | First | Top 5 | Top 20 | All facts top 5 / 20 | Pages | Median / p95 ms | Median bytes |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Short | query | 15 | 10 | 30 | 48 | 13 / 19 | 60 | 101 / 241 | 2,720 |
| Short | hints | 0 | 25 | 67 | 93 | 26 / 36 | 174 | 326 / 624 | 4,940 |
| Full initial request | query | 58 | 0 | 0 | 0 | 0 / 0 | 60 | 44 / 73 | 519 |
| Full initial request | hints | 13 | 40 | 65 | 82 | 23 / 31 | 154 | 709 / 1,404 | 4,949 |

The sensitivity check illustrates why forwarding an entire action request
can fail under literal constraints. The full request includes instructions
and proposed changes the source may never mention. With hints, 30 of 235
top-five positions contained a listed source against 0 of 5 with query.
This result does not justify a general recommendation to send longer
requests. Search time more than doubled relative to the compact hints.

In the [row data](dolphinbench-discovery-retrieval-2026-12-15.csv)
and development table, `ranks` lists one rank per required fact in release
order. Zero denotes no listed ID seen through position twenty. Page counts
cover the traversal, bytes and timings cover the opening only. A task is
fully covered at depth k if each rank is between 1 and k. The SHA-256 of
the private ranked results saved before joining target links was
`a911f7a5895291f24981d8c4724a77d64bc1fa074d76ffd33fe33c6f0e4b9cea`.

The two sets of 60 and 30 tasks are disjoint by ID from one another and
the 115 earlier scheduled tasks. Historical documents, entities and facts
can recur across sets. Both the parallel local tests and use of an author
to write short search strings limit generalization. The separate actor
trial evaluates the agent's own choice of tools and words.

### Beyond position twenty

A [follow-up](dolphinbench-discovery-depth-2026-12-15.csv) followed all
continuations on the same 120 discovery requests. Ordered IDs through
position 20 matched the saved lists exactly. The table accounts for
all 138 facts on short requests.

| First linked source | Facts | Interpretation |
| --- | ---: | --- |
| 1–5 | 67 | Visible early |
| 6–20 | 26 | Ranking or additional scanning could help |
| 21–64 | 21 | A cursor can reach these sources, at substantial cost |
| Absent, at least two words overlap | 8 | All eight are in searches that reached the selection limit |
| Absent, one word overlaps | 10 | Below the two-word discovery threshold for an unbound topic |
| Absent, no overlap | 6 | Pure lexical overlap cannot retrieve these sources with these words |

Overlap is the maximum number of distinct analyzed query words shared
with any listed source for a fact. The count uses the actual database
analyzer, after normalizing and filtering the query. `two_or_more` counts
all stored texts with at least two such words. Neither number replays
every eligibility rule. `query20` ends at twenty, `hints` at exhaustion.
In particular, the raw request may contain quoted or negated conditions.

For short requests, all 430 pages together reached 114 facts and at least one
source per fact for 47 tasks. The 389 pages of the longer requests
reached 95 facts and covered 37 tasks this way. In each set 47 of 60
searches reported a selection limit. The six losses at five were
concentrated in three short requests. Their linked sources fell from
positions 4 to 19 (three facts), 1 to 42 (two), and 1 to 6 (one).
Common words and a high count of matched terms alone give no guarantee
of a high rank. This is post hoc analysis on the same inputs.

### Cost of reading the remaining evidence

The frozen agent builds predate this change. Commit `65cde6e6` batches
public source identities and validated episode keys. Claim-specific
projection remains separate. Current permissions, dependency visibility,
withdrawals and cursor membership are still checked. In a controlled
storage test eight distinct raw sources, one unknown and one duplicate
required 17 adapter calls before and two after. A single ID required two.

Compare default debug build SHA-256
`87a8f906716a0b4e1ed66a6eb220570b94900b67148f1b2ce1fef7c8194fb39d`
against the frozen discovery build on the three stores. All 102 paired
requests (203 pages per arm) matched field by field, comparing presence
for opaque tokens. Read back the source text at its reported offset.
See the [cost rows](recall-addressed-cost-2026-12-15.csv), with arm 0
for the frozen executable and arm 1 for the later batch implementation.

| Read | Pairs | Median before, ms | Median after, ms |
| --- | ---: | ---: | ---: |
| 1 ID | 12 | 13.7 | 14.6 |
| 8 IDs | 12 | 101.8 | 26.6 |
| 32 IDs | 12 | 417.1 | 71.2 |
| 64 IDs | 12 | 794.8 | 119.7 |
| Mixed IDs, observation window | 12 | 728.4 | 76.2 |
| Mixed IDs, recording window | 12 | 899.4 | 213.4 |
| Mixed IDs, event window | 12 | 695.7 | 19.0 |
| Short hints, all pages | 18 | 5,650.9 | 1,304.7 |
| Same searches, opening alone | 18 | 307.0 | 312.7 |

Use overview, the history anchor and `known_at=2026-12-15T15:52:30Z`.
Within each history order accepted entries by the SHA-256 of their session
ID. Use the first four disjoint groups of 64, taking prefixes of each.
Mixed groups take the first 61 plus one unknown, one invalid and a repeat
of the first. Apply each window from 2025-01-01 UTC. Exhaust the first six
short searches per history. Alternate starting arm by history and group or
query number. The speedup comes from reduced repeated reads on subsequent
pages. Nothing here measures a change in grades.

## Agent results

The preregistered measure went from 46.7% to 53.3%, a gain of 6.7
percentage points or 1.14×. Only six assignments changed outcome. Under
the equal-odds null, twice the probability of at most two successes in
six fair trials is **0.6875**. This sample gives no reliable evidence
of a difference in overall completion. One trial per arm also leaves
model and judge variability unresolved. Replaying a receipt checks
reproducibility of the computation, not independent judge agreement.

| History | Reference | Discovery | Both passed | Discovery only | Reference only | Neither |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Alex | 6/10 | 6/10 | 4 | 2 | 2 | 2 |
| Morgan | 2/10 | 3/10 | 2 | 1 | 0 | 7 |
| Riley | 6/10 | 7/10 | 6 | 1 | 0 | 3 |
| Total | 14/30 | 16/30 | 12 | 4 | 2 | 12 |

All 60 attempts executed once and received a grade. Each history had
five pairs starting with each arm. GPT-6 Luna consumed 137 reference
and 140 discovery responses plus 54 distinct tool-free judge responses.
The authorization closed at **331/600**, with no reservations, retries,
replacements, or ungraded cases. There is no USD measurement. This is
a local comparison with no Azure judge or leaderboard submission.

### Evidence and actions

The first request for a checked action can share a model response with a
read. Such a read is too late to inform that request. Both arms requested
an action in 28 assignments with 63 required facts. Condition the early
comparison on those pairs. Keep all 30 for completion and total exposure.
All 67 facts had at least one source in the frozen histories. Full read
means the union of primary fragments covered one entire listed document.
It does not establish that the agent understood or used its content.

| Measure | Reference | Discovery |
| --- | ---: | ---: |
| Attempts requesting a checked action | 28/30 | 30/30 |
| Any recall result received before such a request | 22/30 | 28/30 |
| Searches before the request, matched subset | 46 | 48 |
| Facts with a full source before the request, matched subset | 20/63 | 30/63 |
| All facts with a full source before the request, matched subset | 7/28 | 12/28 |
| Facts with a full source at any point | 30/67 | 40/67 |
| Assignments with a full source for every fact at any point | 10/30 | 15/30 |
| Passed checks | 42/90 | 49/90 |
| Passed checked actions | 20/37 | 22/37 |
| Missing call / direct failure / semantic failure | 4 / 1 / 12 | 2 / 1 / 12 |

On these assignments, accepting primary fragments or additional
previews would add zero covered facts. Ten of the 14 discovery failures
had no listed source before the action, one had some, and three had
a full read for every fact. Two of the four wins gained full pre-action
coverage. The other two wins had no prior listed hit in either arm.
Both losses had unchanged pre-action coverage, one complete and one
empty. Source visibility alone cannot explain the outcome changes.

### Cost and use of discovery

| Measure | Reference | Discovery |
| --- | ---: | ---: |
| Recall calls / failed / successful empty | 62 / 3 / 16 | 64 / 0 / 13 |
| Successful text searches / of which with hints | 57 / 0 | 63 / 16 |
| Searches containing digits / of which empty | 29 / 12 | 34 / 11 |
| Overview / ID / cursor reads, successful | 7 / 1 / 1 | 1 / 0 / 1 |
| Pages with a cursor / unfollowed | 12 / 11 | 27 / 26 |
| Pages reporting selection limit | 3 | 16 |
| Returned bytes on successful reads | 391,217 | 384,172 |
| Actor input tokens / of which cached | 431,100 / 264,063 | 460,522 / 294,584 |
| Actor output tokens | 10,192 | 9,961 |

The agent used `hints` on 11 of 30 assignments, including nine before
requesting a checked action. All 16 calls used hints alone. Seven
returned a listed source and none returned an empty page. The agent
chose which searches to make. These observations cannot isolate a
causal effect of choosing hints. They do show why the forced-mode
comparison on 60 other assignments cannot predict task completion.

### Reproduction

The original schedule, attempt file and grade file have SHA-256 digests
`ae1d8059cdfdea0d86457ab9599b95286d2728297f1b688f2633cebdfde89d7f`,
`8ebe265d3ced70d05083d7935922a394b087dfba41a97d5e8dc2c6817c5fd2db`
and `685d8b6eca04109e189e3466b3de3e221e36bb20c8655b4d830cb148fbf86284`.
The original participant and native CLI reproduced all receipt-backed
grades offline. The [local guide](DOLPHINBENCH_LOCAL.md#discovery-comparison)
covers verification and future exclusions. The two sets of searches,
the grading runs and the frozen histories stay private.

The [60 attempt rows](dolphinbench-discovery-attempts-2026-12-15.csv)
combine offline report columns with trace counts. The
[126 call rows](dolphinbench-discovery-calls-2026-12-15.csv) use the
recall ordinal within the attempt. `prior` denotes receipt before the
first checked request and stays blank without one. `this_*` counts facts
on the call, `through_*` accumulates them. `seen` uses primary items,
`complete` requires gap-free primary coverage and `including_previews`
also accepts verified supplementary snippets. Bytes use compact UTF-8
JSON of successful structured results. The post-grade reporting update
counts the 16 hints-only openings that the original query counter missed.
No change to the participant or its reporting code entered the paid run.

### Offline follow-up

The [source coverage study](RECALL_SOURCE_COVERAGE.md) also tests which
terms to require and how alternative orderings affect the first five.
The [search reliability study](RECALL_SEARCH_RELIABILITY.md) measures
the cost of these searches and failures on long sources.

The [replay rows](dolphinbench-discovery-replay-2026-12-15.csv) separate
the cost of reading further from the effect of changing the search.
Reopen all successful text searches at their original two clocks with
the same detail and window. Never reuse an opaque token across servers.
Both frozen builds reproduced every primary item, additional preview,
window and cursor presence at the opening. The faster cursor build
`65cde6e6` preserved all first-page primary ID sequences.

| Searches from | Openings | Pages through exhaustion | Extra expansion pages | First page | All pages | With expansion |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Reference | 57 | 332 | 316 | 30/67 | 32/67 | 33/67 |
| Discovery | 63 | 367 | 230 | 40/67 | 41/67 | 43/67 |

These are task–fact pairs with a primary source ID, counted once across
the attempt. Follow every cursor, then also exhaust eligible nonempty
ordinary searches with `include_partial: true`, checking that their
original sequences remain prefixes. Reading 304 further pages from the
63 discovery openings exposed just one additional fact before expansion.

For a separate diagnostic keep the 28 pairs with a checked request in
both arms. Use only search results received before that request. Count a
first-page primary item or verified secondary preview, regardless of how
much of the source was read. Keep calls fixed even when a different
result would have changed the next action. Use `65cde6e6` with exactly
the same text as `hints` and omit `include_partial`. No original
search combined both fields.

| Searches from | Issued | Original | Replace all | Gains / losses | Add on empty | Add on empty or partial only | Additional calls / bytes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Reference | 46 | 20/63 | 32/63 | 17 / 5 | 25/63 | 36/63 | 34 / 282,597 |
| Discovery | 48 | 30/63 | 39/63 | 13 / 4 | 37/63 | 42/63 | 27 / 225,456 |

The final two columns keep original results and simulate a separate
first page for each ordinary search with no strict item. They would put
at least one source for every fact in reach on 14 and 17 of the 28 tasks,
respectively. Restricting those extra searches to their first three
distinct IDs gives 34 and 38 facts. The engine cannot tell whether an
omitted value is optional. Replacing the whole query can silently lose a
constraint. Keep required terms binding and let the caller decide which
additional clues to explore. These are exploratory costs and coverage
estimates. They do not measure verified answers or change the grades.

In the CSV, `early_*` applies the request cutoff and stays blank without
one. Filter `both_requested` for the table above. `more_calls` counts
follow-ups, `after_empty` the empty subset, `*_union` and `*_empty`
include originals, and `*_bytes` counts compact structured UTF-8 bytes
for all follow-ups. `hints` means replacement on `65cde6e6`.
`literal` means replacement on the [subsequent build](RECALL_LITERAL_EVIDENCE.md).
`as_requested` applies that build to the original search modes instead.
Gains and losses are relative to the issued searches.

## Transfer results

Both programs read back all 1,207 documents exactly. On 1,252 English and
Russian questions the source reached the top five 499 additional times
with zero losses. The paired [rows](recall-discovery-tydi-2026-12-15.csv)
use the existing question hash order. A blank rank means absent from the
page. All 5,008 ordinary and windowed calls completed without errors.

| Language | Mode | First | Top 5 | Empty | Nonempty when source excluded |
| --- | --- | ---: | ---: | ---: | ---: |
| English, 440 | query | 165 | 177 | 238 | 46 |
| English, 440 | hints | 326 | 364 | 48 | 247 |
| Russian, 812 | query | 180 | 184 | 570 | 72 |
| Russian, 812 | hints | 426 | 496 | 181 | 482 |
| Both, 1,252 | query | 345 | 361 | 808 | 118 |
| Both, 1,252 | hints | 752 | 860 | 229 | 729 |

No window returned an excluded document. With the source excluded, 58.2%
of discovery calls offered alternatives compared with 9.4% of reference
calls. This is a material increase in verification work. Their relevance
is unknown. Neither an empty response nor a partial hit resolves the
original question. Median first-page times were 53 and 69 ms (p95 97 and
147). Median payload was 519 and 2,539 bytes, respectively.
