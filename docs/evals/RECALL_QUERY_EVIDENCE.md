# Where does a source disappear between a request and a search?

15 December 2026 · Offline follow-up to the [closed paired trial](DOLPHINBENCH_RECALL_TRIAL.md)

## Diagnostic protocol

The original grades, failed tasks and first-page results are known.
Fix the following analysis before running it. It is exploratory and has
no effect on the task grades. The stored histories, prompts and judges
stay closed. No model is called.

Use the 29 mutually graded pairs, 61 required task–fact pairs per arm,
and 53 baseline and 61 candidate query openings. Keep tasks without a
valid query in the denominator. The reference links and outcomes enter
only after scoring. Restrict source text to the accepted history of that
person at the effective valid time. Use the same frozen transaction view.
Exclude action arguments, application responses, grader data, expected
actions and hidden state from the search inputs.

Compare these fixed inputs.

* **Issued** uses each successful search as the agent sent it.
* **Request** uses the initial user message once, without the harness date
  prefix. This measures the signal available before any tool call.
* **Together** uses the union of query terms and request terms for each
  issued search. This tests whether extra context helps or dilutes a
  specific search. It does not give the server access to the conversation.

Use the native analyzer on query text and observation content. Compare
the number of distinct query terms appearing together in a listed source,
whether the first term occurs and whether all numeric tokens occur.
Report missing source links separately from lack of lexical overlap.
Use whole observations and the same BM25 settings as the
[earlier diagnostic](DOLPHINBENCH_RETRIEVAL.md#offline-search-experiments),
with k1 = 1.2, b = 0.75, unique query terms and positive IDF. Order ties by
original session order. Exclude zero scores. Compute positions 1, 5 and 20
and complete tasks at five. For several calls, count the best rank per
task–fact pair, then report that union. Keep the candidate's eleven paired
failures as a separate diagnostic stratum.

As a sensitivity check on the issued searches, also require the first
analyzed term and every numeric token before ranking. Compare to the
original recorded top five and report both gains and losses. An unrestricted
ranker is free to violate the subject, scope and negation. A listed source
is evidence of reachability and may not answer a particular query. Do not
promote a ranking change from these data alone. It would also need
independent controls for wrong subjects, absent evidence and incorrect
numbers, plus a separate test of agent behavior.

## Results

The [positions table](recall-query-evidence-2026-12-15.csv) contains one
row per required fact per graded arm. **Recorded** counts primary items on
the first page of each successful query, as seen by the agent. All other
rows below are offline estimates. The ranker can see the entire eligible
observation collection. It has no production page or candidate budget.

| Arm and input | First | Top 5 | Top 20 | All facts in top 5, tasks | Gained / lost at 5 |
|---|---:|---:|---:|---:|---:|
| Baseline recorded | 7 | 19 | 28 | 6 | — |
| Issued | 18 | 37 | 48 | 12 | 18 / 0 |
| Issued with first term and numbers | 16 | 28 | 40 | 8 | 10 / 1 |
| Request | 11 | 24 | 36 | 9 | 12 / 7 |
| Together | 11 | 24 | 40 | 9 | 12 / 7 |
| Candidate recorded | 8 | 22 | 32 | 9 | — |
| Issued | 26 | 38 | 47 | 16 | 16 / 0 |
| Issued with first term and numbers | 21 | 28 | 37 | 11 | 6 / 0 |
| Request | 11 | 24 | 36 | 9 | 5 / 3 |
| Together | 11 | 25 | 39 | 9 | 5 / 2 |

Each arm has 61 required facts across 29 tasks. One baseline task with one
fact had no successful search. All other facts had a listed source within
at least one eligible search view. One of the 114 searches used an earlier
cutoff that excluded 4,713 observations. The two analyzer versions produced
identical tokens for all 13,537 observations, 114 queries and 29 requests
in this analysis. The difference between recorded and rescored positions
cannot be attributed to Russian stemming.

### Eleven matched candidate failures

The recorded queries shared at least two distinct alphabetic terms with a
single eligible source for 21 of 22 facts. Only one fact had a source
containing all tokens of a query. Sixteen had the leading term somewhere,
15 had all numeric tokens and 12 satisfied both in one source for one
query. The first term is a rough proxy for the subject. A query without
numbers satisfies the numeric test automatically. Native analyzer tokens
can lose signs, units and the distinction between a code and its digits.

| Input or required terms | First | Top 5 | Top 20 | Complete tasks at 5 | Gained / lost at 5 |
|---|---:|---:|---:|---:|---:|
| Recorded | 0 | 1 | 3 | 0 | — |
| Issued | 6 | 8 | 14 | 3 | 7 / 0 |
| Issued with first term and numbers | 1 | 1 | 5 | 0 | 0 / 0 |
| Request | 2 | 4 | 9 | 1 | 4 / 1 |
| Together | 2 | 5 | 9 | 1 | 4 / 0 |
| Only first term required, post hoc | 6 | 6 | 11 | 2 | 5 / 0 |
| Only numbers required, post hoc | 1 | 2 | 7 | 0 | 1 / 0 |

Of the seven extra top-five facts under unrestricted scoring, four had
a matching first term but lacked the numbers, one had the numbers but
lacked the first term, and one lacked both. Only one could meet both
conditions on any issued query. A higher score cannot make the other six
eligible under those conditions. The recorded first pages across *all*
positions covered three facts. The top-five counts use a narrower measure.

This rules out a simple interpretation of the apparent ranking gain.
An earlier decision can predate today's proposed quantity. A historical
note about a different asset can also contain similar language. The
offline comparison cannot tell the two cases apart. Keep exact identifiers,
signs and amounts binding whenever the user requires them. Separately test
whether an agent can distinguish a new value from a historical constraint
before constructing the query. No such decision was made by the ranker.

### Reproduction and checks

Use the [trial](DOLPHINBENCH_RECALL_TRIAL.md) manifests and the protocol
above. Index each history separately. For a term with document frequency
`df` among `N` eligible sources use `ln((N + 1) / (df + 0.5))`. Count
term occurrences in the document including repeated tokens. Include
punctuation produced by the native analyzer. An independent pass using
per-document counts and compensated summation replicated every reported
rank. The recorded positions also reproduce per-task first, top-five
and page totals in the [replay table](dolphinbench-trial-replay-2026-12-15.csv).

In the positions table, `ordinal` is the one-based fact position within the
task. Empty rank fields mean no hit, including searches never issued.
`guarded` requires the first and all numeric tokens. `first_only` and
`numeric_only` are the two additional post hoc filters. The overlap fields
report a maximum over eligible source and query combinations. `words`
counts distinct terms containing a letter. `full` requires all query tokens.
`two_numbers` requires two distinct alphabetic terms and any numeric
constraints. `two_lead_numbers` also requires the first term. Boolean
columns test whether any one combination satisfies the entire condition.
No prompts, source text, identifiers of stored records or hidden state
appear in the table.

## What did exact numbers rule out?

This follow-up uses the [114 query openings](recall-query-literals-2026-12-15.csv)
as the denominator. The previous section counted distinct facts. Here a
single task can account for several queries. The analysis is post hoc.

| Queries | Count | Empty | Empty with digits | All literals in request | All together in history | Together in a linked source |
|---|---:|---:|---:|---:|---:|---:|
| Baseline | 53 | 15 | 14 | 14 | 9 | 1 |
| Candidate | 61 | 22 | 21 | 19 | 13 | 1 |
| Baseline failed tasks | 18 | 7 | 6 | 6 | 5 | 0 |
| Candidate failed tasks | 25 | 13 | 13 | 11 | 9 | 0 |

The last three columns each restrict the **empty searches with digits**.
Match distinct whitespace-delimited tokens containing an ASCII digit.
Keep signs, attached units, codes and internal punctuation. Ignore case and
surrounding punctuation following the [observation search rules](../../crates/memory-mcp/src/memory/episode_store/observations/query.rs).
Use the original user message without the harness date prefix. For each
query, test the literals against one eligible source at a time. Exclude
any observations after its effective cutoff. No query had a bound identity
or a window. A source qualifies as linked if the task lists it for any
required fact.

On copies of the stores, replay just the literal tokens as an explicit
query with both original clocks. The real MCP agreed with the independent
scan on all 59 digit-bearing queries. In 46 cases a source contained all
literals, and in 13 cases none did. This check measures existence in the
entire eligible history. The linked-source column uses the exhaustive scan
to avoid a page limit.

Among the 13 empty searches on candidate failures, three contained a
literal absent from the history and one combined values found only apart.
The other nine had some source with those values. None had one of the
listed sources with all of them. The agent may have been checking a
perfectly reasonable detail. The link set cannot establish intent or
prove that a different query would have changed the grade.

The table gives the count of distinct literals, how many occur in the
request (`in_user`), and how many appear nowhere in the eligible history
(`missing_history`). `joint` and `in_refs` indicate at least one source
with all literals in the history and in the linked subset respectively.
For a query without digits the literal condition is vacuous.

### Product change and verification

The MCP description, query help, empty-search guidance and embedded guides
now distinguish checking a proposed value from looking up a prior rule.
The caller decides which values are required. No number is removed from a
submitted search. In the [wire test](../../crates/memory-mcp/tests/agent_contract.rs),
a new value has no match for the requested equipment and date range. An
explicit follow-up using the equipment code and the same snapshot and
window returns the earlier rule. The similar code and a later revision
remain excluded.

Replay all 119 successful openings, including the five from the unpaired
task, before and after the guidance change. Check the original clocks and
every structured field except opaque handles, retaining cursor presence.
All result data agreed. Only guidance changed on 41 empty responses,
adding 71 ASCII bytes each. The two builds also passed all
[60 positive and 132 negative controls](RECALL_SEARCH_TRANSFER.md#separate-controlled-checks)
each. These checks cover what the server returns. A fresh agent trial
would be needed to measure any effect on decisions.

## What if a separate query omitted a number?

### Exploratory protocol

The grades and the overlap analysis above are known. Fix this diagnostic
before running it. It cannot change a grade or justify a server rewrite.
The [later executable](RECALL_RUSSIAN_QUESTIONS.md#frozen-builds-and-additional-historical-comparison)
`092aa025` has the new guidance. Replay the 114 successful queries from the
29 mutually graded pairs on private copies. Preserve both clocks, options
and observation windows. Use the same server for both sets of queries so
only the agent's original search choices differ. Keep tasks without a
query in all task and fact denominators.

For each empty primary list on this server, probe two separate changes
from the original. Never change the leading word. Split on whitespace
and ignore the same surrounding punctuation as in the literal analysis.

1. Omit standalone numbers matching `[+-]?[0-9]+([.][0-9]+)?`.
2. Omit all words containing an ASCII digit, including codes and dates.

Keep the other words in order, preserving a final question mark. Skip a
probe when nothing changes. Use the original response's snapshot for
each probe. Count the first five primary items and the entire primary
page, excluding previews and subsequent calls. Count gains over the union
of **all** original pages per task, not just the empty calls. Count a
linked fact once. Report candidate failures separately. Record nonempty
pages with no linked source. A linked item need not meet the omitted
condition, and another item could also be relevant.

Apply the same procedure to the [36 wrong-literal controls](RECALL_SEARCH_TRANSFER.md#separate-controlled-checks).
The original number or code is mandatory in these cases. Report how
often a nonempty result would be misleading if used for the original
request. Neither probe changes a product default or reaches an agent.

### Results of separate queries

The [task rows](recall-query-followups-2026-12-15.csv) include both query
sets on the same server. Original first pages reproduced the candidate
replay counts from the [closed trial](DOLPHINBENCH_RECALL_TRIAL.md#identical-queries).
The baseline had 15 empty calls out of 53, the candidate 22 out of 61.
An extra query must remove at least one word. The same change can occur
in both experiments. Do not combine their gains.

| Origin of queries | Follow-up after a miss | Extra calls | Nonempty | Containing a linked source | Facts in first five | Facts on page | Tasks with all facts on page |
|---|---|---:|---:|---:|---:|---:|---:|
| Baseline | None | 0 | — | — | 19/61 | 34/61 | 13/29 |
| Baseline | Omit numbers | 11 | 9 | 4 | 21/61 | 38/61 | 14/29 |
| Baseline | Omit all digit-bearing words | 12 | 12 | 6 | 23/61 | 40/61 | 15/29 |
| Candidate | None | 0 | — | — | 22/61 | 34/61 | 13/29 |
| Candidate | Omit numbers | 15 | 13 | 7 | 27/61 | 39/61 | 15/29 |
| Candidate | Omit all digit-bearing words | 16 | 16 | 8 | 27/61 | 39/61 | 15/29 |

The three call columns describe extra calls alone. The three coverage
columns include every original query. Each covered fact had at least one
complete linked source on a primary page. Both variants reached the same
set of facts for the candidate.

For the eleven matched candidate failures, omitting numbers produced
ten nonempty pages. Six contained no linked source. First-five coverage
rose from 1 to 4 of 22 facts and page coverage from 3 to 6. Only one
task gained complete coverage. Even with the additional searches,
16 of 22 facts remained out of view. There is no evidence here of a
change in decisions or task grades.

All 36 wrong-literal controls originally returned nothing. Omitting
standalone numbers changed 30 queries. All 30 returned the source with
the wrong value, ten with a partial-match warning. Omitting digit-bearing
words changed all 36. All returned the wrong source, twelve with a warning.
The flag describes the submitted query. It cannot warn about an
instruction removed by the caller. Keep the requested value when checking
that value. When a new proposal needs to be compared with an earlier rule,
search for that rule separately and verify the comparison before acting.

The `original`, `number` and `digit` columns count unique facts per task
in the first five, on primary pages and in complete text. `extra` counts
follow-ups, `removed` counts omitted word occurrences, `returned` counts
nonempty follow-ups and `linked` counts those with a listed source.
An independent pass checked 58 rows and all 24 fields against 168
original and follow-up responses. The 102 control responses were counted
separately. No task text or source content is in the export.
