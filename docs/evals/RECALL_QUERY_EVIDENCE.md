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
