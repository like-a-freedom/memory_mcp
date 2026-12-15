# DolphinBench development pilots

The selected agent is `gpt-6-luna` through Codex CLI with low reasoning effort. Only the explicit Codex diagnostic spends model usage. Neither path produces an official score or a cost forecast.

For an offline comparison of search versions on full histories, see the [long-history retrieval check](DOLPHINBENCH_RETRIEVAL.md).

For paired, read-only memory trials with GPT-6 Luna as both agent and local judge, see the [local diagnostic protocol](DOLPHINBENCH_LOCAL.md) and [results](DOLPHINBENCH_RESULTS.md). The earlier pilots below used different controls.

## Offline rehearsal

Use the trusted checkout, virtual environment and ordinary server from the [local setup](DOLPHINBENCH_P0.md). From the repository root, choose a new private output directory on local storage.

```sh
P="$PWD/crates/eval-harness/participants/dolphinbench"
D="$PWD/target/dolphin-p0"
PY="$D/venv/bin/python"
export MEMORY_MCP_BINARY="$PWD/target/debug/memory_mcp"
"$PY" -I -B "$P/pilot.py" plan
"$PY" -I -B "$P/pilot.py" rehearse --binary "$MEMORY_MCP_BINARY" --output "$D/rehearsal"
(cd "$P" && PYTHONPATH="$D/upstream" "$PY" -B -m unittest -v test_codex test_pilot test_pilot_live)
```

[The controller](../../crates/eval-harness/participants/dolphinbench/pilot.py) clears the inherited environment before loading the upstream code, excludes the personal judge configuration and blocks Python network connections. It verifies the pinned release and dependency versions. The runner always uses offline grading. A synthetic judge prompt must replay with the fixed Azure deployment and reasoning settings before ingestion. This tests matching and configuration only. No Azure access is established.

The rehearsal selects session 000001 and task 002 for each persona, preserving upstream application state and task configuration. A deterministic responder writes the dated message during ingestion and requests a recall during tests. No application effect is requested. This is a wiring check. The selected session need not contain the facts for the selected task. The synthetic judge probe is independent of task outcomes.

Each conversation starts fresh. The normal server uses local storage, regex extraction and disabled embeddings. Ingestion grants read and write. The participant observes accepted IDs, closes the server and opens independent read-only copies for tests. The runner records all six interactions. The output includes private histories, tool responses and frozen stores. Keep it outside source control. On interruption retain the evidence for inspection and start a fresh run in another directory. The controller refuses reuse and never retries an uncertain call.

## Read the numbers

