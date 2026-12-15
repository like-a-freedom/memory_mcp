# Does improved source retrieval change agent outcomes?

15 December 2026 · Local paired trial · Registration

## Design fixed before selection

Compare the archived candidate from the [nine-pair trial](DOLPHINBENCH_SERVER_COMPARISON.md)
(`02d311b1`, binary SHA-256
`274d5fc178a8ad8e6f3dbe7382626ce7d19f89a316db70568e5cf6911d446d7d`)
with one frozen server build. Use the same three full history stores, pinned
release, dated native participant, application tools, actor and judge. Only
the server and its published recall interface may differ. Freeze the build
before looking at the new tasks or either [transfer check](RECALL_SEARCH_TRANSFER.md).

Use the [local server comparison protocol](DOLPHINBENCH_LOCAL.md) with
`--contrast server --per-persona 10 --turn-limit 8 --max-responses 600`.
Start from the cumulative versions-1 schedule (SHA-256
`8edabf74378e0380b40b505802a0d816093e0bc6e8a943f29e7f60f2ba8ba4b2`).
Exclude its 76 earlier tasks and nine pairs. Select the next ten per history
by the existing hash rule, without any further exclusion. Alternate order
within each history, beginning with baseline for Alex and Riley and candidate
for Morgan. Keep all 30 pairs including any failures. Never replace a task or
retry an exposed cell.

Each cell gets a fresh conversation, application workspace and read-only
history copy. Give neither arm labels, forced searches, extra skills, hints
nor references. Run GPT-6 Luna at low effort through isolated Codex CLI for
the actor and separate tool-free Luna sessions for the semantic judge. Keep
the original checks, prompts, assignment and grading rules. No Azure service
or external submission. The new allowance is independent of previous trials.
Charge up to 480 responses for 60 actor attempts including full reservations
for interruptions. Spend only the balance of 600 on judging. Reuse an
identical judge request by recorded digest. Leave undecided grades visible.

## Outcomes

* Primary outcome is confirmed all-check passes out of 30 assigned tasks per
  arm. Show incomplete attempts and individual history results. On mutually
  graded pairs report both pass, both fail, gains and losses and the exact
  two-sided binomial test conditional on discordant pairs. Treat the test
  as descriptive given the three shared histories and model variability.
* Report checks, calls, source exposure and full source text separately.
  Count each task–fact pair once if any listed source appeared. A reference
  link is evidence of exposure, not proof of correct use or a unique path
  to success. Compare identical searches separately from live actor choices.
* Reconcile actor and judge response counts against the ceiling. Distinguish
  local retrieval latency and payload changes from model time. Keep private
  traces local. Do not extrapolate to all 600 tasks, a different model or a
  published leaderboard. A later change needs a fresh test for a new claim.

## Frozen build

Before selecting the tasks, the candidate was pinned to `8f95994c`.
The default debug binary built with the locked dependencies has SHA-256
`c2bb85b98985f25aa71885af2d58eb2af763e0b6975edb558f1c8b85695deae9`.
The participant files are unchanged since `d00466c5`. Both roles use
the same isolated CLI 0.179.0-alpha.3 as in the previous trial, SHA-256
`c8eba1e4adf1d85cbce1284669bc4b21f06391d6a0ae9d041c6e3d8c0391d310`.
Keep the first-page `items` measure comparable with the previous trial.
Report additional previews in `other_matches` separately. They do not
count as reading a complete source or advancing a cursor.

## Additional descriptive comparison

This secondary question was added after the local attempts began and
before inspecting grades for the new sample. How difficult was this
particular draw for the published configurations? Use every Hermes
GPT-5.6 Luna entry in the [official release records](https://github.com/mem0ai/dolphinbench/blob/81cb6f8405b40a9e76089cef650806a80af06ea2/results/README.md).
Read only the tables of outcomes, verify all 200 unique IDs per history
and reproduce each published total over 600 tasks before intersecting
with the 30 scheduled IDs. Use all 30, including incomplete local attempts.
Do not pass the tables, outcomes or reference data to the agent, server
or judge. The local protocol differs in agent, model, judge, ingestion
and limits. Only the two local arms form a controlled comparison.
