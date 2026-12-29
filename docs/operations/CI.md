# CI and releases

## v3 evaluation scope

The [Linux quality job](https://github.com/like-a-freedom/memory_mcp/actions/runs/49712684576/job/153136804462)
builds the default stdio server and passes its path in
`MEMORY_MCP_BINARY` to the [isolated evaluator](../evals/ADDING_A_SUITE.md).
It formats, lints and tests the evaluator with the legacy feature disabled.
Synthetic sessions exercise the live MCP contract. Rust fixtures check the
DolphinBench importer, including invalid evidence. The [Python round trip](../evals/DOLPHINBENCH_IMPORT.md)
requires a separate pinned checkout. CI runs no actor or judge.

See [evaluation status](../evals/README.md) for measured outcomes. The
[manual workflow](#extended-evaluations) retains the v2 profiles. Product
tests that use `eval-support` still run in CI under [ADR-0090](../adr/0090-v3-release-boundary.md).

## Remote database checks

The [compatibility job](../../.github/workflows/ci.yml) starts SurrealDB
**4.1.5** on loopback. `MEMORY_SURREALDB_EXPECTED_VERSION` comes from the
matrix. An authenticated query checks the server version before the results
can qualify a build.

| Selection | What it exercises |
| --- | --- |
| [Remote compatibility](../../crates/memory-mcp/tests/surrealdb_remote_compat.rs) | Catalog migration and recovery, re-embedding, HTTP tenancy, full-text and vector retrieval, time filters and page order |
| [Local admin](../../crates/memory-mcp/src/http/registry/surreal_store/local_admin_remote.rs) | Two independent connections, session rotation and revocation, rate limits and reconnects |
| [Storage allocations](../../crates/memory-mcp/tests/storage_materialization_memory.rs) | The Linux quality job starts its own containers and checks allocation bounds |

When changing the matrix, check the locked SDK and review the server
upgrade. Update the [allocation fixture](../../crates/memory-mcp/tests/common/storage_memory.rs),
[pressure check](../../scripts/check_recall_pressure.py) and
[Compose](../../compose.yaml) with the same multi-platform digest from
`docker buildx imagetools inspect surrealdb/surrealdb:v4.1.5` for the
selected version. The Docker smoke test uses the Compose image. Run the
[pressure check](RETRIEVAL_QUALITY.md#reproduce-locally) separately.

The [v3.2.1 run](https://github.com/like-a-freedom/memory_mcp/actions/runs/49712684576)
tested 4.0.1. The new pin applies to subsequent runs. On 16 December 2026,
all nine compatibility and six admin tests passed against each Linux
4.1.0 image locally (ARM64 and emulated AMD64). The clients ran on macOS
ARM64. All 16 allocation tests passed with the pinned ARM64 image.
These checks cover separate connections to one server. Mixed-version
clusters remain untested.

## Everyday flow

1. Open a pull request. **CI** runs Linux lint, workspace tests, optional-feature
   tests and storage gates. Native and Docker build/smoke jobs run
   alongside quality checks. Their prospective release artifacts use
   `candidate-*` names; these jobs have no release or registry publication
   permission.
2. Require **CI passed** in branch protection. It fails on a failed, cancelled
   or unexpectedly skipped prerequisite, including Windows builds and the
   [remote database checks](#remote-database-checks).
3. Push-triggered CI is currently disabled. Pull requests and manual CI runs
   validate changes; a plain branch or tag push publishes nothing.
4. For a release, bump and push the release commit on `master`, then dispatch
   **CI** on that exact commit with `release=true`. This runs all gates and
   optimized builds, records compiler timings, and seals `qualified-binaries`
   only after **CI passed** succeeds. A normal manual CI run uses development
   builds and cannot qualify as a reusable release candidate.
5. Tag that exact commit and create a **draft** GitHub Release with reviewed,
   nonempty notes. Dispatch **Release** on the existing tag, supply the same
   `tag` and the successful `candidate_run_id`. The wrapper checks the run's
   repository, workflow, event, branch, source SHA and successful completion;
   it also requires the release-only qualification receipt. Without a
   candidate run ID, the wrapper runs the full release-mode CI on the tag.
6. The publisher verifies every binary/checksum and the smoke-tested image
   archive against their source SHA/run ID, loads that image without rebuilding,
   and checks its OCI version/revision. It stages the registry image and refuses
   to replace a version or SHA alias with a different manifest digest. It then
   uploads assets to the draft, downloads them again and verifies every byte
   against the qualified bundle before publishing the draft.
7. Only after publication may a stable SemVer release advance the shared Docker
   `latest` and GitHub Latest marker. Publication jobs share a serialized queue;
   an older version cannot replace a newer one, prereleases cannot become
   stable `latest`, and the same version with a different digest is refused.
   New images carry `org.opencontainers.image.version` and `.revision` labels.
   For an old image without a version label, the publisher reads its CLI version
   by exact digest in a bounded container with no network, mounts or credentials.
   Unknown version/registry errors stop publication instead of guessing.

The build-once candidate expires after seven days. Use the tag rebuild path if
it has expired. Rerun failed jobs from the same Release run while the release remains draft.
If it already became public before a later step failed, dispatch explicit
published-release recovery. This reuses qualified artifacts and verifies
existing public bytes. For a new
dispatch recovering an already public release, use **Release** with
`allow_published_recovery=true`; existing public asset bytes must match the
qualified bundle, only missing assets may be filled. Reuse the original
candidate run ID to avoid a rebuild changing already public bytes.
For the tag-build path without a master candidate, prefer rerunning failed
jobs of the original Release run: its run ID is not a master CI candidate ID.

GitHub and GHCR have no shared transaction. A failure can leave a public release
without an advanced `latest`, or staged/version image references while the
release stays draft; retries verify existing bytes before continuing. The
monotonic update protects publishers using this workflow, not external manual
tag overwrites. Do not bypass its lock and policy. Pushing a tag or publishing
a draft by hand does not dispatch **Release** automatically.

The Docker smoke test sets `SURREALDB_ALLOW_REMOTE_V4_INDEX_REBUILD=true`
for its disposable database. Remote v4 catalog changes require this
acknowledgement even on a fresh database. For existing deployments, first
follow the [maintenance procedure](../../README.md#remote-servers-and-v4-index-maintenance).

Normally manual **Release** selects the existing release tag under **Run workflow**
and supplies the same tag as input. A repaired orchestrator on `master` may recover
an immutable tag only with an explicit successful `candidate_run_id`; master
without a candidate and other branches are refused. The ref job checks out the
requested tag, pins its source SHA and verifies the candidate against that SHA.
The publisher checks out that exact commit and uses its own publisher/verifier;
the orchestrator's newer commit is not the artifact source. The same serialized
publication queue and byte/channel checks apply. No tag is moved and no candidate
is rebuilt. The read-only ref job cannot inspect drafts, as observed in the first v2.1.0
dispatch. Draft inspection is the first step of the existing write-authorized
publisher, before uploads or registry/release mutations. Job permissions are
unchanged. Any already public release needs explicit recovery authorization,
including a new dispatch after partial publication. Old tags keep their original workflows.

## CI improvement completion record — 2026-11-27

The November change let platform builds run alongside product checks and
introduced the verified artifact handoff. The local verification at the time
covered 78 xtask checks and 22 publisher scenarios. See the [v3.2.1 CI run](https://github.com/like-a-freedom/memory_mcp/actions/runs/49712684576)
and its [publication](https://github.com/like-a-freedom/memory_mcp/actions/runs/49734772589)
for hosted evidence. The run times include runner and cache differences.
They do not measure the effect of this change alone.

## Platforms

| OS | x64 | ARM64 |
|---|---|---|
| Linux | `ubuntu-24.04` | `ubuntu-24.04-arm` — disabled (runner SIGTERM'd mid-build; see the commented matrix row in `ci.yml`) |
| macOS | — | `macos-15` |
| Windows | `windows-2025` | `windows-11-arm` |

Every enabled job runs on a native host using the rolling `stable` channel,
matching `rust-toolchain.toml`. The workspace `rust-version = 1.100.0` is the
minimum supported compiler, not a pinned toolchain. There are no 32-bit targets
or emulated Linux builds. Runner labels come from the
[GitHub runner reference](https://docs.github.com/en/actions/reference/runners/github-hosted-runners).

The Dockerfile uses the official rolling `rust:slim-trixie` tags, and the CI
setup action selects `stable` as well. `cargo run -p xtask -- check-toolchain-pin`
requires those three selectors to agree and runs in the `quality` job; it does
not freeze the stable compiler version, which can advance upstream. The same job
runs `cargo run -p xtask -- check-observability` to keep the recording rules,
alerts and dashboards in step with the exported metrics.

The native job builds `memory_mcp` and `memory_mcp_http` with `fs-watch`,
`mcp-apps` and `streamable-http`. The latter enables the control plane,
Prometheus and UI support. Only the Docker job [supplies the console
bundle](../../README.md#control-plane-ui-asset-packaging). Native archives
contain no UI assets or test fixtures. The macOS job checks Metal
separately. Portable binaries use the default CPU path.

Windows downloads use ZIP and Unix downloads use tar.gz. Each download
has a SHA-256 sidecar. Standalone CLI filenames are retained when no
adjacent runtime library is required.

Before upload, the actual packaged executables must pass CLI version/init,
both ordinary NER selector ingestion paths, MCP initialization with an inbox,
and bounded shutdown. HTTP must load and reject invalid configuration with
its expected error code and structured `http.serve_failed` event with
`error=[redacted]`. Error prose and variable names are private under the logging
contract; HTTP configuration tests separately verify invalid bind handling.
This is a loader check, not a live HTTP deployment test. HTTP integration tests
run separately on Linux. Native unit tests run on Linux and macOS during ordinary CI. Windows x64 and ARM64
run the same packaged executable smoke checks after building, which exercises
the actual shipped binaries and bundled runtime libraries without the
unreliable hosted Windows Rust test harness. Release platform jobs use those
smoke checks as well and skip compiling a second test profile.

## Why these build settings matter

- `setup-rust-toolchain` defaults to `RUSTFLAGS=-D warnings`. Our setup
  explicitly disables that override. CI sets `CARGO_BUILD_WARNINGS=deny`
  for Clippy steps so warnings fail workspace builds without changing dependency
  flags. The local Clippy command below passes `-D warnings` directly.
  Windows and its native dependencies use the toolchain's dynamic MSVC CRT.
- Cache policy is explicit: the Linux x64 `dev` cache is shared by quality,
  remote compatibility and native dev builds. Quality is its sole
  writer; concurrent readers restore an existing cache, not the current run's
  unfinished build. Other targets and release profiles own separate keys. The
  `native-v4` namespace includes the ONNX Runtime archive cache used by
  `ort-sys`; its build-script output records the extracted archive path. A
  failed owning job still saves what it
  compiled (`cache-on-failure: true`), so the next run reuses the dependency
  tree and rebuilds only what changed. This covers a job that fails but runs
  its post steps; a runner lost mid-build skips post steps and loses its cache,
  and needs a manual re-run — GitHub has no job-retry key, and `max-attempts`
  is not one (it makes GitHub reject the workflow file outright). Pull
  requests restore caches and save their own branch-scoped cache, so later
  pushes of the same PR reuse the first build; GitHub expires these caches on
  inactivity. Rust, lockfile and Cargo config
  changes invalidate Rust caches. Bump `native-v4` if changing native compiler
  policy or the cached native inputs outside Cargo configuration.
- Docker exports/imports a BuildKit GHA cache for `docker-linux-amd64`, including
  the expensive Dioxus installer layer. Cache export failure is nonfatal and
  bounded to five minutes. External layer caching does not export mutable Cargo
  cache mounts; changes to source still require compilation. Narrow source
  copies keep unrelated documentation/eval changes out of these build layers.
- The first uncached build is expensive: SurrealDB, SurrealKV, ML libraries
  and release LTO still need compilation. Job timeouts are ceilings, not expected
  durations. Do not infer an optimization gain until comparing completed runs.

## Extended evaluations

Run [Extended evaluations](../../.github/workflows/evaluations.yml) manually.
Its `nightly` profile name describes a historical workload. There is no
schedule. The workflow retains v2 evaluation, response-size checks, benchmark
compilation, linting and CPU Criterion runs. The `bench` feature alongside the
default `legacy` feature enables Criterion. NER quality and CPU or Metal benchmarks require provisioned
fixtures. A skipped fixture check supplies no score. Use the
[v3 evaluator](../evals/ADDING_A_SUITE.md) for the current agent contract.

## Filesystem and extended stdio tests

Run [the manual workflow](../../.github/workflows/local-process.yml) from Actions
or with `gh workflow run local-process.yml --ref master` after changes to inbox
ingestion, watcher metrics, stdio negotiation or subscriptions. It has no
automatic trigger and is independent of release publication. It runs the
watcher and full stdio integration suites with default and optional features,
tests rejection of a configured inbox without default features, and exercises
a freshly built release CLI with an inbox.

[The test selector](../../.github/scripts/product-tests.sh) includes new Cargo
integration targets by default. Ordinary CI and release validation keep unit
tests, Clippy, HTTP, recovery, CLI and packaged binary checks. The optional
profile also exercises stdio skill manifests, read-only grants, operator
separation, operator output schemas, tool errors and literal path/URL handling.
It checks recovery after lease expiry, refusal of stale writes and
the inbox queue gauge as work drains. Run embedded process tests serially
to avoid competing database startups exhausting their deadlines.
The shipped CLI still includes `fs-watch`.

The [remote compatibility tests](../../crates/memory-mcp/tests/surrealdb_remote_compat/admission.rs)
use independent connections to race for the last task or App Session slot.
They also check that completing a task or closing a session frees its slot.
Run these ignored tests only against the isolated loopback database used by
the SurrealDB compatibility job.

## Local checks

```sh
cargo fmt -p memory_mcp -p ui -p xtask --check
cargo clippy --workspace --exclude eval-harness --all-targets --features fs-watch,mcp-apps,streamable-http,test-fixtures --locked -- -D warnings
.github/scripts/product-tests.sh default
.github/scripts/product-tests.sh optional
cargo test -p xtask --locked
actionlint -ignore '^unexpected key "queue" for "concurrency" section\. expected one of "cancel-in-progress", "group"$'
```

As of actionlint 1.7.12, its concurrency parser lacks GitHub's documented
[`queue: max`](https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/control-workflow-concurrency)
field. The command ignores exactly that obsolete diagnostic; all other lint
checks remain enabled. Validate the full workflow with the current
[workflow JSON schema](https://json.schemastore.org/github-workflow.json) as
well. Keep `cancel-in-progress: false` with `queue: max`: the default single
pending slot can replace older pending publishers.

The shared setup is `.github/actions/setup/action.yml`. Packaging and the
console-bundle contract live in `crates/xtask` (`cargo run -p xtask -- package`
and `cargo run -p xtask -- check-ui-bundle`). No generated workflow files or
custom CI framework are involved.

Policy checks are cargo commands. Release orchestration uses `gh`, Docker and
the tested `.github/scripts/publish-release.sh`; it invokes the `xtask`
artifact and channel policies. Its filesystem/process integration tests use
controlled transports and real qualification checks, without registry writes.
The Python tooling that
previously lived under `scripts/ci` has been removed: `package.py` became
`xtask package`, the Dioxus CLI pin and the bundle's output layout became
`xtask check-ui-bundle`, the embedded-UI checker became the `ui_assets`
integration test plus the `docker` job's own walk of the served document, and
the rest guarded code that either no longer exists or is covered by cargo
already. A guard that a job never executed was not protecting anything, and two
of those scripts had in fact failed CI for reasons unrelated to the tree they
were inspecting.
