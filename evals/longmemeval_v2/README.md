# LongMemEval-V2 Adapter

> Official LongMemEval-V2 adapter contract for `memory_mcp`.

## Pinned revisions

```text
LongMemEval-V2 repository commit:
  ef67f10aacd9080c75aeb2dd527a0af25dc26f1b

Hugging Face dataset revision:
  f152293e235517d504809563c833d7190b8c713b
```

The previous adapter-smoke pin was `6f020ac2fc3275e46c706d3406e02c3ed79b7be2`. The current
pin passes only an opaque invocation ID in backend query context. The
dataset revision is retained. See the [upstream change](https://github.com/xiaowu0162/LongMemEval-V2/commit/ef67f10aacd9080c75aeb2dd527a0af25dc26f1b).

The local smoke exercises the adapter only. Official scoring still
requires the adapter to be registered in the upstream process before
configuration is loaded, as well as a frozen dataset cohort, storage
isolation, and the approved reader and judge configuration.

To run the upstream harness directly, put its pinned checkout on `PYTHONPATH`
and activate an environment with the upstream dependencies. The launcher
verifies the checkout, registers `memory_type=memory_mcp`, and forwards all
remaining arguments to `evaluation/harness.py`. Relative input paths resolve
from the caller's working directory. The caller supplies the dataset files
and verifies them against the registered dataset revision. To see the upstream options, run
`bash evals/longmemeval_v2/run_pinned.sh --upstream --help`.

The instrumented build and scoring entry points also verify the imported
checkout against `pins.env` before opening the dataset and record the commit
and imported source hashes in `upstream-identity.json`. The two-domain
leaderboard package checks the fixed Qwen3.5-9B reader, GPT-5.2 judge and
coverage for the selected tier. The Codex CLI agent workflow has its own
operation and word limits. Its scores describe that workflow.
[Pinned leaderboard validation](https://github.com/xiaowu0162/LongMemEval-V2/blob/ef67f10aacd9080c75aeb2dd527a0af25dc26f1b/leaderboard/README.md#step-1-build-one-operating-point)

## Backend interface

The adapter implements the official memory backend interface:

```python
class MemoryMcpBackend:
    def insert(self, trajectory):
        ...

    def query(self, query, query_image=None):
        ...
```

The adapter invokes the existing public `ingest`/inline `extract` and
`assemble_context` surfaces or the protocol-agnostic equivalents. It does not
seed facts directly because that would bypass memory formation and invalidate
the benchmark.

## Coverage

- **Text-capable Small tier:** run only examples whose trajectory and query do
  not require image understanding. Report coverage and never label the subset
  as the full benchmark.
- **Full Small tier:** remains unsupported until image content and
  `query_image` have an explicit representation, retrieval, and evaluation
  design.
- **Medium tier:** run only after Small passes capacity, ingest-time, and
  query-latency budgets.

LongMemEval-V2 reports five abilities separately:

- static state recall;
- dynamic state tracking;
- workflow knowledge;
- environment gotchas;
- premise awareness.

## Current local development qualification

The [November27–28 quality report](../../docs/evals/MEMORY_QUALITY_FOLLOWUP_2026-11-27.md)
separates restored source sufficiency from reader performance. The frozen
whole-item development capture is49/56 strict FAIL, despite56/56 source/proof
binding. Its conditional full7 reader capture was not activated. The subsequent
raw-only item contract was measured once:41/56 strict,3 gains/11 losses against
the previous49/56; it is rejected. Both captures have56/56 source/proof binding.
These are local diagnostic
results, not official LongMemEval-V2 aggregate scores.

Replay saved grades with no model/server/product binary:

```sh
python3 -B evals/longmemeval_v2/results/2026-11-27-source-item-qualification/replay_capture.py
```

Archived scorers own their historical captures. Live protocol changes never
reinterpret old grades, alter frozen labels or authorize repeat-until-green.
Research/model captures for this work run only on native local Apple Silicon;
deterministic tests remain provider-neutral and portable.

Native POSIX coordinators have an outer watchdog CLI:

```sh
python3 -B -m evals.longmemeval_v2.process_deadline --seconds 1800 \
  --receipt /absolute/new-outer-terminal.json -- python3 /absolute/new-registered-coordinator.py
```

Validation, model loading, capture and normal cleanup must all be inside that
command. Its owned runtime must inherit the process group: do not use
`setsid`, `start_new_session=True` or a preexisting external server inside the
supervised command. The watchdog kills that owned group on timeout and normal
coordinator exit, reaps the child with at most5s cleanup grace, preserves nonzero
exit codes and refuses to overwrite a receipt. It does not manage detached or
external processes. Four synthetic lifecycle controls cover blocked validation,
owned runtime release on deadline/normal exit and nonzero completion; no model
is needed. This optional native POSIX adapter does not replace portable reader
grading/tests. The archived28-Nov coordinator predates this watchdog and must
not be used as a live launcher; a future candidate requires new registration
and a coordinator satisfying this ownership contract.

## Limitations

Do not copy an external leaderboard percentage into the release gate. Compare
the same pinned harness before/after and publish limitations. A text-only
LongMemEval-V2 subset is **not** the full benchmark.

## Python isolation

Python dependencies remain isolated from the Rust runtime. The adapter runs
out-of-process and communicates via the public MCP/CLI surface.

Run the adapter tests from this repository's root with the pinned upstream
checkout and its Python dependencies available. Passing the test file paths
preserves the package names required by relative imports. The native binary
enables the six store and restore integration cases.

```sh
PYTHONPATH="$PWD:$upstream" LONGMEMEVAL_V2_RESTORE_SMOKE_BINARY="$binary" \
  python -m unittest evals/longmemeval_v2/test_*.py
```

## Verify the upstream query contract

Check out the repository at the commit above. In a Python environment with
the upstream requirements and `httpx` installed, run its privacy tests
from the pinned checkout. The registry imports backends that require
`httpx` directly.

```sh
PYTHONPATH="$upstream" python -m unittest discover \
  -s "$upstream/tests" -p test_query_privacy.py
```

On native Apple Silicon, the seven upstream privacy tests, the four
adapter tests, and the local CLI integration smoke passed. Importing the
adapter alongside the actual pinned registry also resolved
`memory_type=memory_mcp` and exposed only the opaque invocation ID in query
context.

## Independent reads

CLI calls have a finite `cli_timeout_seconds` configuration (default 1,800
seconds; positive finite numeric values only). A timeout raises an execution
error and kills/reaps the CLI child; it does not become an empty memory result.
The conservative default exceeds the roughly 991-second maximum observed in
the frozen seven-case capture. It is a per-command bound, not a whole-run
deadline, and does not bound snapshot copying. Whole-run deadline propagation
is described in the [simplification spec](../../docs/superpowers/specs/2026-11-26-eval-harness-simplification-design.md).

Each query copies the configured store while the adapter holds its store lock.
The product reads and updates access counters in the temporary copy, which is
removed at the end of the query. This prevents one question's reads from
changing the next question's ranking inputs. The pinned upstream smoke tested
two questions in both orders after restoring the same snapshot. A native
retry smoke verified that restarting the adapter and replaying the same input
preserves the retrieved context.

`stats.query_copy_time_secs` and `stats.query_cli_time_secs` separately record
snapshot copying and the complete CLI process lifetime, including startup,
query and shutdown. These are cumulative stage sums across workers, not
elapsed wall time; they must not be added to wall time or interpreted as
query-only latency. Stage counters retain elapsed time on failures. The
existing `query_time_secs` counts successful query calls and includes copy time.

Snapshot copy time is included in query time. Budget the store size, extra
disk space and copy throughput before official scoring. Snapshot isolation
controls persisted read effects. Separately qualify the product clock and
the complete input and scorer configuration. A successful no-hit read
returns an empty list. A malformed or blank context item fails explicitly.
A failed ingest stops before extraction. A read enters the successful query
count and duration only after the entire result has passed validation.

## Small dataset preflight

The [expected hashes](dataset-small.sha256) are from the pinned release.
The question and Small haystack files matched their expected SHA-256
values in a fresh download. The question IDs match the haystack keys
exactly. All 240 web questions share one ordered 100-trajectory haystack.
All 211 enterprise questions share a different ordered 100-trajectory
haystack. Of those questions, 225 web and 197 enterprise have a null
`image` field. They require per-question evidence adjudication before
inclusion in the text-capable cohort. [Pinned schema](https://huggingface.co/datasets/xiaowu0162/longmemeval-v2/blob/f152293e235517d504809563c833d7190b8c713b/SCHEMA.md)

A synthetic single-question build also passed through the pinned
`evaluation/harness.py` with the adapter registered in-process and
`--save-memory --skip-evaluation`. The first restore failed after the original store was moved. The adapter
now snapshots the quiescent embedded store and restores into a fresh private
working directory. The pinned upstream save/restore smoke passed on Apple
Silicon after moving the original store, using the expected retrieved fact
as its oracle. An existing destination is refused and the snapshot can be
loaded independently of the original storage path.

To repeat the optional upstream smoke, point `PYTHONPATH` at the pinned
upstream checkout and this repository, and set
`LONGMEMEVAL_V2_RESTORE_SMOKE_BINARY` to the native product binary. Run
`python -m unittest evals.longmemeval_v2.test_upstream_restore` with the
upstream test requirements available.

For a build-only run with a shared ordered haystack, use the same pinned
checkout and a fresh output directory:

```bash
python -m evals.longmemeval_v2.build_preflight --domain web \
  --questions /path/to/questions.json --haystack /path/to/haystack.json \
  --trajectories /path/to/trajectories.json --binary target/debug/memory_mcp \
  --output /path/to/new-output
```

The runner writes `build-coverage.json` with all selected question IDs.
A failed product ingest or extract returns exit code 1 and attributes the
aborted build to every dependent question. A successful snapshot returns 0.
Both outcomes report zero scored cases and unavailable official metrics.
Invalid inputs and other execution errors surface directly. The preflight
uses no scorer, credentials, or retry.

Pass `--formation-method ordered-segments-v1` to exercise bounded
memory formation. This method uses public ingest and extract for each
segment in order. It prefers boundaries between states and splits an
oversized state at a UTF-8 scalar boundary. Concatenating the segment
bodies reproduces the canonical trajectory byte for byte. The source ID
includes the whole trajectory digest, method version and segment ordinal.
The method forms multiple episodes when required, so cross-segment
extraction and answer quality must be evaluated for this method separately.
The default `whole-trajectory-v1` remains available for comparison. Build
receipts and saved configuration record the selected method.

Streaming the pinned trajectories verified the third file hash and
resolved the 200 distinct Small trajectory IDs. The current JSON
serialization reaches 7,600,069 bytes for one trajectory. In total,
53 trajectories exceed the native Apple Silicon process argument
budget of 1,048,576 bytes on content alone. A synthetic argument of the
maximum size was rejected by macOS with `E2BIG`. The adapter now sends
the complete UTF-8 body via `ingest --content-stdin` with an 8 MiB limit.
It requires an explicit dedicated embedded store and disables embeddings
in an allowlisted subprocess environment. A digest of canonical JSON and
the undated-trajectory surrogate `2000-01-01T00:00:00Z` form the input
identity across retries. The longest pinned trajectory (7,600,069 bytes) reached durable ingest on
native Apple Silicon. The subsequent extract refused the whole input at
the default Anno limit of 1,048,576 bytes. The adapter keeps this failure
visible and preserves the product limit. In a synthetic test of the
actual upstream harness, the same class of failure aborted a shared build
for two questions before a snapshot, prompt rows or score were emitted.
The pinned upstream build-only runner saved the real largest trajectory
with `ordered-segments-v1` on Apple Silicon. Eight segments reproduced
all 7,600,069 canonical bytes, with a maximum segment of 1,039,593 bytes.
The isolated debug-binary run took 198.4 seconds end to end, including
upstream startup and snapshot creation. It scored zero questions.
To reproduce, verify the three dataset hashes, select the largest
canonical serialization among the Small haystack IDs, and pass it as the
sole trajectory in a fresh one-question build preflight with that method.
[Native aggregate](dataset-small-native-preflight.json)

## Local scored Small web subset

See the [native baseline report](../../docs/evals/LONGMEMEVAL_V2_SMALL_WEB_BASELINE.md)
for both scored passes and their independent coverage receipts.

The [B5 recheck](results/2026-11-25-b5-recheck/RECHECK.md) recorded 1/7
exact matches and one complete reviewed source span under its original reader
protocol. The subsequent paired [post-C3 recheck](results/2026-11-25-c3-final-query-fix/RECHECK.md)
replayed the same seven B5 and C3 contexts with identical concise-answer
instructions and local standalone MLX-LM; its pinned scorer recorded 1/7 for
B5 and 3/7 for C3, while the supplemental strict list metric was 0/4 and 2/4.
Because the paired reader prompt was adapted, this is a diagnostic comparison,
not an official full LongMemEval result. One accepted answer includes an
unsupported extra option, and the false-premise cases remain wrong. Treat the
outcomes as small-sample evidence, not proof of general quality or latency
improvement.

[The frozen manifest](small-web-text-cohort.json) registers seven questions
backed by three complete accessibility-tree observations. Each entry gives
the trajectory, state, line range and span hash. The staging command checks
the three pinned dataset hashes and retains the complete ordered 100-trajectory
web haystack. It emits coverage for all 451 question IDs by domain, type and
exclusion reason. The selection covers these audited UI behaviors and has
limited ability and environment breadth.

Run with `PYTHONPATH` pointing to the pinned upstream checkout and this
repository. Use fresh private output directories for each command.

```bash
python -m evals.longmemeval_v2.text_cohort \
  --dataset "$DATASET" --manifest evals/longmemeval_v2/small-web-text-cohort.json \
  --output "$COHORT"
python -m evals.longmemeval_v2.build_preflight --domain web \
  --formation-method ordered-segments-v1 \
  --questions "$COHORT/questions.json" --haystack "$COHORT/haystack.json" \
  --trajectories "$COHORT/trajectories.json" --binary "$NATIVE_BINARY" \
  --output "$BUILD"
HF_HUB_OFFLINE=1 TRANSFORMERS_OFFLINE=1 python -m evals.longmemeval_v2.scored_coverage \
  --domain web --questions "$COHORT/questions.json" --haystack "$COHORT/haystack.json" \
  --trajectories "$COHORT/trajectories.json" --memory-state "$BUILD/memory_state" \
  --reader-url "$READER_URL" --reader-model "$READER_MODEL" \
  --judge-url "$JUDGE_URL" --judge-model "$JUDGE_MODEL" --output "$SCORES" \
  --prompt-workers 3
```

Both endpoints must use explicit loopback HTTP addresses and implement
the OpenAI Chat Completions protocol. A standalone MLX-LM server on Apple
Silicon is one option. For the recorded Apple Silicon profile, run one
instance per model with the same flags and distinct ports.

The reviewed-span coverage check is a separate deterministic, provider-free
step. It verifies each frozen source span's hash against the staged
trajectories and checks for the complete span inside an individual saved text
context item; it does not require the reader or judge to run.

```bash
python -m evals.longmemeval_v2.reviewed_span_coverage \
  --cohort evals/longmemeval_v2/small-web-text-cohort.json \
  --trajectories "$COHORT/trajectories.json" \
  --per-question "$SCORES/per_question.jsonl" \
  --output "$SCORES/reviewed-span-coverage.json"
```

```bash
HF_HUB_OFFLINE=1 mlx_lm.server --host 127.0.0.1 --port 18767 \
  --model "$READER_WEIGHTS" --temp 0 --chat-template-args '{"enable_thinking":false}'
HF_HUB_OFFLINE=1 mlx_lm.server --host 127.0.0.1 --port 18766 \
  --model "$JUDGE_WEIGHTS" --temp 0 --chat-template-args '{"enable_thinking":false}'
```

For these servers, use the model path passed to each server as its model ID
and append `/v1` to each base URL. Other local runners can supply their own
model IDs and compatible endpoints.

Before scoring, install the matching Torch and Torchvision versions and
stage the pinned upstream Qwen3.5‑9B processor assets in
an isolated `HF_HOME` cache and set its offline `refs/main` to the recorded
revision in the [native run profile](small-web-native-profile.json). The Qwen processor measures input context. Reader and judge
inference use the separately configured models. With that environment,
set `HF_HOME` explicitly and check processor availability before launching a
full-store read. The `scored_coverage.py` runner now performs this check before
calling the upstream harness; a missing processor is recorded as
`preflight_error` for every selected case, before any memory query starts.
This avoids spending the full-store read time on a run that cannot tokenize
its prompts.

```bash
MEMORY_LME_HF_HOME=/absolute/path/to/staged-hf-home
LONGMEMEVAL_UPSTREAM=/absolute/path/to/pinned/LongMemEval-V2
MEMORY_MCP_ROOT=/absolute/path/to/memory_mcp
MEMORY_LME_PYTHON=/absolute/path/to/scorer-venv/bin/python
HF_HOME="$MEMORY_LME_HF_HOME" HF_HUB_OFFLINE=1 TRANSFORMERS_OFFLINE=1 \
  PYTHONPATH="$LONGMEMEVAL_UPSTREAM:$MEMORY_MCP_ROOT" \
  "$MEMORY_LME_PYTHON" -c \
  'from evaluation.harness import get_memory_context_processor; get_memory_context_processor()'
```

Each prompt worker reads a private copy of the saved store. Upstream
restores the original question order before sending requests to the
reader. Choose a worker count that fits available CPU, disk and RAM.
The CLI defaults to one worker.

The observer leaves upstream reader prompts, scoring, fallback behavior
and artifacts intact. Its `score-coverage.json` records reader and judge
errors or timeouts, partial rows and the full selection denominator. The
`cases` field gives the first failing stage as the case status. The
`failures` field lists every observed stage failure for each affected case.
If upstream scores a fallback, its row remains in the native count and the
coverage calculation excludes it. If scoring aborts, the incomplete
suffix remains unscored. In coverage schema v2, `selected_cohort_aggregate_status`
is `verified` only when every selected question has a numeric zero or one and
the upstream count and mean agree with those rows. This single-domain runner
leaves `official_metrics_status` at `unavailable`. Older v1 receipts used
`emitted` to indicate the presence of the native aggregate file. Treat
`prompt_rows.jsonl`, `per_question.jsonl`, and `reader_outputs.jsonl` as
private benchmark artifacts. The observer incrementally writes
`reader_outputs.jsonl` after each reader response so a later judge/scorer
abort does not discard completed answers. It stores question IDs, prompt and
memory-context digests, response status, raw reader answers and usage without
copying prompts or memory contexts.


### Experimental intent-bound reader qualification

`source-query-intent-v9` is an opt-in experimental participant, not a qualified
production reader. It registers two actual requests per case: source-free semantic
selection and source binding, sharing a60s deadline. Selection uses a source-free
JSON-schema enum of all58 operator/traversal alternatives; direct facts use the
direct/null alternative. Traversal wire names explicitly distinguish ordinary
shallow members,literal direct children and requested recursive depth-first order.
The source adapter realizes semantic members from all matching delivered source
representations; it cannot change the selected meaning or use expected answers.
Malformed output is rejected rather than repaired.

`reader_replay --output <retained-run>` verifies archived module/input identities
and recomputes strict value,intent,source,proof,ordering,no-loss and complete request
accounting gates without model calls,MLX,LM Studio or provider credentials. Old
archives execute their own pinned protocol code. A12/19-case development pilot is
never independent evidence of memory benefit. Only full68 unchanged strict/no-loss
qualification admits frozen full-history evaluation. Failed candidates and startup
failures remain retained with complete denominators; see dated result READMEs.

Optional native captures require a working local Python environment with MLX;
registration/model-bundle hashes and an outer process watchdog are mandatory.
The present empirical scope is Apple Silicon only; portable deterministic tests
and archived replay do not depend on that native adapter.


### Factorized intent participant v11 (qualified on exposed full68)

The source-free selector declares operation, target, skipping and traversal as
independent fields; a target role cannot silently authorize skipping. All58
semantic alternatives remain available in every request. Old compound selector
payloads are rejected, canonical execution and strict grades are unchanged.
Native validation is restricted to local Apple Silicon. The23-case preregistered
pilot includes all4 v9 full68 regressions; passing it is necessary, insufficient
for qualification. Full68 must preserve the original49 successes and both ordered
controls, complete all136 actual request lifecycles, and satisfy every strict
source/proof criterion. These exposed development sets do not establish general
memory benefit or independently qualify C2. See the dated result folders for
terminal evidence, including infrastructure failures before any inference.


V10's retained pilot failed20/23; v11 operation-first pilot passed23/23 followed
by full68 strict/source/proof68/68,all49old successes retained,136successful calls.
This admits full-history evaluation but does not establish independent memory
benefit. `presented_reader` adds an observed original-task presentation after the
unchanged core reader,with a shared60s case deadline and separate exact request
journals. Joint grades require both structured correctness and registered boxed/
comma-list/English-number presentation; final wording cannot rescue a wrong query
or turn UNKNOWN into an evidence-backed absence. The dedicated full7 registration
and archived drivers live in results/2026-11-29-full-history-presented-v1.


### Historical source-binding-only v12 candidate

The historical v12 participant keeps v11 question-only semantic selection and emits only scope/anchor bindings for structural reads. Operation/traversal are injected from the actual recorded selector. The executor derives matching provenance rather than asking the model to select an evidence subset. Source-only observed-region descriptions separate whole-parent closure from visibly terminated local action runs. Incomplete repeated scopes cannot be excluded merely because the visible part lacks a discriminator.

This candidate is not qualified by its portable tests. The previous v11 exposed full68 PASS and original-task full7 FAIL1/7 remain retained. V12 requires a newly frozen23case pilot, unchanged68 strict/no-loss qualification and separately observed full7 presentation. No remote inference or LM Studio service is used; portable tests and archive replay need neither model weights nor an inference provider.


## Source-binding continuation —29 November 2026

Question-only semantic selection is separate from source binding. Current v21 uses source-derived local region IDs, observation ancestry and operation-specific reference/cardinality guidance. Runtime resolves actual delivered scopes, checks every matching occurrence and preserves UNKNOWN for incomplete/conflicting evidence. It never repairs a choice from gold.

Actual v21 pilot24/24 and full68/68 preserve all49prior successes. The original seven histories now yield value/source/proof/presentation7/7, extended semantic strict7/7, and original exact-query strict4/7 on identical outputs. Always report both strict criteria. Source-only extent alternatives change exact-query acceptance; original questions/value/proof labels and query alternatives are retained. All21full7calls succeeded. Compact JSON retains the complete region catalog and saves19.26% binder prompt tokens against v20 (91549→73917); total97396→79764tokens. Outer266.898→284.328s does not establish acceleration. Portable476tests/11skips and optimized62pass; no general speedup or independent memory benefit is claimed.

See [qualification report and measured next actions](../../docs/evals/SOURCE_BINDING_QUALIFICATION_2026-11-29.md). This is an exposed source-navigation development diagnostic, not the official benchmark score. All rejected participants remain archived; no LM Studio service or remote inference was used.
