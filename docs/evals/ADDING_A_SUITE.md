# Adding an agent evaluation suite

The private `memory-agent-eval` binary exercises ordinary v3 stdio servers with synthetic inputs. Its two local suites check integration. They establish neither a benchmark score nor a model comparison. See the [extension contract](../superpowers/specs/2026-12-14-extensible-agent-evaluation-design.md) and [CI scope](../operations/CI.md).

## Run locally

From the repository root, use a fresh output directory for each command. The executable must be a trusted local build. Build the product separately so the evaluator cannot activate product test features.

```sh
cargo gc build -p memory_mcp --bin memory_mcp --locked
cargo gc build -p eval-harness --no-default-features --bin memory-agent-eval --locked
export MEMORY_MCP_BINARY="$PWD/target/debug/memory_mcp"
ev="$PWD/target/debug/memory-agent-eval"
out="$(mktemp -d)"
"$ev" list
"$ev" validate --profile evals/profiles/agent-memory-smoke.json
"$ev" run --profile evals/profiles/agent-lifecycle.json --output "$out/lifecycle"
"$ev" run --profile evals/profiles/agent-memory-smoke.json --output "$out/agent"
"$ev" rescore --input "$out/agent" --output "$out/replay"
cargo gc test -p eval-harness --no-default-features --locked
cargo gc clippy -p eval-harness --no-default-features --all-targets --locked -- -D warnings
```

With a custom Cargo target directory or target triple, use the corresponding binary paths. Standard package defaults retain the historical evaluator. Use `--no-default-features` for the isolated build.

A complete capture writes an incremental `events.jsonl`, canonical `trace.json` and `result.json`. Replay reads the last two files without starting a server. It verifies the trace digest and frozen definitions, then derives a new result with parent digests. Retain the original directory. These hashes detect accidental changes within trusted runs. Never load submissions from untrusted producers. Only synthetic public requests and observations are suitable for recording. No resume or model-provider integration is implied.

Exit 0 means pass for a complete evaluation, or successful capture for a shard. Exit 1 means measured quality failure. Exit 2 means invalid execution or input. Inspect invalid reasons and coverage before interpreting scores. A missing metric cannot pass a gate. A shard has no final verdict.

```sh
profile=evals/profiles/agent-memory-smoke.json
"$ev" run --profile "$profile" --shard 0/2 --output "$out/first"
"$ev" run --profile "$profile" --shard 1/2 --output "$out/second"
"$ev" merge --input "$out/first" --input "$out/second" --output "$out/merged"
```

The sorted (suite, case, trial) position modulo the shard count selects a partition. All partitions must use identical inputs, grants, server and definitions. The sum of observed trial durations must fit the declared budget. Empty partitions and repeated keys are invalid.

## Add an external suite

The second column of `list` is the execution kind. Register an [external verifier](../../crates/eval-harness/src/agent_eval/external.rs) in the shared registry when an upstream runner owns capture and grading. Implement a stable ID and async verification from an input directory to a versioned report. Keep trusted executable selection, evidence checks and reduction in the suite. Follow [DolphinBench](DOLPHINBENCH_IMPORT.md) for a complete example. Use `import --suite ID --input RUN --output NEW_DIR`. The dispatcher refuses native suites and existing output paths. Exit zero attests to successful validation only.

## Add a native case or suite

1. For another case of the existing scripted workflow, add a unique ID, public statement, public query and private expected answer to [synthetic.json](../../crates/eval-harness/src/agent_eval/suites/synthetic.json). Rebuild because the fixture is embedded. The read script receives only the query and its own tool response. Keep answer keys out of tool inputs and reports.
2. For a different workflow, implement [Suite](../../crates/eval-harness/src/agent_eval.rs) in its own module. Follow [lifecycle](../../crates/eval-harness/src/agent_eval/suites/lifecycle.rs) for direct MCP or [agent memory](../../crates/eval-harness/src/agent_eval/suites/agent_memory.rs) for fresh sessions. Decode strict typed config in `cases`, enumerate stable keys and nonzero trial counts. Keep corpus and oracle identity in `identity` and bump the scorer version whenever grading changes.
3. Declare the narrow grants. Use `Trial::call` for direct observations or pass a fresh backend into each `session`. Never prepare answers through storage internals. A valid positive observation may have partial coverage. Absence under a partial search cannot establish a negative fact.
4. Implement deterministic `grade` over recorded events. For custom metrics override `evidence` and `metrics`, and supply a matching `reducer` for non-ratio formulas. Aggregate raw evidence. The default uses one success ratio per valid trial. Gate entries use `suite_id`, `metric` and `hard_floor` in [0, 1].
5. Declare the module and add one definition in `registry()`. Add its own profile in `evals/profiles/` and tests. No shared dispatch branch is necessary. Validate the full selection before starting subprocesses. All new integration targets are discovered automatically.
6. Cover a correct observation, incorrect behavior, invalid infrastructure, an absent required grant, fresh-session isolation, offline replay, and shard equivalence. Confirm the new suite cannot alter existing scores. Check that the CLI and generic metric/report code need no suite-specific change.

Current bounds are 1–86,400 seconds per profile, 60 seconds per trial within that budget, 10,000 trials per run, 16 agent steps per session, a 32-event limit on tool dispatch per trial, 16 discovery continuations and a 1 MiB frame limit. Cleanup has a separate five-second child shutdown bound. Trials run sequentially. There is one attempt per trial. A failed trial stops further execution. Unobserved trials remain in the expected set.
