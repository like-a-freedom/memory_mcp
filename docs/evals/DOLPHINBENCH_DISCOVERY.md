# Finding historical evidence with incomplete search terms

15 December 2026 · Local retrieval study · Protocol fixed before selection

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
