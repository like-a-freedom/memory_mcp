# DolphinBench implementation plan

**Goal** — Connect Memory MCP v3 to the published participant runner and admit verified external results to the private evaluator.

**Status on 16 December 2026.** P0 and P1 are complete. P2 includes
[local task comparisons](../../evals/README.md#confirmed-task-completions).
The official protocol and cost qualification remain open. No budget is active.

## P0 · Establish feasibility without paid calls

- [x] **Release identity.** Read `docs/evals/DOLPHINBENCH_RELEASE.json`. Check out the exact revision in a disposable directory. Pin the participant environment. Verify manifest bytes, all 637 file hashes and upstream release validation. Require 3,400 / 5,011 / 5,128 single-message sessions for Morgan / Alex / Riley and 200 tasks each. A modified history, wrong app baseline or missing task must fail before startup.
- [x] **Checkpoint experiment first.** In `crates/eval-harness/participants/dolphinbench/` use a local stdio process, two synthetic personas, multiple fresh conversations, mixed receipts, a correction and zero-write control. Inventory accepted source IDs. Prove a bounded current-ID observer distinguishes pending, complete, failed and unavailable outcomes. Investigate downstream work. Block qualification if completion cannot be demonstrated. Capture clean shutdown and a closed-store inventory. A timeout or forced kill must fail.
- [x] **Restore experiment.** Reopen copies in another process with only the read grant. Reject wrong hashes and cross-persona stores. Try a denied write on a disposable clone, read known evidence, issue snapshot-producing queries and verify the base has not changed. Reverse task order and test independent clones. Measure storage, copy and startup overhead.
- [x] **Evidence boundary.** Implement the upstream participant hooks using a controlled model. Record one unchanged dated user message per conversation, real schemas, ordered calls, visible results, usage and isolated controller logs. Preserve ingestion app state and archive the app log before reuse. Inject a private sentinel and verify it never appears in model input. Test duplicate calls, collisions, empty app actions, malformed results, interruption after a write and restart with an uncertain interaction.
- [x] **Offline grading.** Use synthetic tasks and recorded judge fixtures. Show successful and equivalent actions pass, promises and wrong effects fail, missing judgments invalidate, and resuming grading never pays for a second agent interaction. Keep development output ineligible for official scoring.

## P1 · Generalize imports once

- [x] In `crates/eval-harness/src/agent_eval.rs` introduce a registry execution kind for native capture versus external verification. Add generic import dispatch in `src/agent_main.rs`. Reject unsupported routing before child startup. Re-run both native suites unchanged.
- [x] Register `dolphinbench` through the new interface. Bind an offline verifier to the trusted participant environment. Feed it an immutable archive plus controller receipts. Require upstream validation and recorded judge replay. Export one versioned result row for each persona/task, independently recompute totals and reconcile the upstream summary. Reject tampered evidence, mixed identities, duplicate/missing IDs, invalid costs and unsupported versions. Never invoke code from the archive.
- [x] Add deterministic CI fixtures for success, ordinary failure and invalid measurement. Report accuracy, latency and phase USD independently. Verify that import success never implies a product quality gate. Use `cargo gc test -p eval-harness --locked --no-default-features` with the ordinary product binary and run isolated Clippy. Keep heavy upstream validation separate from fast fixture checks.

## P2 · Conditional paid evaluation

- [x] Pin an offline candidate model, local memory configuration and historical pricing. Exercise the Chat Completions boundary with a local transport, independent zero spending limits and no retries. Reconcile per-turn reservations, usage and phase projections on one history message and one task per persona.
- [x] Isolate the explicitly authorized GPT-6 Luna CLI diagnostic to up to two Morgan sessions and one task with fifteen CLI turns maximum and no judge.
- [x] Compare history against empty memory and run three paired server comparisons on new tasks. Preserve failures, incomplete attempts, response counts and the [limits of each hypothesis](../../evals/FINDINGS.md).
- [x] Verify the offline participant, CLI isolation and a 600-task synthetic import. Replay stored search requests separately from task grading.
- [ ] Before a cost pilot, pin actual rates and deployments. Verify participant-driven ingestion, upstream grading, phase accounting, checkpoint capacity and independent stop limits. Obtain a separate spending decision.
- [ ] For a full result, start clean with frozen inputs and a new authorization. Reconcile all 13,539 history interactions and 600 tasks. Verify the complete evidence offline. Treat external submission as a separate decision.
