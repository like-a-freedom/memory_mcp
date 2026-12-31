# Run or extend the v3 evaluator

Use a **native suite** when the evaluator owns the MCP sessions and scores
recorded observations. Use an **external verifier** when a benchmark owns
the runner and grading. Both register in [one place](../../crates/eval-harness/src/agent_eval.rs).
The [extension contract](../superpowers/specs/2026-12-14-extensible-agent-evaluation-design.md)
defines the boundary. See [current results](README.md) and [CI scope](../operations/CI.md).

Current v3 runs use [MCP 2026-07-28](https://modelcontextprotocol.io/specification/2026-07-28/basic/versioning)
over stdio. The native runner and the DolphinBench memory participant call
`server/discover` first. Every request carries version, client identity and
capabilities in `params._meta`. Each grant has a private, zero-TTL catalog.
An incompatible peer invalidates the run before the first write. Keep
archived runners and traces paired with their original protocol.

## Run locally

Start at the repository root with a trusted server. Build it separately
to keep test features out of the product. Use a fresh path for each output.
Choose just the command for the changed workflow. One lifecycle trial is
enough to check the live transport. Use the full target list only for a
release or an explicit suite audit.

```sh
cargo gc build -p memory_mcp --bin memory_mcp --locked
cargo gc build -p eval-harness --no-default-features --bin memory-agent-eval --locked
export MEMORY_MCP_BINARY="$PWD/target/debug/memory_mcp"
ev="$PWD/target/debug/memory-agent-eval"
out="$(mktemp -d)"
"$ev" list
"$ev" validate --profile evals/profiles/agent-lifecycle.json
"$ev" validate --profile evals/profiles/agent-memory-smoke.json
"$ev" run --profile evals/profiles/agent-lifecycle.json --output "$out/lifecycle"
"$ev" run --profile evals/profiles/agent-memory-smoke.json --output "$out/agent"
"$ev" rescore --input "$out/agent" --output "$out/replay"
cargo gc test -p eval-harness --no-default-features --locked
cargo gc clippy -p eval-harness --no-default-features --all-targets --locked -- -D warnings
```

Adjust the binary paths if you use a custom target directory or triple.
Only native capture and live integration checks need `MEMORY_MCP_BINARY`.
`list`, `validate`, `rescore` and `merge` work without a running server.
The [example profile](../../evals/profiles/agent-memory-smoke.json) is v2
and targets v3 tools. Legacy profiles use a different runner.

## Read and replay a capture

Keep `events.jsonl` (incremental log), `trace.json` (canonical observations)
and `result.json` together. Replay verifies the last two files against their
digests and frozen definitions, then writes a new result with parent digests.
Use trusted synthetic inputs. Digests detect edits but cannot establish authorship.

| Exit | Native command | External import |
| --- | --- | --- |
| 0 | Valid selection, passing run or captured shard | Evidence verified, even if some tasks failed |
| 1 | A valid measurement missed a quality threshold | No product threshold applies |
| 2 | Invalid input, execution or evidence | Invalid input, execution or evidence |

Check coverage and invalid reasons before using a metric. Missing metrics
cannot satisfy a gate. A shard has no final verdict. To verify the split,
continue in the shell above.

```sh
profile=evals/profiles/agent-memory-smoke.json
"$ev" run --profile "$profile" --shard 0/2 --output "$out/first"
"$ev" run --profile "$profile" --shard 1/2 --output "$out/second"
"$ev" merge --input "$out/first" --input "$out/second" --output "$out/merged"
```

The sorted (suite, case, trial) position modulo the shard count selects a partition. All partitions must use identical inputs, grants, server and definitions. The sum of observed trial durations must fit the declared budget. Empty partitions and repeated keys are invalid.

## Add an external suite

1. Implement [the verifier](../../crates/eval-harness/src/agent_eval/external.rs)
   for a stable suite ID. Validate the input directory and return a versioned
   report. Keep trusted executable selection, evidence checks and score
   aggregation in the suite.
2. Register it as `external`. Check `list` and test valid failures separately
   from invalid evidence. Follow [DolphinBench](DOLPHINBENCH_IMPORT.md) for
   input files, trust pins and replay.
3. Run `import --suite ID --input RUN --output NEW_DIR`. The dispatcher
   rejects native suites and existing output paths.

## Add a native case or suite

1. For another case of the existing scripted workflow, add a unique ID, public statement, public query and private expected answer to [synthetic.json](../../crates/eval-harness/src/agent_eval/suites/synthetic.json). Rebuild because the fixture is embedded. The read script receives only the query and its own tool response. Keep answer keys out of tool inputs and reports.
2. For a different workflow, implement [Suite](../../crates/eval-harness/src/agent_eval.rs) in its own module. Follow [lifecycle](../../crates/eval-harness/src/agent_eval/suites/lifecycle.rs) for direct MCP or [agent memory](../../crates/eval-harness/src/agent_eval/suites/agent_memory.rs) for fresh sessions. Decode strict typed config in `cases`, enumerate stable keys and nonzero trial counts. Keep corpus and oracle identity in `identity` and bump the scorer version whenever grading changes.
3. Declare the narrow grants. Use `Trial::call` for direct observations or pass a fresh backend into each `session`. Never prepare answers through storage internals. A valid positive observation may have partial coverage. Absence under a partial search cannot establish a negative fact.
4. Implement deterministic `grade` over recorded events. For custom metrics override `evidence` and `metrics`, and supply a matching `reducer` for non-ratio formulas. Aggregate raw evidence. The default uses one success ratio per valid trial. Gate entries use `suite_id`, `metric` and `hard_floor` in [0, 1].
5. Declare the module and add one definition in `registry()`. Add its own profile in `evals/profiles/` and tests. No shared dispatch branch is necessary. Validate the full selection before starting subprocesses. All new integration targets are discovered automatically.
6. Cover a correct observation, incorrect behavior, invalid infrastructure, an absent required grant, fresh-session isolation, offline replay, and shard equivalence. Confirm the new suite cannot alter existing scores. Check that the CLI and generic metric/report code need no suite-specific change.

## Execution limits

| Resource | Bound |
| --- | --- |
| Profile | 1–86,400 seconds, up to 10,000 trials |
| Trial | 60 seconds within the profile budget, up to 32 tool events |
| Agent session | 16 steps |
| Transport | 16 discovery continuations, 1 MiB per frame |
| Child shutdown | Separate five-second deadline |

Trials run sequentially, once each. A capture failure stops the run.
Unobserved trials stay in the expected set.
