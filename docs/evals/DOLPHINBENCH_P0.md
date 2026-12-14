# DolphinBench offline feasibility

2026-12-14 · Engineering evidence only. No official score, paid model, live judge, archive or upload.

The [private participant](../../crates/eval-harness/participants/dolphinbench/participant.py) drives the unmodified upstream Runner with a deterministic script and synthetic data. Only the validation step reads the full release. The separate [external import](DOLPHINBENCH_IMPORT.md) accepts only full evidence bundles. These small histories are ineligible.

## Reproduce

Run from the repository root on macOS with Git, uv and the ordinary local binary. Use an empty disposable directory. Installation, Git and a cold tokenizer cache can require downloads. The script makes no inference requests. Do not supply provider credentials.

```sh
cargo gc build --locked -p memory_mcp --bin memory_mcp
P="$PWD/crates/eval-harness/participants/dolphinbench"
D="$PWD/target/dolphin-p0"
UP="$D/upstream"
mkdir -p "$D"
git init "$UP"
git -C "$UP" remote add origin https://github.com/mem0ai/dolphinbench
git -C "$UP" config remote.origin.promisor true
git -C "$UP" config remote.origin.partialclonefilter blob:none
git -C "$UP" fetch --filter=blob:none --depth=1 origin 81cb6f8405b40a9e76089cef650806a80af06ea2
git -C "$UP" sparse-checkout set --no-cone '/*' '!/results/' '!/website/'
git -C "$UP" checkout --detach 81cb6f8405b40a9e76089cef650806a80af06ea2
uv venv --python 3.13.18 "$D/venv"
PY="$D/venv/bin/python"
uv pip sync --python "$PY" "$P/requirements-p0.txt"
export MEMORY_MCP_BINARY="$PWD/target/debug/memory_mcp"
export PYTHONPATH="$P:$UP" PYTHONDONTWRITEBYTECODE=1
(cd "$P" && "$PY" -m unittest -v test_contract test_grading test_live)
```

For repeat runs reuse the checkout and environment. The live test checks the [pin](DOLPHINBENCH_RELEASE.json), environment, all 637 manifest files, ingestion baselines and upstream construction validator before launching the servers. The checkout must be trusted. The validator imports upstream Python code. Tests use temporary directories and discard private transcripts, controller logs, app state and stores on completion. The printed test metrics contain phase, persona, task, copy milliseconds and server startup milliseconds.

## Observations

* The construction validator reported 11,147 original sessions, 1,500,265 user tokens and 1,920 checks. The participant loader verified 3,400 / 5,011 / 5,128 single-message sessions and 200 tests per persona. A changed history, changed ingestion baseline and missing task each failed preflight on a disposable copy.
* Two synthetic histories used the same subject and different colors. Each had a mixed batch, a correction linked by `based_on` and a no-action turn. Ordinary sources cannot replace projections with `corrects`. A separate probe returned `correction_unavailable`. Both source IDs remained readable. The scripted agent selected the correction and sent the corresponding color in the simulated app.
* The [observer](../../crates/eval-harness/participants/dolphinbench/checkpoint.py) reads one short current source per call. Positive processing evidence can coexist with partial coverage. Pending was observed before completion. Failure, unavailable status, deadline expiry and forced termination fail closed. No settling delay counts as evidence. The [worker](../../crates/memory-mcp/src/memory/projection.rs) handles this source version in the extraction branch. [Publication](../../crates/memory-mcp/src/memory/episode_store/enrichment.rs) commits mention spans and completed status together. This branch schedules no further projection. The experiment establishes source completion only for the tested local writes. It cannot certify unrelated work or other configurations.
* Both servers exited with code zero after stdin EOF. Each closed store contained 33,587,277 logical bytes. Across three local runs twelve copies took about 7–11 ms each and read-only startup through discovery took 174–211 ms. Copy time excludes integrity checks. The debug executable SHA-256 was `1731b165c1039e8dad6f4927e488e60d2dfc2e2dc2aa6e794bcf3cafa7697a59`. These tiny stores give no full-history capacity estimate.
* A fresh Python process verified both checkpoints. Each task opened its own copy. A direct write was denied. Snapshot queries, foreign IDs, reverse order, changed files and swapped receipts exercised isolation. The frozen inventories stayed unchanged. Recovery after an uncertain write stops for reconciliation. Resuming a missing grade reused the saved interaction.
* The [grading tests](../../crates/eval-harness/participants/dolphinbench/test_grading.py) use synthetic judge responses bound to actual grader prompts. They exercise replay and verdict handling. They do not measure judge quality. Every script turn has zero provider tokens and both fixture phases have zero provider charges.

## Limits

Only the short synthetic messages, simulated SMS results and local read/write profile are supported. The probe aborts on incomplete discovery, incomplete evidence or an interrupted ingestion prefix. It does not resume a partial store. Before a larger run, validate long-source pagination, observer throughput, configuration and asset identity, cost accounting and enforced spend limits separately. No production-sized qualification follows from this experiment.
