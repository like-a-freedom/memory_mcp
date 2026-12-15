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