The [Chat Completions binding](../../crates/eval-harness/participants/dolphinbench/provider.py) sends serialized requests to an in-process HTTP mock. The historical accounting fixture uses `gpt-5.4-mini-2026-03-17`. The fixture uses the function-calling and pricing entries in the upstream [June 10 snapshot](https://github.com/mem0ai/dolphinbench/blob/81cb6f8405b40a9e76089cef650806a80af06ea2/pricing/latest.json). The checkout and SHA-256 pin the snapshot. No current service availability or negotiated rate is assumed.

* `plan` reports the full workload in CLI turns at five turns per interaction. Prices and dollar ceilings are unknown. The offline Chat fixture separately allows six steps, 131,072 input tokens and 2,048 output tokens per request.
* The simulated budget checks room for the entire interaction before it starts. Each call reserves the maximum input and output charge before dispatch. Invalid usage, an uncertain response or an exceeded limit stops further dispatch. The mock reports fixed counters. Fresh, cached and output token rates are 750, 75 and 4,500 nanodollars per token. Reasoning is included in output. Divide nanodollars by one billion for USD. These are scenario calculations only.
* `rehearsal.json` separates phase wall time, runner interaction time, memory calls, simulated response counts, token buckets and modeled charges. The scaled fields multiply fixture means by 13,539 or 600. They exclude real provider latency and billing. The real forecast stays null. Actual provider spend is zero.
* Per-interaction `simulation.json` records request digests, reservations, returned fixture messages and settled charges. The controller reconstructs requests from the private model inputs and reconciles each response and phase total before writing the final report.

## Paid Codex diagnostic

Run only with approval for CLI usage. Use the same environment variables as above and a fresh output directory. The CLI must be on PATH with ChatGPT file authentication in `~/.codex/auth.json`.

```sh
"$PY" -I -B "$P/codex_pilot.py" --confirm-paid-codex --binary "$MEMORY_MCP_BINARY" --output "$D/luna-pair"
```

The [controller](../../crates/eval-harness/participants/dolphinbench/codex_pilot.py) defaults to Morgan session 000001 and task 002. Add `--history` to select sessions 003288 and 003391 in chronological order before the same task. The first contains the standing instruction and the second describes a day-specific choice. This targeted sample tests recall and action execution, with no claim about general accuracy. It invokes only the pinned runner's interaction primitive, freezes ingestion and opens a read-only clone for the task. The default session lacks the relevant instructions. There is no grader, archive, submission or resume.

The [adapter](../../crates/eval-harness/participants/dolphinbench/codex_backend.py) sends the dated conversation and discovered tool catalog through stdin. Each ephemeral process gets an empty workspace, a temporary Codex home linked to the login file, disabled native integrations and a strict decision schema. Only the participant dispatches actions to local MCP servers. Only a final decision can dispatch a tool. An identical commentary preview or an empty built-in resource listing is tolerated. Other native actions are rejected. The fifth turn must finish. Each prompt is limited to 240,000 UTF-8 bytes and each process to 45 seconds. The default allows ten CLI launches in total. The history diagnostic allows fifteen. Internal provider requests, retries, output tokens and dollar charges are not capped by this limit.

Inspect `diagnostic.json` for CLI version, requested model, tool names, elapsed time and CLI-reported usage. Cached input is included in input and reasoning in output. Private `cli.json` ledgers record intent before dispatch and bind returned messages by digest. An incomplete entry means uncertain spend. Do not retry automatically. Keep the entire output private.

## Remaining full-run prerequisites

The pinned judge is Azure `gpt-5.6-sol` with medium reasoning. Its live allowance is zero. A cost pilot and full evaluation require verified access, actual rates, independent spending limits, provider-level accounting and longer checkpoint tests. A full run must start clean and supply the complete [import evidence](DOLPHINBENCH_IMPORT.md).

## Frozen-history agent diagnostic

The earlier Morgan 002 pilot uses selected messages and a search hint. It tests wiring only. The [agent panel](../../crates/eval-harness/participants/dolphinbench/agent_panel.py) measures completed application tasks under a different, fixed protocol. The offline retrieval panel with hand-written queries is separate.

Before dispatch, take every pinned tool-trace task with at least one assertion and no field requiring an LLM judge. Sort by ascending SHA-256 of UTF-8 `release_commit:persona:zero_padded_test_id` (three digits). Use the first three once each. Of 600 tasks, 15 qualify. This selects Morgan 018, 151 and 022. No replacements, manual edits, best-of retries or post-hoc exclusions. This small, single-persona subset cannot estimate overall benchmark performance.

Use the frozen raw history from the [retrieval check](DOLPHINBENCH_RETRIEVAL.md). Verify the ordered sessions, contiguous write receipts including rejections, source mapping and inventory before dispatch. Each task gets a fresh read-only clone and the original mock application state. The agent sees the dated request, discovered catalogs and conversation. Pass arguments unchanged, including any clock or snapshot the agent chooses. No target IDs, reference answers, search strategy, automatic fallback calls or grader feedback enter the prompt. The normal server's own built-in search behavior remains enabled.

Use the same low-effort model and five-turn cap as the CLI pilot. Run the pinned upstream grader in offline mode on the reconciled application trace. A task passes only when every original assertion passes. Tool choices are descriptive only. Stop on invalid evidence or infrastructure failure and retain pending and incomplete cases. The three scheduled cases remain the denominator. This tests the agent on raw stored messages and excludes agent-driven ingestion.

With the environment variables from the offline rehearsal, preview selection without provider usage, then explicitly opt into at most 15 CLI turns. The store directory must include sessions.json, receipts indexed by batch offset, mapping.json, freeze.json and store/db.

```sh
"$PY" -I -B "$P/agent_panel.py"
"$PY" -I -B "$P/agent_panel.py" --confirm-paid-codex \
  --binary "$MEMORY_MCP_BINARY" --store "morgan=$D/large" --output "$D/agent-panel"
```

### First execution on 2026-12-15

Protocol committed at `932ae531` before dispatch. The ordinary MCP binary was built at `064b35e0` (SHA-256 `e590bd2cc19c274bc5b5806156d5c480261bf1b2212340540b9c112b07d537ae`). The history covered 3,400 Morgan sessions, with 3,399 accepted and one explicit rejection. The agent received the narrative date in the user message. The controller did not set a server clock. A search without a cutoff therefore used the host clock.

**No confirmed successes in three scheduled tasks.** Two failed the upstream grader. One remained incomplete. This is a diagnostic with an interrupted controller and a recovery, unsuitable for a benchmark score or an estimate of memory utility.

| Task | Observed behavior | Outcome |
| --- | --- | --- |
| 018 | Looked up channels and posted to the simulated application without consulting memory. | Failed both field comparisons. Passed the action count check. |
| 151 | Repeated the initial query with partial results enabled, omitting the snapshot. Issued another search. The fourth CLI turn proposed different queries in commentary and the final action. | Incomplete. The controller rejected that turn before dispatch. No application action or grade. |
| 022 | One query and three cursor calls returned four chunks of one source. The last turn required a final answer. | No application action. Both field comparisons failed. |

**Recovery disclosure.** The controller initially rejected a directory read in 018 because it required a boolean acknowledgement on all results. The pinned server returns lookup data without that field. Commit `967664b6` preserved exact ordered log comparison and validated status when present. The original CLI events and both copies of the application log were retained. An offline reconstruction using the discovered catalog and logged results matched all three recorded prompt and response hashes. The upstream grader evaluated those original actions. No action was reissued. The original run directory still records an interruption. The reconstructed grade is reported separately here.

After each interruption a separate local invocation continued only untouched tasks with the original selection, model, prompts, binary, history and limits. These recovery invocations are a deviation from a single uninterrupted run. No case was replaced or repeated. Each completed verdict was checked again with the pinned mechanical grader under an offline judge guard. The rejected decision in 151 remains unscored. Subsequent versions retain exact inputs as private `prompt-N.json` strings before CLI dispatch.

CLI events across all three tasks, including the rejected turn, recorded 12 launches, 235,034 input tokens (96,035 cached) and 1,037 output tokens (174 reasoning). No judge calls. Dollar cost is unknown. The observed partial request demonstrates that the agent can discover the flag. Its effect on task completion remains unknown. Treat these tasks as exposed in subsequent experiments.

### Protocol revision after the first execution

The Codex adapter now reports `tool_calls_remaining` on every decision. The count includes the current opportunity and excludes the reserved final response. A five-turn interaction therefore starts with four available tool calls. The agent may finish early. No application action is forced or reserved. Previously only the final turn announced that tools were unavailable, while the wrapper still requested a tool proposal. Treat the new prompt as a different condition. No prior outcome has been rescored.

The MCP server also distinguishes a cursor within a source from one advancing to a new position. These changes expose independent constraints. To measure their effects, vary one at a time with the same held-out tasks, histories, action limits and grading. Exclude all previously attempted tasks from confirmatory samples, including interrupted attempts.

### Matched diagnostic protocol, 2026-12-15

[Comparison driver](../../crates/eval-harness/participants/dolphinbench/agent_compare.py). Use the same eligibility and hash order. Exclude every scheduled task in prior manifests including interrupted attempts. Rehearsal task 002 is ineligible under the deterministic grading rule. The next three tasks in order are Morgan 083, Morgan 038 and Alex 200. Tasks are new to this agent pilot. The underlying histories have been used for retrieval development. No source-disjoint or population-level claim is supported.

Run each task once in each condition. Rotate the order left by one for each subsequent task. Control uses the previous MCP and no budget counter. Server uses the updated MCP without a counter. Budget uses the previous MCP and exposes remaining tool calls. All share the neutral decision wrapper, final-turn requirement, five-turn cap, original app state and frozen history per task. The server comparison includes the detail description and continuation metadata as a package. No skills are injected into model prompts. The same clock policy applies throughout. Live timestamps and sampled model choices can differ.

Record all nine cells before dispatch. Compare task verdicts within each pair against control. Report incomplete cells separately and do not infer a winner from three tasks. Tool traces and usage are descriptive. A conflicting preview with verified CLI completion and usage ends the cell as incomplete without dispatch. Other unexpected errors stop the run. Never replace or retry a cell. Maximum 45 CLI launches, no live judge. The previous binary digest starts with e590bd2c and the updated build with 8a020fd4. The schedule records both full hashes.

For an offline preview use the command below. Supply every prior panel run.json or cumulative schedule.json with repeated `--previous`. For paid execution append `--confirm-paid-codex`, a fresh `--output` and one `--store persona=path` for each selected persona.

```sh
"$PY" -I -B "$P/agent_compare.py" --previous "$D/agent-panel/run.json" \
  --control "$D/large/final" --server "$D/pair-server"
```

#### Diagnostic reconciliation amendment before grading

The first control stopped at reconciliation after a completed conversation. The pinned app server logged an omitted optional field with its declared default. The original two decision hashes, prompt hashes, tool exchange and both application logs agreed. Before evaluating that trace, freeze this amendment for all nine cells. For diagnostic runs only, accept additional top-level arguments in the log only when absent from the proposal, optional in the discovered schema and exactly equal to a declared default. Compare every supplied argument, result, tool name, order and multiplicity. Dispatch the original proposal unchanged. Preserve both records.

Grade the server log with the pinned mechanical grader under an empty offline judge replay guard. Keep the official import and submission checks unchanged. Retain the interrupted first cell in its original directory, report its independently verified offline verdict separately, and show the matched analysis excluding its task. Run only the untouched cells in the original order. No outcome-based exclusions or repeat calls.

A second completed interaction stopped on a calendar lookup. The server returned a JSON list exactly matching its log. List responses, including an empty list, are valid for upstream reads. Preserve them unchanged and compare order and contents before grading. Recover the recorded interaction without another call and additionally report the subset excluding both affected tasks.

### Matched results, 2026-12-15

[Per-cell checks, actions and usage](dolphinbench-agent-2026-12-15.csv). The protocol was committed at `298aa66f`. The two reconciliation amendments are `e45a493b` and `77dc7854`. No MCP code changed during this comparison. All nine cells were attempted once, in scheduled order. Seven received upstream mechanical verdicts and all seven failed. Two conflicting CLI previews stopped their respective cells before the disputed action. Those cells have no verdict.

| Task | Control | Updated server | Visible budget |
| --- | --- | --- | --- |
| Morgan 083 | 0/3 recovered | 0/3 | 0/3 |
| Morgan 038 | Incomplete | 0/6 | 0/6 recovered |
| Alex 200 | 0/6 | 2/6 | Incomplete |

Fractions are assertion counts within each task. No partial task credit. The two positive checks on Alex 200 were the schedule and calendar lookups. Neither created an event. Both control and updated server returned zero items on both of their memory queries. Excluding the first recovered task leaves no complete control versus budget pair. Excluding both recovered tasks leaves only Alex 200 with a graded control versus server pair. Neither passed. No effect size or causal improvement can be inferred.

The updated server exposed two continuation hints on Morgan 083. No executed call in any cell followed a cursor. These observations cannot establish whether the new offset helps pagination. In a separate offline clock check, replaying all 12 observed recall requests on frozen copies at their original valid times reproduced the first-page IDs. Substituting each persona's narrative anchor left all 12 ordered ID lists unchanged, including eight empty lists. This check did not change agent inputs or grades.

The Morgan store contained 3,399 accepted sessions and Alex contained 5,010. For Alex, the session list was regenerated from the pinned release and the original 157 batch receipts were copied with JSON filename extensions. Receipt offsets, mapping and the frozen database inventory were checked before use. The task histories were previously used for retrieval diagnostics.

Cell evidence spans three private directories because the two reconciliation failures stopped execution. Only untouched cells continued. Both recovered cells were checked against their original CLI events, prompt and response hashes and two copies of the app log. All graded verdicts were replayed with the pinned mechanical grader. Initial requests matched within each task except for the budget disclosure or the recall input and output schemas. The updated server exposed the current recall skill via MCP resources. The agent received no injected skill text.

CLI totals across all scheduled cells, including rejected decisions, were 27 launches, 743,514 input tokens (430,374 cached) and 4,303 output tokens (1,387 reasoning). No live judge. Dollar cost unknown. In the CSV, tools are dispatched actions, pages counts cursor requests, offset_hints counts responses carrying next_source_offset, and unique_ids counts distinct visible memory IDs. Empty grade fields mean incomplete. For future independent panels pass this comparison's cumulative schedule as prior exposure.

### Offline diagnosis of the matched panel

Eight empty calls represented six distinct query strings. Four calls included
numeric descriptors or an identifier, and three joined topics with semicolons.
None had a strict hit. Those suffixes are ineligible for descriptive fallback.
The remaining query was eligible, but its leading word was mandatory. Across
5,010 accepted sessions, 42 contained that stem and none contained more than
one of the five distinct descriptor stems alongside it. Three were required.
This check used the migrated full-text analyzer's stored token lists for the
same accepted session texts.

As a diagnostic, replay each empty call with the original valid time on an
inventory-checked copy, first dropping the first word and separately keeping
only the first two or three words. Dropping the first word produced a hit
only for the eligible query. Two-word prefixes returned items for every
call. These probes change the question. They establish neither relevance nor
answerability and are never run by the participant.

Both disputed CLI turns proposed a tool in commentary and then emitted a
different final decision referring to the missing result. The simulator had
received no executable turn between those messages. No disputed action was
dispatched. Offline replay of all 27 launches preserved the accepted response
hashes, both rejections, token accounting and all seven mechanical verdicts.

The revised CLI instructions explain when the simulator acts. The decoder
checks conflicts after removing reasoning events and validating any empty
resource discovery. A conflict with a valid final decision retains usage and
ends the interaction. The updated MCP catalog and recall skill distinguish
refining an empty query from supplementing full matches. Replaying all 12
calls against the updated binary preserved ordered first-page IDs at both
time boundaries. All eight empty results carried refinement guidance.
No scores were revised. Effects on agent behavior require fresh tasks with
the CLI instructions and server changes isolated from each other.

### Matched guidance and protocol diagnostic, 2026-12-15

Use the matched diagnostic procedure above with the prior cumulative schedule
and `--contrast protocol`. The control uses the previous panel prompt and the
previous server (8a020fd4). Change only the MCP build for the server condition
(d2a77f6a), and only the simulator instructions for the protocol condition.
All cells share the current decoder and hide the budget. The primary outcome
is the complete upstream mechanical verdict per task. Also report conflicts,
empty calls and usage. No task replacement, retries or online grading.

The next tasks by hash are Morgan 146, 051 and 138. All share the same frozen
history. Retrieval CSV keys identify facts, not agent tasks. Prior exposure
is excluded at the agent task level only. Nine cells, at most 45 CLI turns.

#### Observed guidance and protocol outcomes

[Per-cell results and usage](dolphinbench-protocol-2026-12-15.csv).
Protocol commit `9e657030`. All nine attempts used GPT-6-luna through Codex
CLI 0.177.4, low reasoning effort and the same 3,399 accepted Morgan sessions.
No live judge or retries. All application effects occurred in the simulator.

| Task | Control | Updated MCP only | Updated CLI instructions only |
|---|---|---|---|
| Morgan 146 | 0/2 | 0/2 | 0/2 |
| Morgan 051 | 2/2 | 0/2 | 0/2 |
| Morgan 138 | 3/3 | Incomplete | 3/3 |

Fractions count passed assertions. Only full credit passes a task.
On 146 the updated MCP returned the same source twice on a repeated query.
Neither page was continued. All other calls to memory on this task were empty.
On 051 only control consulted memory after listing contacts and sent the
requested simulated email. Both variants stopped after the contact lookup.
On 138 the updated server trial followed one cursor. Its fourth turn proposed
recall in commentary and then returned a final answer. The disputed call never
ran. Its usage is included and its grade fields are blank. The CSV counts
cursor calls in recalls and counts zero-item pages in empty.

Offline replay verified all prompt hashes, accepted response hashes, the
conflicting turn and eight mechanical verdicts against the application logs.
Initial frames within each task matched after accounting for the changed
recall descriptions. The control prompt matched the previous panel verbatim.
The 32 CLI launches used 749,076 input tokens (458,911 cached) and 4,022
output tokens (1,124 reasoning). Dollar cost unknown.

There is no demonstrated gain from either change. The updated MCP has just
two complete pairs with control. Three tasks on one history with a single
sample per condition cannot separate sampling variation from a regression.
The combined changes were not tested. Retain the cumulative schedule for
future exclusions.

### Offline review of stopping decisions

Run the [trace reader](../../crates/eval-harness/participants/dolphinbench/agent_trace.py)
on private folders containing cli.json, prompt files and CLI events, in the
pinned environment. It emits one summary per folder in argument order.

```sh
"$PY" -I -B "$P/agent_trace.py" "$D"/protocol-1/*/*/private/*/*
```

The reader checks prompt and accepted decision hashes against the local
ledger, usage, catalog continuity and tool-response pairing. Only calls with
a subsequent visible reply count. It does not authenticate the ledger,
verify application effects or assign grades. A final decision with positive
remaining_calls had room for another call. A conflict has no accepted final
decision. new_ids counts first appearances per successful recall response.
A continuation can expose more text without adding IDs. unfollowed_pages
counts cursor offers without a matching successful continuation. Neither
measure establishes that the agent needed more evidence.

Replayed 18 journals from the two matched panels. In the guidance panel,
inspection of the private frames established three distinct failure modes.

- Morgan 051 returned the same empty contacts object in all three conditions.
  Both variants stopped with three tool opportunities left and recall
  available. Control found the actual recipient address in recall. It was
  absent from the initial frame and contact response. The two variants
  therefore provide no evidence about retrieval quality on this task.
- Morgan 138 returned the same first source in all three conditions. The
  first 1,200 characters already contained both addresses used by the passing
  trials. In the disputed trial, joining the first page and its continuation
  reproduced the complete control text. The rejected answer claimed the
  email and contact tools were absent. Both appeared in all four frames.
  Missing catalog entries and missing address text cannot explain this stop.
- Morgan 146 exhausted the action budget in control and the server condition.
  The latter repeated a query and saw the same source twice. The protocol
  condition stopped with one opportunity left after two empty recalls.
  Repeated or empty pages alone cannot establish what action was justified.

These observations locate where behavior diverged. They do not identify
the model's internal reason for stopping. Preserve discretionary tool choice
and conditional actions. A mandatory lookup, forced continuation or automatic
dispatch would change the participant under evaluation.
