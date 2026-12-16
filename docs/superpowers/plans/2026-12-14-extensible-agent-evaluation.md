# Extensible Agent Evaluation Implementation Plan

**Goal** — Prove independent suite registration, real v3 stdio capture and offline evaluation with two synthetic suites.

**Architecture** — One private Rust package, compile-time legacy isolation, static suite registration, a trial owner and shared metric primitives. Keep the existing runner for v1 profile orchestration. Its host discovery and artifact construction would cause unwanted coupling in the offline v3 path.

**Execution** — Rust stable, MSRV 1.100.0. Use Cargo through `cargo gc` locally and ordinary Cargo in CI. Paths are relative to `crates/eval-harness/` unless prefixed with `repo/`. Use one failing scenario, the smallest fix and a focused rerun per change. Keep changes uncommitted unless requested.

## Global constraints

- Leave historical test sources, baselines, corpora and product code unchanged. No benchmark or release claims.
- The owner authorized optional memory_mcp and Tokio process/io-util and delegated the decision on legacy-only csv and reqwest. Preserve versions and the default feature set for existing users.
- Use only local synthetic data, explicit product binaries, private stores and bounded waits. No external provider, live memory account or secrets.
- Run the product build and evaluator build separately. Always select `--no-default-features` on the isolated evaluator.

## P0 · Build and execution

### 1. Isolate Cargo targets

- [x] Establish the baseline with `cargo gc check -p eval-harness --lib --locked`. The library compiled. The known fault was the runtime tool contract.
- [x] Add `tests/agent_eval_cli.rs` and observe the missing binary. Define `memory-agent-eval` in `Cargo.toml`, gate legacy modules in `src/lib.rs` and the unused legacy helper in `src/profile.rs`.
- [x] Reproduce the implicit integration-target dependency on excluded modules. Mark historical test, binary and benchmark targets with required features. Verify clean isolated compilation, default Cargo metadata and the Metal benchmark feature combination.

### 2. Validate the entire selection before work

- [x] In `src/agent_eval.rs` bind each static `Suite` to one checked reducer. Reject duplicate IDs, wrong reducers, empty selections, invalid gates, unknown config and duplicate trial keys. Exercise invalid second suite before output creation in `tests/agent_eval_cli.rs`.
- [x] In `src/agent_main.rs` route list, validate, run, rescore and merge. Keep profile policy independent of dataset names. Freeze the sorted keys from `prepare` before launching any child.

### 3. Implement scoped stdio

- [x] In `src/agent_eval/mcp.rs` initialize an ordinary server, correlate frames, bound messages, discover paged tools and check grants, field types and required parameters. Reject unsupported tools, malformed payloads and cursor loops.
- [x] Check mixed write receipts by index, withdrawals by ID and recall by coverage. Verify that an unavailable ID response can omit its ID. Bind it to the request. Exercise real lifecycle behavior in `tests/agent_eval_lifecycle.rs` and a controlled peer in `tests/agent_eval_faults.rs`.

### 4. Bound the trial lifetime

- [x] In `src/agent_eval/capture.rs` own a fresh store and child outside the cancellable future. Isolate child environment, enforce run and trial deadlines, close the child and remove the store before another trial.
- [x] Observe failed startup and a stalled peer after a successful write. Assert exit 2, preserved journal and store removal. Do not retry a write with unknown outcome.

### 5. Capture and score the lifecycle suite

- [x] Add `src/agent_eval/suites/lifecycle.rs` and `repo/evals/profiles/agent-lifecycle.json`. Check the first valid item, rejected sibling, positive read, explicit withdrawal and unavailability.
- [x] In `src/agent_eval/report.rs` derive typed evidence, registered summaries, gates and verdict. Distinguish invalid measurements from valid failures and empty coverage. Persist a trace, result and incremental capture journal.

## P1 · Extension and replay

### 6. Expose a narrow agent port

- [x] In `src/agent_eval/agent.rs` limit each backend turn to public prompt, permitted tools and that session's last reply. Enforce phase grants at dispatch. Record public actions and final answers. Exercise disallowed permissions and withheld observations.

### 7. Make replay and partitioning deterministic

- [x] Add zero-based `--shard INDEX/COUNT` to capture. Bind partitions to the full sorted key set. Suppress shard verdicts. Check evidence integrity, definitions, catalog, executable, profile and exact membership before aggregation.
- [x] In `tests/agent_eval_replay.rs` rescore without a live binary and reject modified evidence. In `tests/agent_eval_extension.rs` merge out of order and refuse missing and duplicate shards. Test aggregate elapsed time and integer overflow at the shared verdict boundary.

### 8. Add a second suite through registration

- [x] Add `src/agent_eval/suites/agent_memory.rs`, `synthetic.json`, one registration and `repo/evals/profiles/agent-memory-smoke.json`. Pass only the query into a fresh read session and require the answer to match the observed source and private truth.
- [x] Run both suites together and rescore offline. Temporarily add a data-only case, rebuild, validate four trial keys and execute the new case. Restore the original public fixture afterward.

### 9. Verify CI scope and publish author guidance

- [x] Add isolated checks to the Linux quality job in `repo/.github/workflows/ci.yml`. Build the ordinary stdio server separately. Retain the manual historical workflow. Document [CI scope](../../operations/CI.md) and [suite registration](../../evals/ADDING_A_SUITE.md).
- [x] Run the isolated tests and all-target Clippy. Run workspace Clippy with the product feature matrix and the existing evaluator exclusion. Keep formatting checks scoped to new sources because full package formatting reports existing differences in three historical files.
- [x] The [16 December Linux job](https://github.com/like-a-freedom/memory_mcp/actions/runs/49712684576/job/153136804462) passed evaluator lint and offline synthetic checks against the default server binary.

## P2 · Separate decisions

[DolphinBench](../../evals/README.md#dolphinbench) now uses the external
import route. Historical suite migrations, HTTP parity, full participant
qualification and new product gates remain separate decisions.
