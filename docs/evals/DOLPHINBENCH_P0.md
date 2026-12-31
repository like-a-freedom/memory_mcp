# DolphinBench offline setup

Use this setup to run the [participant](../../crates/eval-harness/participants/dolphinbench/participant.py)
against the pinned upstream runner. It exercises a synthetic history,
simulated actions and recorded judge fixtures. The [importer](DOLPHINBENCH_IMPORT.md)
requires a separate complete archive. See [evaluation status](README.md)
for agent results.

## Server for new observations

Build the ordinary `memory_mcp` binary from the same checkout as the
participant. The capture scripts read the release from the server's
[package manifest](../../crates/memory-mcp/Cargo.toml). They check the
program name and version before using a store, record the executable
digest and reject a changed binary. Use an unused output directory.
Keep old task grades, model budgets and frozen inputs with their
original revisions. New memory calls use [MCP 2026-07-28](ADDING_A_SUITE.md).
The pinned upstream application runner keeps its own protocol.

In the binding studies, pass the same `--server-sha256` for all arms
of a registered comparison, including the offline report. The owner
study also writes `server.json` before the first store and checks it
against the completed manifest on replay. A comparison that explicitly
uses an older baseline can still pin that executable separately.

### Replay a registered study

Use the controller revision that produced the archive. Replay verifies
the recorded script hashes, so changing only the binary cannot restore
an earlier controller. Use a copy of the private journal and run only
the linked study's `--replay` command.

