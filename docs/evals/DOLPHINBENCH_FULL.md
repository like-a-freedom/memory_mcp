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
  direct and semantic rules to recorded actions. Use tool-free GPT-6.1 Terra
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

## Grading amendment · 25 December, before the first grade

The original schedule names Luna for both roles. During the actor run
the operator considered dual grading and then selected **Terra alone**
for every reachable semantic check. At that point there were no judge
calls or reservations. Preserve the actor schedule and record the
amendment in the linked judge runtime before spending the first response.
Luna executes tasks only. No second grading pass or model substitution.

Use the pinned CLI, low reasoning effort, tool-free isolation, exact
released instructions, input fields and JSON schema. The released grader
can skip a semantic check when no call matches, a direct check fails or
a field is missing. It can group fields or assess multiple candidate
calls. Report scheduled checks, observed decisions and distinct inputs
separately. Keep skipped checks in the original task denominator. Preserve
uncertain reservations and never repeat an ambiguous dispatch.

This single run estimates performance for this configuration on the
released tasks. It cannot isolate the effect of memory, changes between
versions, judge bias or the ranking of competing systems. Use separate
paired tests and independent adjudication for those questions.

## Diagnostic sampling rule · before grading

The fact lists in the pinned release overlap. Report both fact links
and distinct listed messages per task. Split tasks where one message
is listed for every required fact from those with no common message.
Count completed text separately from fragments and previews.

For a qualitative check of the proxy, use the primary items received
before the first checked tool request. Inspect five groups separately.

* Failed tasks with all, some or none of the required facts linked to
  such an item (three groups).
* Passed tasks with no such link.
* Failed tasks without any request for a checked action.

Take up to three tasks per group and history. Within each cell use the
lowest SHA-256 digests of the UTF-8 string
`<release commit>:<persona>:<three-digit task>:inspection`. Keep short
cells. Do not substitute cases or pool these quotas to estimate rates.
Trace the first observable gap using the request, listed messages, actual
evidence, simulator calls and recorded diagnostics. Record counterexamples
and uncertainty by task key. This is a retrospective reading of traces.
It adds no model calls and cannot change any grade.

## Follow-up diagnostic · after grading, before probing alternatives

The 482 tasks with a successful search before the first checked request
all opened with `query` alone. Freeze these openings, including empty
results. The agent chose the words. The task labels determine only what
we count after reading. Keep the 78 tasks without a prior search, 36
without a checked request and four incomplete attempts outside this
comparison. Retain all of them in the task result.

On `8cef1d14`, verify the recorded first page at both original clocks.
From the resulting snapshot request each of these independently.

* Keep the original search and switch only the detail to `overview`.
* Pass the unchanged text as `hints` with the original detail and then
  with `overview`. Omit `include_partial` as required for optional clues.
* Follow just one continuation of the original response when offered.

Compare first-page coverage of listed facts with the original search
and report both gains and losses. Separately count additions from one
extra call, including any that the agent later recovered on its own.
Show complete sources, unlisted items and returned text bytes alongside
the proxy. Split empty and nonempty openings and strings with digits.
An optional clue can relax a necessary constraint. Additional leads
cannot justify silently relaxing a requirement. This post hoc probe
does not identify the best strategy or estimate completed tasks.
