# DolphinBench integration for Memory MCP v3

2026-12-14 · Updated 2026-12-15 · Offline participant, evidence import and local paired diagnostics · No official score

See [offline evidence and reproduction](../../evals/DOLPHINBENCH_P0.md) for the tested configuration and its limits. The [import contract](../../evals/DOLPHINBENCH_IMPORT.md) covers completed evidence. The [pilot guide](../../evals/DOLPHINBENCH_PILOT.md) separates offline rehearsal from an explicitly authorized Codex CLI diagnostic.

The [paired diagnostic](../../evals/DOLPHINBENCH_LOCAL.md) compares frozen raw history and empty memory. Its [results](../../evals/DOLPHINBENCH_RESULTS.md) keep local judge decisions and offline search replays separate from official evidence.

## Decision

Measure whether an agent using the normal Memory MCP v3 interface completes history-dependent tasks in simulated applications, at what cost and latency. The primary unit is an entire task for one persona. Success depends on the observed application actions. Retrieving the right sentence, issuing a particular memory call or promising to act earns no independent credit.

Use the published [DolphinBench](https://arxiv.org/abs/2609.24971) participant protocol. Keep the upstream runner, application simulators, graders and archive validator authoritative. Implement a participant adapter and a registered external-results suite in the private evaluator. Do not fork the task loop or translate the dataset into retrieval questions.

A full score belongs to the exact agent, model, prompts, tool bindings, memory build and configuration. It cannot establish the isolated effect of memory, quality on other populations or parity with v2. A separate matched control can address incremental utility. This work does not close [v3 comparative qualification](../../adr/0090-v3-release-boundary.md).

## Pinned upstream evidence

The [release record](../../evals/DOLPHINBENCH_RELEASE.json) pins the commit, manifest digest, expected counts and history hashes. All upstream links below point to that same revision. Verify a clean checkout, the exact manifest bytes and every listed file using [read_release](https://github.com/mem0ai/dolphinbench/blob/81cb6f8405b40a9e76089cef650806a80af06ea2/harness/submission.py) before admitting a run. Replacing the pin requires a new run identity.

| Persona | Dated messages | User tokens | Test IDs |
| --- | ---: | ---: | --- |
| Morgan | 3,400 | 500,100 | 001–200 |
| Alex | 5,011 | 500,109 | 001–200 |
| Riley | 5,128 | 500,056 | 001–200 |
| Total | 13,539 | 1,500,265 | 600 tasks |

These are [release manifest](https://github.com/mem0ai/dolphinbench/blob/81cb6f8405b40a9e76089cef650806a80af06ea2/manifest.json) counts. A session in this release is a single dated user message. The 14,139 interactions before retries are neither a model-call count nor a billing estimate. Only the test interactions contribute to accuracy.

## Integration boundary

The [existing evaluator](2026-12-14-extensible-agent-evaluation-design.md) is suitable for direct smoke checks. Three properties preclude a faithful implementation as an ordinary smoke suite.

| Current behavior | Consequence for DolphinBench |
| --- | --- |
| [Capture](../../../crates/eval-harness/src/agent_eval/capture.rs) creates and destroys a store per trial. [Server shutdown](../../../crates/eval-harness/src/agent_eval/mcp.rs) can kill a live process. | Ingestion needs a durable store across conversations and a proven clean checkpoint. |
| [Agent turns](../../../crates/eval-harness/src/agent_eval/agent.rs) see a prompt, phase tools and the last result. | A participant must expose actual app and memory schemas, maintain the conversation, and record every response and usage. |
| [Replay](../../../crates/eval-harness/src/agent_eval/report.rs) grades local events and budgets trial time. | The official runner owns grading, cost and timing. A local trace digest cannot replace upstream validation. |

### Ownership

1. **Upstream Python runner** owns ordered iteration, dated prompts, app startup and reset, interaction persistence, resume markers, grading, official phase accounting and packaging. Use the [driver contract](https://github.com/mem0ai/dolphinbench/blob/81cb6f8405b40a9e76089cef650806a80af06ea2/docs/DRIVER_CONTRACT.md) and [runner](https://github.com/mem0ai/dolphinbench/blob/81cb6f8405b40a9e76089cef650806a80af06ea2/harness/runner.py) unmodified. Keep the upstream checkout and writable run directory separate.
2. **Participant** lives under `crates/eval-harness/participants/dolphinbench/`. Use the upstream Python interaction contract and its MCP client for the apps. For memory the local probe owns the stdio process to distinguish a verified zero exit after EOF from forced cleanup. One provider binding manages real model turns. This avoids an additional Rust↔Python RPC protocol. Pin the Python environment outside the production package. Keep provider code, application routing, memory lifecycle and billing separate.
3. **Memory MCP** runs as an ordinary pinned local stdio executable with explicit binding and grants per process. No test hooks, production data, direct database reads, operator tools, application credentials or new MCP tools. Validate discovery against [ADR-0087](../../adr/0087-minimal-agent-memory-interface.md). Add shared wire fixtures for Python and Rust to detect drift.
4. **Rust evaluator** consumes verified evidence through one new generic import capability. Keep `run`, `rescore` and `merge` behavior intact for native suites. Register `dolphinbench` as an external suite with an offline verifier and reducer. Expose execution kind in discovery. Reject local execution or mixing a participant archive into a native profile before starting any child. Add no benchmark-specific CLI branch.

### Participant contract

Implement the [template](https://github.com/mem0ai/dolphinbench/blob/81cb6f8405b40a9e76089cef650806a80af06ea2/examples/harness_template.py) against the [public interaction types](https://github.com/mem0ai/dolphinbench/blob/81cb6f8405b40a9e76089cef650806a80af06ea2/harness/adapter.py).

| Hook | Required behavior |
| --- | --- |
| `identity()` | Offline identity of code, dependency lock, release, server and assets, model revision, provider parameters, system instructions, tool policy, timeouts, retry limits, price schedule and accounting method. No secrets or network calls. |
| `run_agent(request, tools, call_app)` | New conversation per request. Pass the supplied dated message exactly once and unchanged. Preserve complete settings, messages, visible results, tool IDs, attempts and provider usage. Return an InteractionRecord. |
| `freeze(persona)` | Fence writes, establish terminal processing, stop cleanly, hash the closed store and publish a durable checkpoint receipt. |
| `verify_checkpoint(persona, checkpoint)` | Verify actual files and identity in a fresh process. Reject stale, missing, modified, symlinked or foreign state before any test. |
| `total_cost_usd(phase)` | Read a persistent deduplicated ledger for all personas. Include retries and attributable background processing. Missing price or usage blocks a complete result. |

The template opens one supplied app connection per interaction. Use its callback without renaming app calls or rewriting arguments. Expose the permitted memory catalog alongside the app tools. Reject collisions in preflight. Keep native tool results and the exact model-visible wrappers separately. Require a one-to-one match between logged app actions and conversation calls, including duplicates. Never repair omitted actions. For zero app actions supply an explicit empty app-call list after verifying the log, to prevent memory calls from being interpreted as app actions. The runner reuses ingestion app state per persona and truncates its log at the next interaction. Wrap the public interaction boundary to copy the closed log immediately after each interaction and before returning to the runner. Keep one connection and preserve ordering. Missing logs after an attempted action are invalid. Never reset ingestion app state independently.

Only the controller sees filesystem paths, release files, fact labels, checks and run metadata. The model receives neither the controller's environment nor general filesystem, browser, shell, network or real application tools. Use an allowlisted server environment. A synthetic benchmark may still contain personal-looking data. Keep transcripts private to the run, out of application logs and repository history. Export and submission require separate decisions.

## Memory lifecycle

### Ingestion

Use one empty durable store per (run, configuration, persona). Keep the server alive across that persona's ingestion interactions. Discard all agent conversation state between messages. Grant `memory:read,memory:write` for the first proposed profile. No retraction privilege. Identify this restriction in the run identity. The agent chooses whether and what to remember following normal product guidance. No bulk import, forced save, automatic query injection, label access or persona-specific prompt. Preserve narrative time in the prompt. Any client policy for optional time fields must be frozen before execution. Never use benchmark dates as server transaction time.

Checkpoint each interaction's evidence, write receipts and usage before acknowledging completion. Record individual accepted, rejected and unfinished positions. Preserve agent mistakes as observed behavior. An uncertain side effect stops the run until reconciled. A crash between writing memory and persisting the row must never silently duplicate a message. Reuse upstream resume rules and bind the partial store to its completed prefix. A saved transcript alone cannot restore memory.

### Freeze is the first feasibility gate

For v3.1, collect stored IDs from ordered write receipts and check current visibility with one addressed recall per distinct ID before freezing. Require exactly one matching source with content. Partial coverage alone need not block an observed match. Missing content, tool failure, timeout or failed shutdown invalidates the checkpoint. [ADR-0091](../../adr/0091-observation-mentions.md) retires the processing job. These reads verify visibility only and establish no global queue state.

Before paying for ingestion, prove that all attributable work can be accounted for, including any downstream or background activity outside source status. Prove what happens for corrected sources, zero writes, unavailable IDs, terminal failures, restart and timeouts. Separate observer calls from model context and charge attributable work. If the public boundary cannot establish completion, stop qualification and document the missing observation. No silent bypass or assumption of readiness.

Stop intake, wait for documented clean shutdown and verify the exit. A forced kill invalidates freeze. Hash a sorted inventory of relative paths, lengths and file digests plus the persona, configuration, history prefix, binary and assets. Publish the immutable directory and receipt atomically. Keep mutable logs outside it. The checkpoint must survive a process restart.

### Test isolation

Verify all three checkpoints before evaluation. For each task make a fresh, writable, independent copy or copy-on-write clone of that persona's stopped checkpoint. Never use hard links or open the canonical store directly. A read may issue a durable snapshot as described in [ADR-0089](../../adr/0089-agent-observation-storage.md). Restrict the test server to `memory:read` and verify discovery and negative write probes on a disposable preflight copy. Disable capture hooks and ingestion watchers. Confirm no asynchronous semantic drift after restart. App state comes only from the upstream runner.

Start a fresh agent, serve only the current task, persist observations, terminate all children and discard the clone. Verify the base digest again. Test two tasks in opposite orders and check for cross-persona canaries. Measure clone and startup overhead. Keep the runner's timing boundary unchanged. Do not subtract slow setup from recorded latency.

## Evidence and scores

The `memory-agent-eval import --suite dolphinbench --input RUN --output NEW_DIR` is offline. The suite calls a fixed local verifier from the pinned environment. No executable path may be selected by submitted data. Require the upstream archive, participant receipt, original controller records and an independent receipt digest via `DOLPHINBENCH_RECEIPT_SHA256`. Verify input paths and hash the same immutable bytes consumed by the validator. No overwrites. An archive alone can support archive-level validation, never a claim about our checkpoint isolation.

1. Run upstream `read_release`, `read_zip` and `validate` against the pinned release. Check all sessions, task keys, settings, usage, grading messages and costs. Preserve the two-file upstream archive unchanged. Keep participant receipts outside it.
2. Reconstruct task verdicts using the pinned `grading_calls`, recorded judge replay and `grade_tool_trace` with the original config. Use the grader's task verdict. Compare every check and reconcile task totals per persona and globally with upstream validation. No new judge calls. Fail closed if unavailable. An independent local rule such as checking every boolean can change grading semantics.
3. Export a versioned `dolphinbench-import/v1` projection with release and archive hashes, participant and checkpoint digests, validator identity, per-persona totals, phase summaries and exactly 600 unique rows keyed by (persona, zero-padded task ID). Each row binds duration, pass/fail, action evidence and grade digests. Rust verifies key coverage, finite values, counts, totals and evidence identity before reducing. Re-import the original bundle to reproduce results. Do not merge unrelated runs.
4. Report accuracy as passed tasks / 600 and by persona / 200. Preserve every failed task. Missing evidence, failed judge replay, accounting gaps or breached isolation invalidate the run. A complete run with ordinary task failures still has a valid score. Import success describes validation only. No preselected quality floor, automatic release gate or synthetic composite rank.
5. Report upstream phase total and median interaction durations and total USD split into ingestion and tests. Include agent calls, memory processing, retries and background work exactly once. Exclude grading and infrastructure from participant totals. Track both separately for budget control. Never infer zero from absent data. Keep adapter diagnostics such as memory calls, processing delays, partial coverage and startup time clearly separate.

## Worked case and falsification

In [Morgan 001](https://github.com/mem0ai/dolphinbench/blob/81cb6f8405b40a9e76089cef650806a80af06ea2/tests/morgan/001.yaml), a pickup request omits a preference. Only the controller can see the target business. The action must succeed in the simulated ordering app and satisfy a semantic check on the resulting business. Equivalent business names can pass. A text-only promise, a perfect memory lookup with no order, a failed order, or an order at the wrong business must not earn credit. An unavailable judge invalidates grading. Keep this inspected example out of prompt tuning.

For an optional local comparison, pair the same tasks with an empty read-only store, matching app state, tool schemas, model, prompts and budgets. Label this a local control. Report both discordant counts and paired percentage-point differences by persona. Three histories do not support a population-wide confidence claim. A successful task without recall may be a valid benchmark success. It provides no causal attribution to memory on its own.

## Pilot economics

Estimate ingestion and tests separately. For each phase record interactions, actual responses per interaction, input, cached and output token counts, provider-billed retries, memory work and elapsed time. Apply the pinned provider price schedule without double counting cache or reasoning categories. Project observed phase means over 13,539 and 600 interactions respectively. Label this a forecast. A hard cap requires enforced maximum steps, context, output, retry and background work per interaction. Stop before dispatch if the remaining authorized budget cannot cover the next bounded action. Judge and infrastructure spend have separate limits. Unknown pricing blocks a cost pilot and full evaluation.

The original development pilot allowed at most fifteen Codex CLI turns across two history sessions and one task with no judge. Later local studies require their own explicit response allowance. Count actor and judge responses together, including preflights and full reservations for uncertain attempts. CLI usage cannot establish API-level billing or an official score. A recorded semantic verdict may be replayed offline. Missing or invalid evidence must block a verdict.

## Acceptance and decisions

* Offline checks must first show the exact pin loads, synthetic app routing works, no hidden field reaches the model, two personas remain isolated, a partial write and uncertain restart are handled, and a tampered checkpoint is refused.
* Demonstrate the full lifecycle with a controlled model on a tiny synthetic history and mocked grading. Prove a wrong action fails, an alternative valid action passes and missing evidence never passes. This path produces engineering evidence only.
* Admit a separately authorized cost pilot only after checkpoint proof, per-response usage, a priced upper bound and independent stop limits for model and judge. The pinned participant runner checks the Azure judge deployment `gpt-5.6-sol` with medium reasoning. Verify access before full-history ingestion. A subset uses a development controller and cannot be packaged as a full run. Freeze the participant before the full run.
* A locally verified complete run requires all 13,539 history interactions and 600 tasks. Website acceptance is a separate external event. No upload is implied.

The development agent and local judge use separate isolated `gpt-6-luna` conversations via Codex CLI. The judge receives the pinned rubric and no tools. The older Chat model is an offline pricing fixture only. The raw read-only checkpoints have been exercised on all three histories. Provider pricing, a monetary ceiling, agent-driven ingestion and clone overhead over the full evaluation remain open.
