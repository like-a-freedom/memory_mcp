# DolphinBench across three complete histories

## Protocol frozen before inference · 25 December 2026

Measure the ability of a dated agent with read-only Memory MCP to carry
out a request in the simulator. The unit is a task. The [pinned release](DOLPHINBENCH_RELEASE.json)
has 200 tasks per history, 600 total, with 1,920 required checks. Keep
every assignment, including prior development cases. Give each task a
fresh application workspace and a private copy of its own frozen history.
Use [the full-release command](DOLPHINBENCH_LOCAL.md#full-release-with-one-history-per-task).

* **Server.** Freeze `6e39ea58` (3.4.0, ordinary default debug stdio build,
  SurrealDB 4.1.5). Ingest all 13,539 dated user statements through
  `remember`. Verify every accepted text and timestamp via `recall`.
  Record rejections. Regex NER, no embeddings. The upstream history
  simulator, costs of interactive ingestion and production traffic
  are outside this measurement.
* **Agent.** GPT-6 Luna at low effort via Codex CLI 0.179.0-alpha.3.
  Keep the existing history prompt, released user request and reference
  date. No answer keys or rubric-derived hints. At most eight responses
  and seven tool calls per task. A group of parallel calls uses one
  response and one slot per call. No replacements or best-of attempts.
* **Grade.** Close the actor phase first. Reconcile simulator receipts,
  transcripts, server, history and model identities. Apply the pinned
  direct and semantic rules to recorded actions. Use tool-free Luna
  in separate sessions, once per distinct judge input. Replay decisions
  offline. Both roles share one ceiling of 7,200 responses including
  uncertain reservations. No Azure, submission or official score.

## How to read the results

* Primary measure is confirmed passes divided by 600. Report verified
  failures and incomplete cases separately. Show the rate among graded
  attempts and the upper bound if every unresolved task would pass.
  A successful task passes every required check. Check and action rates
  describe failure modes and have different denominators.
* Split by history, number of required facts, number of actions, semantic
  judging and prior exposure. Separate missing calls, direct mismatches,
  semantic failures and missing distinct calls. Compare evidence available
  before the first checked action with evidence anywhere in the trace.
  Keep tasks with no such action separate.
* Reconstruct the 205 earlier assignments from the three deterministic
  [pilot cases](DOLPHINBENCH_PILOT.md#frozen-history-agent-diagnostic),
  Morgan 001, task 002 for each persona, and the task keys in the
  `agent`, `protocol`, `local`, `servers`, `trial-attempts` and
  `discovery-attempts` CSVs dated 2026-12-15 plus the
  [60 retrieval assignments](dolphinbench-discovery-exclusions-2026-12-15.json).
  The remaining 395 keys share the same three histories. Neither group
  supports a claim about unseen users.
* A listed source may omit the decisive passage. An unlisted source may
  suffice. Inspect losses on both sides of the retrieval boundary. Use
  offline replay only to isolate stages, never to rescore the actor.
  Distinguish hypotheses from demonstrated defects. Freeze the original
  executable throughout, including while investigating database pressure.

## Second judge · agreed before grading, 25 December

The original Luna run remains the primary estimate. After the actor
started and before either judge saw a case, the operator approved one
additional diagnostic pass with GPT-6.1 Terra. Both judges and the agent
share the original 7,200-response ceiling. Freeze all actor receipts and
the first grade before opening the second pass. Keep the two journals
separate. One distinct input per judge, no retries after uncertain calls.

Use the same pinned CLI, low reasoning effort, tool-free isolation, exact
released instructions, input fields and JSON schema. Give neither judge
access to the other's decisions. The pinned grader can skip a semantic
check when no call matches, a direct check fails or a field is missing.
It can also group checks or assess more than one candidate call. Reconcile
the actual inputs before comparing. Keep all skipped checks in the task
denominator, outside the count of independent model decisions.

Report agreement on common judged inputs and check IDs, task passes
under each judge, both directions of task flips and unresolved cases.
Inspect disagreements separately from deterministic failures. Preserve
both outcomes. Agreement measures consistency, and disagreement alone
cannot identify the more accurate judge.

This single run estimates performance for this configuration on the
released tasks. It cannot isolate the effect of memory, changes between
versions, judge bias or the ranking of competing systems. Use separate
paired tests and independent adjudication for those questions.
