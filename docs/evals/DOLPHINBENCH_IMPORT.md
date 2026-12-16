# Importing DolphinBench evidence

The [external suite](../../crates/eval-harness/src/agent_eval/suites/dolphinbench.rs) validates a **completed** run offline. The [release pin](DOLPHINBENCH_RELEASE.json) covers three personas, 13,539 single-message sessions and 600 tasks. A pilot or a partial archive cannot be imported. The small [lifecycle experiment](DOLPHINBENCH_P0.md) exercises the participant separately.

## Run

For a credential-free test, follow the [synthetic round trip](DOLPHINBENCH_P0.md#repeat-the-offline-checks).
The commands below assume a complete archive and an independently trusted receipt.
The [local agent panels](DOLPHINBENCH_LOCAL.md) have a different protocol.

Use the trusted project checkout and the Python environment described in [setup](DOLPHINBENCH_P0.md). The verifier looks only in `target/dolphin-p0/venv` and `target/dolphin-p0/upstream` under that checkout. Keep submissions separate from code, virtual environments and release files. From the project root, set `RUN` to the input directory and `NEW_DIR` to a nonexistent path under an existing parent. Obtain the expected SHA-256 of the receipt from the trusted controller through a separate channel.

```sh
cargo gc build --locked -p eval-harness --no-default-features --bin memory-agent-eval
ev="$PWD/target/debug/memory-agent-eval"
"$ev" list
DOLPHINBENCH_RECEIPT_SHA256="${TRUSTED_RECEIPT_SHA256:?supply the controller pin}" \
  "$ev" import --suite dolphinbench --input "${RUN:?}" --output "${NEW_DIR:?}"
```

Exit 0 means the evidence validated. Exit 2 means invalid input or infrastructure failure. An existing output is refused. Re-import into another directory to reproduce the report. Native rescore, merge, profiles, shards and release gates do not apply.

## Controller contract v1

The input directory supplies three regular files. The [verifier](../../crates/eval-harness/participants/dolphinbench/verify_import.py) opens them without following final links and verifies private snapshots. It never extracts executable content or imports from the run directory. The trusted local Python interpreter runs in isolated mode with a minimal environment and a ten-minute timeout. Keep these files private.

| File | Contents |
| --- | --- |
| `submission.zip` | Unchanged upstream archive with root members `ingestion.json` and `tests.json`. Both phases require dated prompts and explicit `app_calls`, including empty lists. Upstream ZIP limits apply. |
| `receipt.json` | UTF-8 controller receipt, at most 64 KiB. Its raw bytes must match the independent pin. |
| `ledger.jsonl` | One controller record per archive interaction, ingestion first, in archive order. Limit 1 GiB and 16 MiB per line. Each record includes the original app log entries as JSON objects in order, preserving duplicates. |

The receipt has `schema_version` equal to `dolphinbench-controller/v1`, `kind` equal to `synthetic` or `participant`, a unique `run_id`, `participant_sha256` for the frozen agent configuration, `release_sha256` for the release manifest, raw `archive_sha256` and `ledger_sha256`, and `checkpoints` keyed by persona. Run and clone IDs and all digests use 64 lowercase hex characters. Each checkpoint records the pinned `history_sha256`, distinct closed inventory digest `store_sha256`, `status` of `drained` and `shutdown` of `clean`.

Each ledger record contains `run_id`, `phase` (ingestion or tests), `persona`, `id` (six or three digits), `row_sha256`, `app_log`, `clone` and `usd`. Hash the final exported row including grading with SHA-256 of UTF-8 Python `json.dumps(row, sort_keys=True, separators=(",", ":"), ensure_ascii=True, allow_nan=False)`. The same encoding binds action and grade digests. Native memory calls stay in the conversation. App names and arguments match the transcript and logged results match the submitted app evidence.

For ingestion, `clone` is null. Each test needs a fresh clone `id`, identical `base_before` and `base_after` matching that persona's store digest, and `grants` equal to `["memory:read"]`. The cost object contains four disjoint finite nonnegative USD amounts for `agent`, `memory`, `retries` and `background`. Attribute each charge once, including any final background work. Their decimal sums must match the archived phase totals. Exclude grading and infrastructure.

The controller attests to actual process isolation, binary and model identity, and billing completeness. Import checks consistency against its pinned records. It cannot reconstruct an unobserved payment or prove an operator supplied an authentic receipt. Computing a new trust pin from an untrusted submission defeats this boundary.

## Report and verification

The verifier runs upstream release, ZIP and submission validation, then replays recorded judge prompts for each task using the original grader. Rust authenticates the receipt snapshot, checks the release, validator, task set, durations, phase counts, costs and totals, then writes `result.json` with schema `dolphinbench-import/v1`. Every row includes persona, test ID, task verdict, duration and evidence digests. Accuracy is a fraction overall and by persona. Phase totals, medians in milliseconds and USD are separate. The product verdict stays null. Synthetic results are for integration testing only.

Fast Rust fixtures run in the isolated Cargo suite. The [full round trip](../../crates/eval-harness/participants/dolphinbench/test_import_live.py) requires the local release and built CLI. It generates synthetic traces locally, including a recorded judge response, and checks reproducibility, overwrite refusal, tampering and missing evidence. It does not run a model or submit results.

```sh
P="$PWD/crates/eval-harness/participants/dolphinbench"
D="$PWD/target/dolphin-p0"
(cd "$P" && PYTHONDONTWRITEBYTECODE=1 "$D/venv/bin/python" -m unittest -v test_import test_import_live)
```