| Study | Controller revision |
|---|---|
| [Action choice](ACTION_CHOICE.md#reproduction) | `dc91defb` after the registered continuation |
| [First search](FIRST_SEARCH.md) | `c9a1eba3` |
| [Visible binding](VISIBLE_BINDING.md) | `8320c322` |
| [Responsibility](RESPONSIBILITY.md) | `acc92e0c` |
| [Owner first](OWNER_FIRST.md) | `0ae3a111` |

Action-choice replay checks the binary against the digest and version
in the plan. Plans from the original protocol pin the digest and imply
3.5.0. Preparation, execution and resumption require the workspace
release. Replay never authorizes another model call.

## Recall regressions

These checks use the Python standard library (3.11 or newer) and an
ordinary stdio binary. They need no upstream checkout, credentials,
benchmark history or model calls. Start at the workspace root.

```sh
cargo gc test --locked -p memory_mcp --features test-fixtures \
  --test agent_contract -- --test-threads=4
cargo gc build --release --locked -p memory_mcp --bin memory_mcp
export MEMORY_MCP_BINARY="$PWD/target/release/memory_mcp"
(
  cd crates/eval-harness/participants/dolphinbench
  python3 -B -m unittest -v diagnostics.test_run_evidence diagnostics.test_history_live
)
```

The optional product test profile runs the Rust contracts in CI. They
cover alias collisions, namesakes, withdrawal through a chain of
citations, time filters on search and ID reads, and clipped passages.
They also check that a 65th match triggers a disclosure and that the
omitted source stays readable by ID on the same snapshot.

The Python tests also run in the `diagnostics` group below.
[The archive checks](../../crates/eval-harness/participants/dolphinbench/diagnostics/test_run_evidence.py)
reconcile the original 600 attempts with the recorded calls, costs and
missing fact positions. [The live checks](../../crates/eval-harness/participants/dolphinbench/diagnostics/test_history_live.py)
use disposable stores. They compare two page widths, both write orders,
English and Russian quotations, and the same snapshot before and after
the 513th write. A recovered source earns no task credit.

### Longer histories and timing

Run this diagnostic separately with the same `MEMORY_MCP_BINARY`.
Use `--size 600` for the smaller history. The default is 3,000 records.

```sh
(
  cd crates/eval-harness/participants/dolphinbench
  python3 -B -m diagnostics.history_probe --size 3000 --repeats 3
)
```

The JSON report gives the server version and digest. The `citations`
pair changes only the link from the update to its basis. The longer
histories keep the observation dates fixed and vary the write order.
In `last`, both the assignment and the correction arrive after the
routine entries. Ranks start at 1. A null rank means the source was
absent after the last page. Each run also checks both IDs directly and
searches the corresponding observation windows.

Each timing round reads the first page in role, topic, topic, role
order. The report gives elapsed microseconds and the size in bytes of
the compact UTF-8 JSON for `structuredContent`. These measurements have
no pass threshold. Record the machine load when comparing timings.
See the [hypothesis log](DOLPHINBENCH_HYPOTHESES.md#verification)
for the limits of these controls.

## First checkout

Start at the repository root on macOS with Git and uv. Use a fresh
`target/dolphin-p0`. If you have one already, [reuse it](#repeat-the-offline-checks).
Git, installation and a cold tokenizer cache may require downloads.
Leave provider credentials unset.

```sh
(
set -eu
umask 077
P="$PWD/crates/eval-harness/participants/dolphinbench"
D="$PWD/target/dolphin-p0"
UP="$D/upstream"
mkdir -p target
mkdir "$D"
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
)
```

## Repeat the offline checks

Use the default debug paths. The [full import test](../../crates/eval-harness/participants/dolphinbench/test_import_live.py)
starts `target/debug/memory-agent-eval`. The Python checks validate the
[release pin](DOLPHINBENCH_RELEASE.json), environment, manifest, upstream
construction and a synthetic archive. They do not need a model or Azure.

```sh
cargo gc build --locked -p memory_mcp --bin memory_mcp
cargo gc build --locked -p eval-harness --no-default-features --bin memory-agent-eval
D="$PWD/target/dolphin-p0"
P="$PWD/crates/eval-harness/participants/dolphinbench"
PY="$D/venv/bin/python"
export MEMORY_MCP_BINARY="$PWD/target/debug/memory_mcp"
(
  set -eu
  test "$(git -C "$D/upstream" rev-parse HEAD)" = 81cb6f8405b40a9e76089cef650806a80af06ea2
  cd "$P"
  unset DOLPHINBENCH_TEST_CODEX OPENAI_API_KEY AZURE_OPENAI_API_KEY
  export PYTHONPATH="$P:$D/upstream" GIT_NO_LAZY_FETCH=1
  for group in . attribution comparison comparison/recovery diagnostics; do
    "$PY" -B -m unittest discover -s "$group" -v -p 'test_*.py'
  done
)
```

Python 3.13 discovery from the participant root skips the four
implicit namespace directories. Starting in `comparison` also skips
its nested `recovery` tests. Run each group in its own process because
some groups use the same test module names. Use the
[local CLI check](DOLPHINBENCH_LOCAL.md#verification-and-visibility)
for the optional transport tests. Its loopback fixture refuses inference.

On 16 December, 252 tests passed and two skipped by design. Both
[CLI transport tests](DOLPHINBENCH_LOCAL.md#verification-and-visibility)
passed separately with the pinned CLI and a loopback provider that refused
inference. For a shorter lifecycle check, replace the last command inside
the subshell with `"$PY" -B -m unittest -v test_contract test_grading test_live`.

## Initial observations on 14 December

* The construction validator reported 11,147 original sessions, 1,500,265 user tokens and 1,920 checks. The participant loader verified 3,400 / 5,011 / 5,128 single-message sessions and 200 tests per persona. A changed history, changed ingestion baseline and missing task each failed preflight on a disposable copy.
* Two synthetic histories used the same subject and different colors. Each had a mixed batch, a correction linked by `based_on` and a no-action turn. Ordinary sources cannot replace projections with `corrects`. A separate probe returned `correction_unavailable`. Both source IDs remained readable. The scripted agent selected the correction and sent the corresponding color in the simulated app.
* The [observer](../../crates/eval-harness/participants/dolphinbench/checkpoint.py) verifies each stored ID by a current addressed read in v3.1. Partial coverage can coexist with a visible source. Missing content, timeout or forced termination invalidates the checkpoint. [ADR-0091](../adr/0091-observation-mentions.md) removed the earlier mention job and its status.
* Both servers exited with code zero after stdin EOF. Each closed store contained 33,587,277 logical bytes. Across three local runs twelve copies took about 7–11 ms each and read-only startup through discovery took 174–211 ms. Copy time excludes integrity checks. The debug executable SHA-256 was `1731b165c1039e8dad6f4927e488e60d2dfc2e2dc2aa6e794bcf3cafa7697a59`. These tiny stores give no full-history capacity estimate.
* A fresh Python process verified both checkpoints. Each task opened its own copy. A direct write was denied. Snapshot queries, foreign IDs, reverse order, changed files and swapped receipts exercised isolation. The frozen inventories stayed unchanged. Recovery after an uncertain write stops for reconciliation. Resuming a missing grade reused the saved interaction.
* The [grading tests](../../crates/eval-harness/participants/dolphinbench/test_grading.py) use synthetic judge responses bound to actual grader prompts. They exercise replay and verdict handling. They do not measure judge quality. Every script turn has zero provider tokens and both fixture phases have zero provider charges.

## Limits

The initial check covered short synthetic messages and a simulated SMS
app. Interrupted ingestion requires reconciliation. The [later raw-history
checks](DOLPHINBENCH_RESULTS.md#history-integrity) verified long histories
separately. Agent-driven ingestion, upstream judging and full-run billing
remain open.
