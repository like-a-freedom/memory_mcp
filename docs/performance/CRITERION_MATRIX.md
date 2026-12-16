# Criterion benchmark matrix

Run Criterion through the [manual workflow](../operations/CI.md#extended-evaluations)
or the commands below. The targets need `bench` and the default `legacy`
feature. Keep host and fixture revisions fixed when comparing timings.
Check [current correctness tests](../../README.md#testing) separately.
The original [evaluation profiles](../evals/LEGACY_PROFILES.md) use the old contract.

| Target | Scope | Required inputs | Command |
|---|---|---|---|
| `pipeline` | ingest, extract, retrieval, metric overhead | embedded test DB | `make bench-cpu` |
| `contention` | 1/2/4 concurrent clients | embedded test DB | `make bench-cpu` |
| `ner_cpu` | regex, Anno, Anno-ONNX, GLiNER, VAGO | all local model fixtures | `MEMORY_MCP_BENCH_REQUIRE_FIXTURES=1 cargo bench -p eval-harness --features eval-harness/bench --bench ner_cpu` |
| `ner_metal` | Apple Silicon production path | macOS arm64 and local Metal/model assets | `make bench-metal` |

`make bench-check` only compiles targets. The manual CPU job always runs
`make bench-cpu-core`. It runs `ner_cpu` only when
`crates/memory-mcp/tests/models/ner` exists, and that invocation sets
`MEMORY_MCP_BENCH_REQUIRE_FIXTURES=1` — so on a fixture-equipped host a
missing or failing model smoke probe fails the job, while a fixture-less CI
runner prints a skip message and stays green. Record commit, profile, fixture
revisions, host, and Criterion output under the run artifact when publishing a
comparison.
