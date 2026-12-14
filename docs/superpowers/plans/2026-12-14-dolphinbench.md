# DolphinBench implementation plan

**Goal** — Connect Memory MCP v3 to the published participant runner and admit verified external results to the private evaluator.

**Scope** — Offline feasibility, import and pilot rehearsal completed. Paid evaluation remains separate. Retain the native smoke paths, existing benchmark suites, public product contract and upstream release. No model calls, credentials, uploads or production data in offline checks. Obtain separate authorization for spend, dependency changes and external publication. Use local `cargo gc` and plain Cargo in CI. Keep setup outside the product crate.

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
- [ ] Before estimating costs, confirm the model and judge deployments, actual usage and pricing, enforce approved budgets independently, and qualify longer histories. Run a separately authorized small pilot to estimate phase costs and runtime. It cannot establish a full result.
- [ ] After a separate spending decision, start a clean production-sized benchmark run using the frozen configuration. Reconcile all interactions, checkpoint identities, actions, grades and both phase ledgers. Revalidate offline before reporting 600-task accuracy. Keep any control run separate. Stop before external submission.
