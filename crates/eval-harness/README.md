# eval-harness

Use `memory-agent-eval` for new Memory MCP v3 suites. It runs synthetic
stdio sessions or imports evidence from a benchmark that owns execution.

[Status, results and open work](../../docs/evals/README.md) ·
[Build, replay and extend](../../docs/evals/ADDING_A_SUITE.md) ·
[DolphinBench participant setup](../../docs/evals/DOLPHINBENCH_P0.md) ·
[Full local run and diagnostics](../../docs/evals/DOLPHINBENCH_FULL_RESULTS.md) ·
[DolphinBench hypothesis log](../../docs/evals/DOLPHINBENCH_HYPOTHESES.md)

From the repository root, list the registered suites without building the server.

```sh
cargo gc run -p eval-harness --no-default-features --locked --bin memory-agent-eval -- list
```

| Task | Entry point |
| --- | --- |
| Add a native trial | [Suite and registry](src/agent_eval.rs), [example](src/agent_eval/suites/agent_memory.rs) |
| Verify an external result | [External verifier](src/agent_eval/external.rs), [DolphinBench](src/agent_eval/suites/dolphinbench.rs) |
| Check CLI routing | [Commands](src/agent_main.rs) and [integration tests](tests/) |
| Exercise the participant or its grader | [Private Python adapter](participants/dolphinbench/) and [offline import contract](../../docs/evals/DOLPHINBENCH_IMPORT.md) |

The [Cargo defaults](Cargo.toml) retain `legacy` for `memory-eval` and
`memory-perf`. This pulls in `memory_mcp` with `eval-support`, `csv` and
`reqwest`. The isolated path omits those dependencies and starts a separately
built server for native capture. Keep historical profiles and their scores
with the [original evaluator](../../docs/evals/LEGACY_PROFILES.md).

For historical memory-decision comparisons, keep the exact evaluator revision
with the run. The grader hashes the full source of
[`comparison.rs`](src/suites/memory_decisions/comparison.rs), including its
tests. Moving the tests in 3.6.0 changes `comparison_sha256` even though
the comparison rules are unchanged. Preserve prior receipts and hashes.
