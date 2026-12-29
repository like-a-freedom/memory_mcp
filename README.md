# Memory MCP

[![Rust](https://img.shields.io/badge/Rust-1.100%2B-orange.svg?logo=rust)](https://www.rust-lang.org)
[![Edition](https://img.shields.io/badge/edition-2024-blue.svg)](https://doc.rust-lang.org/edition-guide/)
[![License](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

Memory MCP stores evidence for AI agents in SurrealDB. Agents use
[`remember`, `recall` and `retract`](#mcp-tools) over stdio or Streamable
HTTP. Operators have a separate catalog and CLI.

[Quick start](#quick-start) · [Guides](docs/README.md) ·
[Evaluation status](docs/evals/README.md) · [Releases](https://github.com/like-a-freedom/memory_mcp/releases)

**[DolphinBench · 317 of 600 tasks passed (52.8%)](docs/evals/DOLPHINBENCH_FULL_RESULTS.md)**

On 25 December 2026, GPT-6 Luna used Memory MCP 3.4.0 (`6e39ea58`) through
our local Codex CLI participant. Each task used one of three full histories
with embeddings off. GPT-6.1 Terra judged the semantic checks. The agent
failed 279 tasks and reached the tool limit on four others, which remain ungraded.

For tasks that required several facts, the agent passed 120 of 209 (57.4%)
when one message covered them all. When it needed several
messages, it passed 50 of 127 (39.4%). The run used
[at least 9,039,320 tokens](docs/evals/dolphinbench-2026-12-25/README.md#tokens-and-time)
across both models. Median agent time was 12.70 seconds for the 596 completed tasks.

The result above belongs to 3.4.0. [Follow-up checks](docs/evals/README.md)
measure individual changes. We have no full DolphinBench score for 3.6.0.

**Upgrading to v3.6.0**

Back up each memory database before startup. [Migration 077](docs/operations/RETRIEVAL_QUALITY.md#upgrade-to-migration-077)
adds three indexes. Allow space and time for the build. A binary that predates
077 rejects the upgraded catalog. To roll back, restore the backup on the
previous version. Refresh tool discovery and [installed skills](skills/README.md).

| Starting point | What changes |
| --- | --- |
| Source build with 077 already applied | No further schema change |
| 3.2.2 through 3.4.0 | Startup applies 077. No re-embedding required |
| 3.2.0 or 3.2.1 | Startup applies 076 and 077. New writes include a derived token count. No re-embedding required |
| 3.0 or 3.1 | Also schedule [migration 075](docs/operations/CYRILLIC_FTS_UPGRADE.md), which rebuilds four full-text indexes per memory database |
| 2.x | Keep the old binary and guides together until the [offline upgrade](#offline-agent-memory-upgrade). Review [the v3 contract](docs/adr/0087-minimal-agent-memory-interface.md) |

During a rolling upgrade, omit `page_size` until every reader can resume
the resulting cursors. Compose deployments use `compose.yaml` with `surrealkv:`.

## Table of contents

- [Overview](#overview)
- [What it provides](#what-it-provides)
- [Architecture](#architecture)
  - [Runtime layers](#runtime-layers)
  - [Write path: ingest and extraction](#write-path-ingest-and-extraction)
  - [Read path: context assembly](#read-path-context-assembly)
  - [Bi-temporal data model](#bi-temporal-data-model)
- [Quick start](#quick-start)
- [Remote deployment](#remote-deployment)
- [Offline agent memory upgrade](#offline-agent-memory-upgrade)
- [Upgrade to v1.40.0](#upgrade-to-v1400)
- [Configuration](#configuration)
- [Logging](#logging)
- [MCP tools](#mcp-tools)
- [Development](#development)
- [Testing](#testing)
- [Project layout](#project-layout)
- [Evaluation](#evaluation)
- [Documentation](#documentation)
- [Contributing](#contributing)
- [CLI mode](#cli-mode)
- [License](#license)
- [Agent memory lifecycle integration](#agent-memory-lifecycle-integration)

## Overview

For a local agent, start [the stdio server](#run). For remote users,
configure [HTTP](#remote-deployment) with separate credentials and tenant
storage. The server selects one active namespace at startup.

Save a statement with its source and time. Inspect the receipt, then read
the returned ID. When searching later, distinguish required terms from
optional clues and check the matching passage before acting. A withdrawal
preserves the audit trail.

## What it provides

- **Bi-temporal knowledge model** for valid time and ingestion time
- **Episode ingestion** for storing raw source material
- **Entity resolution** with alias handling and deterministic IDs
- **Fact extraction** for metrics, promises, and other structured knowledge
- **Context assembly** for ranked retrieval by query, policy tags, and time cutoff
- **Graph relationships** between episodes, entities, and facts
- **Optional semantic retrieval providers** including in-process `local-candle`
- **Pluggable NER backends** for entity extraction: `anno`, `regex`, explicit Anno NuNER ONNX, and two native Candle zero-shot GLiNER backends (selectable via `NER_EXTRACTOR`)
- **SurrealDB support** for embedded and remote deployments
- **Optional filesystem ingestion inside `serve`** for auto-ingest from a watched directory (activated by `MEMORY_INGESTION_INBOX`)
- **Three grant-scoped MCP tools** for tool-driven agent workflows
- **Structured logging** at documented levels

## Architecture

The CLI and MCP adapters share domain capabilities. Agent requests use
the v3 operations. The diagrams below also show the episode, extraction
and context pipelines available to operators and imports.

### Runtime layers

```mermaid
flowchart TD
    Agent["AI agent / MCP client"]
    Hooks["Agent host hooks\nsession-start / stop / precompact"]
    Operator["Operator / CI"]

    Agent -->|"stdio JSON-RPC"| MCP["MCP protocol layer\nhandlers, params, parsers, sessions"]
    Hooks -->|"hidden lifecycle CLI\nsubcommands"| CLI["CLI layer\nserve, reembed, init"]
    Operator --> CLI

    MCP --> Tools["Protocol-agnostic tools\nremember, recall, retract"]
    CLI --> Tools
    Tools --> Capabilities["Capabilities\nthin adapters"]
    Capabilities --> Contexts["Bounded contexts\nidentity, tenancy, provisioning,\noperations, knowledge, memory, embedding"]
    Contexts --> Embedding["Embedding capability\nprovider, runtime, recovery"]
    Contexts --> Domain["Domain services\ningestion, facts, entities, claims,\nlifecycle, procedures"]
    Contexts --> Retrieval["Context pipeline\nlexical, semantic, graph, community,\ntemporal filtering and ranking"]
    Domain --> Storage["Storage abstraction\nnarrow stores + append-only migrations"]
    Retrieval --> Storage
    Storage --> DB[("SurrealDB\nActive Namespace")]
```

**Important boundaries**

- `main.rs` is thin: it starts `runner::run()`. Argument parsing lives in
  `cli.rs`, mode dispatch in `runner.rs`.
- `mcp/` is a protocol adapter; business logic lives in the owning context's
  `api.rs`. `service/` holds container-edge shims, CLI runners, workers, and
  transport adapters.
- Each use case takes the narrow ports it needs, not a shared service
  container. Container-edge shims adapt `MemoryService` into those ports.
- `tools/` and the owning context's `capabilities/` are reusable from both MCP and CLI.
- Storage is selected once at startup. Requests do not choose a namespace.
- Facts and claims are never deleted. They are invalidated while preserving
  historical traceability.

### Write path: ingest and extraction

The following diagrams cover the lower-level episode and fact pipelines used
by imports and operator commands. For v3 agent requests see [MCP tools](#mcp-tools).
Storing observations and reading evidence do not require a separate extraction call.

The write path turns source material into durable, structured memory. Ingestion
is deterministic and idempotent: sending the same source again returns the
existing episode instead of creating a duplicate.

```mermaid
flowchart TD
    Source["Raw source\nemail, note, document, file"] --> Ingest["ingest"]
    Ingest --> Limit["RateLimiter.check_access\nper-caller token bucket"]
    Limit --> Parse["Prepare content\nPDF / HTML / plaintext"]
    Parse --> EpisodeID["Deterministic episode ID v2"]
    EpisodeID --> Existing{"Episode already exists?"}
    Existing -->|"yes"| Episode["Return episode:<id>\nidempotent dedupe"]
    Existing -->|"no"| PersistEpisode["Persist episode\nt_ref + t_ingested"]
    PersistEpisode --> Episode

    Episode --> Extract["extract(episode_id)"]
    Extract --> NER["Entity extraction\nanno, regex, anno-onnx,\nclassic GLiNER, LFM2 GLiNER"]
    NER --> Resolve["Entity resolution\naliases -> canonical IDs"]
    Extract --> Facts["Fact extraction\nstructured facts + provenance"]
    Facts --> Triples["Triple extraction\nsubject / predicate / object"]
    Facts --> Embeddings["Embedding generation\ncached + background retry"]
    Facts --> Claims["Claim projection\nvalue, qualifiers, validity, source_span"]
    Claims --> Reconcile["Claim reconciliation\nmatch, upsert, retract, backfill"]
    Reconcile --> Store[("Durable memory\nSurrealDB")]
    Resolve --> Store
    Triples --> Store
    Embeddings --> Store
    Facts --> Store
```

The claim pipeline preserves provenance: `source_span` points back to the
source range that produced a claim, while remaining outside deterministic
claim identity. This lets metadata improve traceability without changing
whether two claims are considered the same claim.

Successful `extract` responses include each fact's stored statement and source
quote by default. The complete evidence addition is capped at 4 KiB; if any
pair is unavailable or the cap is exceeded, all pairs are omitted and
`fact_evidence_omitted` explains why. Callers that require the compact shape
can pass `include_fact_evidence: false`; the CLI equivalent is `--compact`.
Evidence is returned to the requesting caller and is not included in logs or
telemetry.

### Read path: context assembly

The lower-level context pipeline combines several retrieval strategies, then applies policy,
temporal, provenance, and budget constraints before returning a compact
context pack.

```mermaid
flowchart TD
    Query["assemble_context\nquery + budget + flags"] --> Limit["RateLimiter.check_access"]
    Limit --> Cache{"Context cache hit?"}
    Cache -->|"yes"| Cached["Return cached context"]
    Cache -->|"no"| Prepare["Normalize parameters\nexpand aliases, resolve mode"]

    Prepare --> Lexical["Lexical retrieval\nterm and field matches"]
    Prepare --> Semantic["Semantic retrieval\nquery embeddings + similarity"]
    Prepare --> Graph["Graph retrieval\nentity links, triples, bounded hops"]
    Prepare --> Community["Community retrieval\nentity/community summaries"]
    Prepare --> Experience["Experience retrieval\nrepeated topics and preferences"]

    Lexical --> Fuse["Fuse candidates"]
    Semantic --> Fuse
    Graph --> Fuse
    Community --> Fuse
    Experience --> Fuse

    Fuse --> Filter["Filter\nvalid time, policy tags, access"]
    Filter --> Rank["Rank\nrelevance, decay, source priority,\nsemantic score, temporal focus"]
    Rank --> Select["Select\nbudget, per-source caps, grounding"]
    Select --> Shape["Shape response\nranked or timeline view"]
    Shape --> Track["Record fact access\nrecency feedback"]
    Track --> Result["Context items\ncontent + rationale + provenance"]
    Result --> Explain["explain\ncitation-ready source snippets"]
```

A query can therefore succeed even when one retrieval signal is weak: lexical
matches, semantic similarity, graph expansion, community summaries, and
experience candidates are fused before ranking. Each result includes enough
rationale and provenance for an agent to decide whether to use it.

### Bi-temporal data model

Memory distinguishes **when something was true** from **when the system learned
it**. It can then correct stale knowledge without erasing the historical record.

```mermaid
erDiagram
    EPISODE ||--o{ FACT : yields
    FACT }o--o{ ENTITY : links
    FACT ||--o{ CLAIM : projects
    FACT ||--o{ TRIPLE : produces
    ENTITY }o--o{ COMMUNITY : belongs_to

    EPISODE {
        string episode_id PK
        string source_type
        datetime t_ref
        datetime t_ingested
    }
    FACT {
        string fact_id PK
        string content
        array entity_links
        array embedding
        datetime t_valid
        datetime t_invalid
    }
    CLAIM {
        string claim_id PK
        string schema_ref
        string value
        array source_span
        datetime t_valid
        datetime t_invalid
    }
    ENTITY {
        string entity_id PK
        string canonical_name
        array aliases
    }
    TRIPLE {
        string triple_id PK
        string subject
        string predicate
        string object
    }
    COMMUNITY {
        string community_id PK
        string summary
    }
```

- `t_ref` / `t_valid`: when the source says the information is true.
- `t_ingested`: when Memory MCP recorded the source.
- `t_invalid`: when a fact or claim was superseded; the row remains available
  for audit and historical queries.

### Main modules

| Module | Purpose |
| --- | --- |
| `mcp` | MCP handlers, params, parsers, and tool-facing types (stdio profile) |
| `service` | Core business logic for ingest, extract, retrieval, graph operations, and validation |
| `storage` | Database integration and persistence helpers (one Active Namespace) |
| `models` | Shared domain models and request/response types |
| `config` | Environment-driven configuration loading |
| `logging` | Logging setup and log-level utilities |
| `observability` | Optional Prometheus installation and bounded runtime metrics |
| `tools` | Protocol-agnostic tool implementations shared by MCP and CLI |
| `cli` | CLI subcommand adapters and lifecycle hooks |
| `http` | Streamable HTTP composition root (SaaS profile, feature-gated) |
| `control` | Browser authentication (OIDC and local administrator), sessions, account/operator API, CSRF, and deletion flow (feature-gated) |

## Quick start

### Requirements

- Rust 1.100.0+ only when compiling from source (the workspace MSRV; the toolchain channel follows rolling stable)
- No external SurrealDB service is required for the default embedded mode

### First run with a release binary

1. If packaged assets are unavailable, use the source instructions below. Otherwise download the release asset for your platform and verify its accompanying SHA-256 checksum. Rename it to `memory_mcp` (or create a symlink with that name); the Windows asset already includes `.exe`.
2. Put the renamed executable on `PATH`.
3. Run `memory_mcp init` for the default VS Code snippet, or pass one of the exact targets `claude-desktop`, `codex`, `zed`, or `env`.
4. Copy the printed host-native snippet into the indicated configuration file.
5. Call `remember` and check the returned source ID with `recall` using `ids`.

The default path needs no environment variables, configuration file, external database, API key, network request, or model download. It uses a user-owned embedded database, Anno extraction, and lexical/graph retrieval immediately. `memory_mcp init` prints configuration only: it does not edit host files, change environment variables, start a database, download models, or access the network.

### Install from source (fallback)

A Rust toolchain is needed only when a prebuilt release is unavailable:

```bash
cargo install --path crates/memory-mcp --locked
```

This builds the same full-capability application as the release binary; it is not a reduced onboarding build.

### Measuring time-to-value

The clean-machine harness measures the path from the selected persona's start to a
real fact recalled by `assemble-context`; it does not measure GUI host startup or
memory quality. It uses isolated `HOME`, `XDG_DATA_HOME`, `CARGO_HOME`, and working
directories and prints machine-readable timings with median and p90 aggregates:

```bash
scripts/measure_ttv.sh --binary ./target/release/memory_mcp --persona release-binary --repeat 5
scripts/measure_ttv.sh --binary ./target/release/memory_mcp --persona host-config-user --repeat 5
scripts/measure_ttv.sh --cargo-install --source . --persona rust-user --repeat 5
```

The fixture is a summary-like `requirement` episode because the existing extractor
intentionally limits note fallback facts to summary-capable source types. The
validator rejects malformed responses, empty fact arrays, and episode-only fallback
items, so a run counts as successful only when it recalls a persisted fact, not an
episode fallback. Installation, host-snippet preparation, storage initialization, episode
write, extraction, and fact recall are reported separately. A median total of
`<= 300` seconds is the measured target, not a guarantee; the first clean rust-user
run on this macOS workspace took `544.098` seconds, with `542.634` seconds spent in
isolated compilation/install and approximately `1.46` seconds in the application
path.

### Run

```bash
cargo run --release -- serve
```

For local NER workloads, run the MCP server from a release build. The development
profile leaves the `memory_mcp` crate at `opt-level = 0`; dependency code is optimized,
but GLiNER window orchestration and span enumeration are not. Performance claims and
timeout investigations are valid only for release builds. Use `cargo run` only for
development and functional debugging.

The binary uses stdio transport, which makes it suitable for local MCP client integration.

The process owner can restrict stdio tools before startup. For example,
`MEMORY_MCP_STDIO_GRANTS=memory:read memory_mcp serve` exposes only read tools.
Use a comma-separated subset of `memory:read`, `memory:write` and
`memory:retract`. An empty or unknown grant stops startup. Leaving the variable
unset enables all three agent operations. [Operator connections](#operator-connections)
use a separate catalog. Stdio operator sessions require all three grants. Restart to change grants. The policy covers tool discovery,
calls and task submission. It does not configure filesystem ingestion, background
workers, CLI commands or HTTP credentials.

### Docker Compose (Streamable HTTP, Linux x64)

The repository includes a Linux/amd64 Compose setup with a persistent SurrealDB
and a shell-free distroless `memory_mcp_http` image. It starts the Streamable HTTP
endpoint on `http://localhost:8080` and keeps separate control and tenant
namespace/database bindings in the same SurrealDB instance. The image is built
with the `streamable-http` profile and the `mcp-apps` axis, so the app-session
surface is available in the container.

One file, one runtime: `compose.yaml`. The browser authentication methods
are a runtime value, so nothing is chosen at build time and no overlay has to be
merged ([ADR-0057](docs/adr/0057-additive-browser-auth-methods.md)).
`MEMORY_MCP_HTTP_AUTH_METHODS` is a comma-separated set:

| Set | Surfaces | Use for |
|-----|----------|---------|
| `local` (Compose default) | local administrators (Argon2id passwords, `memory_mcp admin` provisioning) | single-tenant, air-gapped, or a deployment that has no identity provider yet |
| `oidc` | OIDC sign-in | deployments with an identity provider and no need for a local door |
| `local,oidc` | both, side by side | start with the administrator, then add the provider later without re-provisioning clients, rotating keys, or rebuilding the image |

A deployment can therefore begin with `local`, then add `oidc` when a provider
appears, and keep the administrator's door as the break-glass route. The login
page lists every enabled method.

The Compose file defaults the non-secret method material, including
`MEMORY_MCP_HTTP_AUTH_METHODS=local`, so a deployment with no identity provider
starts from the file plus the exports below. Secret material is never
invented: export the individual secrets, or one `MEMORY_MCP_HTTP_SECRET_KEY`
root from which every unset slot is derived, before starting Compose. The file
forwards both forms into the container and reads an empty value as "not set",
so either form works; with neither, the server refuses to start and names the
missing variable:

```bash
# Required in every configuration.
export SURREALDB_USERNAME=... SURREALDB_PASSWORD=...
# Either the three individual secrets...
export MEMORY_MCP_API_KEY_PEPPER=... MEMORY_MCP_HTTP_SESSION_KEY=... MEMORY_MCP_HTTP_CSRF_KEY=...
# ...or one root secret (>=32 bytes) instead:
# export MEMORY_MCP_HTTP_SECRET_KEY=...
export MEMORY_MCP_HTTP_PUBLIC_BASE_URL=http://localhost:8080
export ALLOWED_HOSTS=localhost:8080,127.0.0.1:8080 ALLOWED_ORIGINS=http://localhost:8080

docker compose up -d --build
```

`Host` and `Origin` are matched verbatim against the raw headers, so the port
belongs in each entry. The `http://localhost` values work only through the
`local` method's loopback development escape hatch; a non-loopback deployment
uses an `https://` base URL and matching origins.

The HTTP profile bounds request bodies before parsing and ordinary admission.
`MEMORY_MCP_HTTP_PREFLIGHT_REQUEST_LIMIT` defaults to 20 concurrent body
reservations; `MEMORY_MCP_HTTP_PREFLIGHT_BYTES` defaults to 67108864 bytes
(64 MiB) of accounted body bytes. A valid `Content-Length` is reserved before
reading; missing or understated lengths are charged from observed body frames
before those frames are copied into the preflight buffer. The byte budget must
be at least `MEMORY_MCP_HTTP_BODY_LIMIT` (8 MiB by default). When the slot or
byte budget is exhausted, the server returns
`503 preflight buffering capacity exhausted`; slot and declared-length
refusals happen before body polling, while an unknown or understated body can
be refused after its frame is read but before that frame is copied. Earlier
cheap header checks keep their existing `415`, `406`, and advertised-size `413`
responses. Accounting covers raw bytes copied into preflight buffers, not
transport-owned frames, JSON expansion, or allocator RSS.

To add an identity provider to a running deployment, export the provider values
and restart. The local method keeps working through the same restart:

```bash
export MEMORY_MCP_HTTP_AUTH_METHODS=local,oidc
export MEMORY_MCP_HTTP_OIDC_ISSUER=... MEMORY_MCP_HTTP_OIDC_CLIENT_ID=...
# Everything else derives when unset: audience <- the client id, redirect URI
# <- {public base URL}/auth/oidc/callback, algorithms <- 'auto', signup <-
# invite_only. The individual *_KEY variables work instead of the root secret.
export MEMORY_MCP_HTTP_SECRET_KEY=...

docker compose up -d
```

The three provider keys are 64 hex characters each and are derived from
`MEMORY_MCP_HTTP_SESSION_KEY` only while `local` is the whole set. With `oidc`
enabled they are real key material: supply them explicitly, or derive them
from `MEMORY_MCP_HTTP_SECRET_KEY`.

Material for a method the set omits is refused, and so is a set that drops a
method the deployment has already enabled: turning a method off is an explicit
guarded operation (`memory_mcp admin auth-methods remove --method local`), not a
startup reconciliation. The server names the offending variable and how to fix
the set. The CLI ships in the image and runs through an entrypoint override,
since the runtime has no shell:

```bash
docker compose run --rm --entrypoint /usr/local/bin/memory_mcp memory_mcp \
  admin create --username ops.one
```

The compiled `ui` catalog is served whenever the image is built with the `streamable-http` profile. The old
`MEMORY_MCP_HTTP_ENABLE_CONTROL_PLANE_UI` and `MEMORY_MCP_HTTP_ENABLE_CONTROL_PLANE` variables are retired;
remove them from deployment manifests. The method set still decides which authentication material is required: an `oidc` set (the server's default when `MEMORY_MCP_HTTP_AUTH_METHODS` is unset) needs only
`MEMORY_MCP_HTTP_OIDC_ISSUER` and `MEMORY_MCP_HTTP_OIDC_CLIENT_ID` — signup policy and every secret slot derive when unset.

Validate the configuration without starting it and without printing secrets:

```bash
docker compose --env-file <env> config --quiet
```

`/health/live` and `/health/ready` are public health endpoints. MCP requests at
`POST /mcp` require a provisioned Bearer API key. SurrealDB listens at
`surrealdb:8000` only on the Compose network; its port is not published on the
host. Its data is stored in the `surrealdb-data` volume. Compose pins
SurrealDB 4.1.5. The 512 MiB profile reduces the query cache, write buffer
and worker pools. One HTTP process admits two ordinary MCP requests at a
time across tenants. Excess requests can receive HTTP 503. Check the
running database version before reusing a volume.
Avoid downgrades. Validate the [memory limit with representative
traffic](docs/operations/RETRIEVAL_QUALITY.md#small-host-profile).
The MCP image builds from source with Cargo. Its final stage is
`gcr.io/distroless/cc-debian13:nonroot`.

The manually dispatched Release workflow publishes the qualified image under
its release and `sha-<commit>` tags. A newer stable release advances
`ghcr.io/like-a-freedom/memory_mcp:latest` only after its draft release assets
have been uploaded, downloaded and verified. Ordinary manual CI runs publish
nothing; release-mode CI on `master` can prepare a reusable candidate. Follow
the [release runbook](docs/operations/CI.md) for draft creation, candidate reuse
and recovery. CI runs on pull requests, manual dispatch and Release workflow
calls; the `push` trigger is disabled. To deploy a published image
instead of building locally, log in to GHCR and pull it before starting
Compose:

```bash
export MEMORY_MCP_IMAGE=ghcr.io/like-a-freedom/memory_mcp:latest
docker login ghcr.io
docker compose pull memory_mcp
docker compose up -d
```

### Run with environment

The default embedded mode needs no `SURREALDB_*` variables. To select a remote
SurrealDB explicitly, use one of the supported remote schemes (`ws`, `wss`,
`http`, or `https`) and provide non-empty credentials:

```bash
SURREALDB_URL=ws://127.0.0.1:8000/rpc \
SURREALDB_EMBEDDED=false \
SURREALDB_DB_NAME=memory \
SURREALDB_NAMESPACE=org \
SURREALDB_USERNAME=<your-remote-username> \
SURREALDB_PASSWORD=<your-remote-password> \
RUST_LOG=info \
cargo run --quiet --bin memory_mcp
```

`mem://` and `surrealkv://` are not remote URL schemes. The legacy
`rocksdb://` alias is also local and now opens SurrealKV. For stdio, the path in
a `surrealkv://` or `rocksdb://` URL selects the store unless
`SURREALDB_DATA_DIR` is set; the explicit variable takes precedence. With
neither set, the server uses a user-owned data directory.

### Literal MCP content and explicit operator imports

The MCP `remember` item contents are literal
memory text. A filesystem path, URL, or connection string passed there is
remembered as text; the server does not open or fetch it. This intentionally
replaces the former local convenience behavior so content cannot implicitly
grant filesystem or network access. Configured filesystem ingestion remains
available through the operator-owned `MEMORY_INGESTION_INBOX` watcher below.

For an explicit one-file import, choose a root and pass a relative path beneath
it. Parent traversal, absolute paths, symlink escapes, and files over 4 MiB are
refused:

```bash
memory_mcp import file \
  --root "$HOME/Documents" \
  --path "project/architecture.md" \
  --source-type doc \
  --t-ref "2026-11-22T12:00:00Z"
```

For a public HTTP(S) document, use the explicit URL command. It refuses
credentials and credential-like query parameters, private or loopback
destinations, and redirects; request and response sizes and durations are
bounded:

```bash
memory_mcp import url \
  --url "https://example.com/architecture" \
  --source-type web \
  --t-ref "2026-11-22T12:00:00Z"
```

These commands run with the current process user's permissions and are not a
separate OS identity boundary. They import one item per invocation; recursive
directory import is not supported. Keep the same database environment used by
`serve` when invoking them.

### Filesystem ingestion (optional, inside `serve`)

Filesystem ingestion watches a directory: save a file into the configured inbox
and the stdio MCP server ingests it through the full `ingest → extract` pipeline
without a manual tool call.

#### Activation

Set `MEMORY_INGESTION_INBOX` to an existing absolute directory when starting
`serve` (the variable is optional; when absent, startup behavior is unchanged).
The binary must be built with the `fs-watch` feature (official release binaries
include it). A binary compiled without the feature rejects a configured inbox
with an actionable startup error.

```bash
# Single terminal — the MCP server owns filesystem ingestion
RUST_LOG=info \
  MEMORY_INGESTION_INBOX=$HOME/projects/atlas/inbox \
  SURREALDB_DATA_DIR=$HOME/.memory-mcp/atlas \
  memory_mcp serve
```

#### What it does

- Startup validates the inbox, attaches the OS watcher, then scans existing
  supported files in the background (files cannot fall into a scan-to-watch gap)
- Watches the inbox recursively for file creation and modification events
- Processes files only after size and modification time stabilize
- Skips symlinks and unsupported file types silently
- Tracks durable revisions: each distinct set of bytes at a path is one
  immutable revision; renaming a file starts a new lineage; deleting a file
  never invalidates memory
- Resumes an interrupted revision from its stored content when the processing
  lease expires, even if the server restarted before expiry and the original
  file has since disappeared
- One failed file never stops ingestion or MCP; the watcher backend is
  recreated with bounded backoff and then enters a logged degraded state

#### Supported file types

| Extension | Format | Extracted content |
|-----------|--------|-------------------|
| `.pdf` | PDF | Text content (pages, paragraphs) |
| `.docx` | Word document | Body text, headings, tables |
| `.xlsx` | Spreadsheet | Cell values, sheet structure |
| `.pptx` | Presentation | Slide text, speaker notes |
| `.md`, `.markdown` | Markdown | Headings, lists, code blocks |
| `.txt` | Plain text | Raw text content |
| `.eml` | Email message | Subject, sender, recipients, body, date |

Files with other extensions (`.json`, `.png`, `.zip`, etc.) are silently skipped.

#### MCP host example (Zed)

```json
{
  "context_servers": {
    "memory_mcp": {
      "command": "memory_mcp",
      "args": [],
      "env": {
        "MEMORY_INGESTION_INBOX": "/absolute/path/to/inbox",
        "SURREALDB_DATA_DIR": "/absolute/path/to/atlas-data"
      }
    }
  }
}
```

#### MCP host example (Claude Desktop)

```json
{
  "mcpServers": {
    "memory_mcp": {
      "command": "memory_mcp",
      "args": [],
      "env": {
        "MEMORY_INGESTION_INBOX": "/absolute/path/to/inbox",
        "SURREALDB_DATA_DIR": "/absolute/path/to/atlas-data"
      }
    }
  }
}
```

Each stdio client process needs its own `SURREALDB_DATA_DIR`; changing only the
database name or namespace does not avoid the embedded directory lock.

#### How it works internally

<details>
<summary>Architecture flow</summary>

```
serve (stdio MCP) with MEMORY_INGESTION_INBOX set
  │
  ▼
FsWatchRuntime::start(service, config)
  │
  ├─ Validate: inbox must be absolute, readable, not a symlink
  ├─ Attach OS watcher (watcher-first) — before the scan starts
  ├─ Requeue: expired leases + one retry cycle for failed revisions
  │
  ├─ Spawn event bridge: forwards Create/Modify events
  ├─ Scan existing files, then reconcile the inbox
  ├─ Reclaim expired leases and sample queue depth even during a long scan
  └─ Spawn sequential processor: drains the durable inbox revision store

  SHARED DISCOVERY (both event bridge and scan)
       │
       ├─ prepare_candidate: reject symlinks + unsupported extensions,
       │   wait for size + mtime stability
       ├─ Hash raw bytes (SHA-256) → immutable revision identity
       ├─ discover_prepared: persist durable prepared-content snapshot
       │
       └─ Processor (sequential, lease-based):
           ├─ renew the lease while ingesting, extracting and retrying
           ├─ ingest → extract (from the durable snapshot, never the path)
           ├─ retry transient failures (bounded, exponential)
           └─ mark processed; failed revisions requeue once per startup
```

</details>

The `memory_fs_watch_queue_depth` gauge counts discovered revisions waiting
for a worker. The runtime samples it at startup, every five seconds and
after shutdown releases any interrupted revision, within the cleanup deadline.
Processing revisions contribute to `memory_fs_watch_inflight`. Failed revisions
count toward queue depth only once requeued.

#### Revision and deduplication behavior

<details>
<summary>How rapid saves are handled</summary>

When you save a file, editors often fire multiple filesystem events in quick succession (write + metadata + timestamp). Files are processed only after size and modification time stabilize (two consecutive matching samples), and each distinct set of raw bytes becomes exactly one immutable inbox revision:

- Revision identity is SHA-256 over the raw bytes plus the normalized lineage (path relative to the inbox)
- Re-scanning or re-observing identical bytes returns the existing revision, with no duplicate episode or facts
- A file that changes creates a new revision (new episode, same `source_lineage`)
- Renaming a file starts a new lineage (new episode source lineage); deleting a file never invalidates memory

</details>

#### Command-line reference

<details>
<summary>Activation</summary>

```
MEMORY_INGESTION_INBOX=/absolute/path/to/inbox memory_mcp serve

The variable must be a non-empty absolute path to an existing readable
directory that is not a symlink. Omit it to keep filesystem ingestion
disabled. The binary must include the `fs-watch` feature (official release
binaries do); a binary compiled without it rejects a configured inbox with
an actionable startup error.
```

Important notes:
- One process watches exactly one inbox recursively; symlinks and unsupported
  files are skipped.
- Files are processed only after size and modification time stabilize.
- Each distinct set of bytes is one immutable revision; renaming starts a new
  lineage; deleting a file never invalidates memory.
- One failed file or a degraded watcher backend never stops MCP or queued work.
</details>

#### Logging during filesystem ingestion

<details>
<summary>What to expect at each log level</summary>

| Level | Events you'll see |
|-------|-------------------|
| `info` | `fs_watch.ready` (startup), `fs_watch.revision` (per-revision outcome: relative path + short revision prefix only), `fs_watch.shutdown` outcome on clean exit |
| `warn` | `fs_watch.degraded` (watcher backend exhausted after bounded backoff) |

The startup scan increments `memory_fs_watch_scan_files_total{outcome="enqueued"}`
only for a newly persisted revision. A known revision counts as `duplicate`,
a read failure as `failed_read`, and a persistence failure as `failed_store`.

Revision events contain relative paths and short revision prefixes only; file
contents and absolute inbox roots never appear in logs except startup
diagnostics.
</details>

### Optional MCP apps surface

Build with `mcp-apps` and select the [operator connection](#operator-connections)
explicitly. Enabling the feature alone keeps the three agent operations.

```bash
MEMORY_MCP_STDIO_CATALOG=operator cargo run --features mcp-apps -- serve
```


### VS Code MCP host example

Run the renderer for the current VS Code schema and copy its JSON into
`.vscode/mcp.json`:

```bash
memory_mcp init --target vscode
```

The generated snippet uses `servers.memory_mcp` with a stdio `command` of
`memory_mcp` and no environment variables. After `cargo build --release` or
`cargo install --path crates/memory-mcp --locked`, the installed binary can be
used directly by the host.

## Remote deployment

`memory_mcp_http` is the multi-user, remote deployment of Memory MCP. Each
authenticated request maps to one Account and one Tenant, then runs against
that Tenant's dedicated storage. Account, tenant, and namespace identities
stay independent; the namespace that holds a Tenant's data is server-generated
and never selectable from a request.

This section is the operator's quick reference. Full environment contract,
request validation, and release gates live in the
[Streamable HTTP SaaS specification](docs/superpowers/specs/2026-08-27-streamable-http-saas.md),
[ADR-0052](docs/adr/0052-streamable-http-saas-profile.md), and the
[operations runbooks](docs/operations/).

### Control plane and web UI

`streamable-http` enables `POST /mcp`, browser sign-in, sessions, account
and operator APIs, and UI support. **The Docker image contains the
browser console. Native download archives serve the APIs only.**
To embed the console in a local build, [supply a UI bundle](#control-plane-ui-asset-packaging).
Remove the obsolete `MEMORY_MCP_HTTP_ENABLE_CONTROL_PLANE` and
`MEMORY_MCP_HTTP_ENABLE_CONTROL_PLANE_UI` settings.

In the OIDC console, create a key or choose **Edit permissions**.
Read and write are the defaults. Withdrawal requires account permission
and recent authentication. See [account key permissions](docs/operations/CREDENTIAL_ROTATION.md#change-permissions-without-rotating-an-account-key).

The browser session and the MCP API key are separate credentials. A user signs
in through the UI, creates an API key, and configures that key in the MCP
client for `POST /mcp`. `MEMORY_MCP_HTTP_OPERATOR_IDENTITIES` is required only
for operator routes, not for normal account or API-key management.

### Browser authentication methods

`MEMORY_MCP_HTTP_AUTH_METHODS` is a comma-separated set drawn from `local`
and `oidc`; an enabled control plane mounts one surface per enabled method
([ADR-0057](docs/adr/0057-additive-browser-auth-methods.md)). Supplying neither
`MEMORY_MCP_HTTP_AUTH_METHODS` nor the deprecated one-release alias
`MEMORY_MCP_HTTP_AUTH_MODE` keeps the historical default of `oidc` alone.

| Set | What it mounts |
|-----|----------------|
| `local` | `/api/v1/auth/local/*` and `/api/v1/admin/*`: locally created administrators sign in with Argon2id passwords and durable database-backed sessions, then provision clients and issue client API keys. |
| `oidc` | `/auth/oidc/*`, `/api/v1/account/*` and `/api/v1/operator/*`: browser sign-in through the identity provider. |
| `local,oidc` | both, and each stays available while the other is used. Adding the provider is one environment change and a restart. |

Each method mounts its own routes. Omit settings for disabled methods.
If you enable `local`, supply the plan version and all seven
[plan limits](docs/operations/LOCAL_ADMIN.md#33-the-seven-plan-limits-and-the-default-plan).
Use HTTPS outside loopback. Create or recover administrators with
`memory_mcp admin create` or `memory_mcp admin recover`.

The CLI and server use the same [key settings](docs/operations/CREDENTIAL_ROTATION.md).
An explicit key takes precedence. `MEMORY_MCP_HTTP_SECRET_KEY` derives
missing keys. In local-only mode, leave all three OIDC-specific keys
unset. The loader derives those slots from the root secret or, if
absent, the session key.

To add a method, configure both methods and restart. To remove `local`,
first verify OIDC operator access. Then follow the
[removal procedure](docs/operations/LOCAL_ADMIN.md#removing-the-local-method-sso-only)
on every replica, running the removal command once per registry. Editing
the environment alone cannot narrow the stored policy. Removal invalidates
all browser sessions.

### Build and run

This example starts the HTTP APIs. Build with `streamable-http` and
add `mcp-apps` for durable app sessions. The Docker image includes both
features and the console. Use your deployment's actual credentials and
a root secret of at least 32 bytes.

```bash
cargo build --release --locked --features streamable-http

MEMORY_MCP_HTTP_PUBLIC_BASE_URL=https://mcp.example.com \
ALLOWED_HOSTS=mcp.example.com \
ALLOWED_ORIGINS=https://mcp.example.com \
MEMORY_MCP_HTTP_TRUSTED_PROXY_CIDRS=10.0.0.0/8,172.16.0.0/12 \
SURREALDB_CONTROL_URL=wss://surreal.example.com/rpc \
SURREALDB_CONTROL_USERNAME=... \
SURREALDB_CONTROL_PASSWORD=... \
SURREALDB_CONTROL_NAMESPACE=control \
SURREALDB_CONTROL_DB=registry \
SURREALDB_TENANT_URL=wss://surreal.example.com/rpc \
SURREALDB_TENANT_USERNAME=... \
SURREALDB_TENANT_PASSWORD=... \
SURREALDB_TENANT_NAMESPACE=tenant \
SURREALDB_TENANT_DB=tenant \
MEMORY_MCP_HTTP_SECRET_KEY=... \
MEMORY_MCP_HTTP_AUTH_METHODS=oidc \
MEMORY_MCP_HTTP_OIDC_ISSUER=https://issuer.example.com \
MEMORY_MCP_HTTP_OIDC_CLIENT_ID=memory_mcp \
MEMORY_MCP_HTTP_REPLICA_ID=node-a \
./target/release/memory_mcp_http
```

### Routes

| Route | Auth | Use |
|---|---|---|
| `POST /mcp` | Bearer API key | MCP Streamable HTTP, dual-era: modern `2026-07-28` and legacy `2025-11-25` and earlier, selected per request on one route. Stateless — no `Mcp-Session-Id`, no configuration switch. Only `POST` is accepted; `GET`/`DELETE` return `405`. See [ADR-0071](docs/adr/0071-dual-era-mcp-http-profile.md). |
| `/api/v1/account/*` | Browser session + CSRF | Self-service: API keys, linked identities, profile, account deletion |
| `/api/v1/operator/*` | OIDC operator + CSRF + recent-auth | Operator-only: provisioning retry, suspend, resume, purge, reembed, recovery. `reembed` rewrites a whole tenant namespace's vectors — irreversible; see [ADR-0077](docs/adr/0077-http-embedding-maintenance.md) |
| `/auth/oidc/*` | OIDC flow | Login, callback, logout |
| `/api/v1/auth/local/*` | Local administrator password | Administrator login, activation, password reset |
| `/api/v1/admin/*` | Local administrator session + CSRF | Client provisioning, key issuance and revocation, suspend and resume; optional, expensive `GET /api/v1/admin/heap` allocator report when `MEMORY_MCP_HTTP_HEAP_DUMP_ENABLED=true` |
| `/health/live`, `/health/ready` | Public | Process liveness and admission readiness |
| `/metrics` | Public (no app auth) | Prometheus scrape (enabled by the `streamable-http` profile). Restrict at the reverse proxy or network layer. |
| `/` and SPA fallback | Public | Browser console when the build includes a UI bundle |

Which of these exist depends on the configured method set, and a disabled method mounts nothing. `/auth/oidc/*`, `/api/v1/account/*` and `/api/v1/operator/*` appear only while `oidc` is enabled; `/api/v1/auth/local/*` and `/api/v1/admin/*` only while `local` is. The paths of a disabled method return `404`, not an unauthenticated route.

"Public" is about application auth only. The `Host`/`Origin` allowlist is
enforced on every row above, including `/` and the SPA fallback: it is a property
of the deployment boundary, so the middleware is layered after every route and
the fallback, not onto whichever routes happen to mount first.
`Origin` is checked when the header is present (a browser navigation does not
send one). Both values are matched verbatim against the raw header, so a
non-default port must be part of the allowlisted entry.

### Authentication

MCP requests authenticate with a Bearer API key issued per Account. The
server-generated key has the shape `mem_sk_<key_id>_<256-bit-secret>`; the
secret is shown once and never recoverable. The active-key limit comes from
the configured plan. Revocation is durable immediately and externally
effective within the documented bound. Account APIs cannot grant operator
status.

Browser control-plane endpoints authenticate with a secure server-side
session cookie (HttpOnly, SameSite). The session has both an idle and an
absolute expiry and rotates after login. Destructive actions require recent
authentication, typically within ten minutes.

OIDC signs in browser control-plane sessions while `oidc` is enabled, and the
binary requires the `MEMORY_MCP_HTTP_OIDC_*` values for it. It refuses those
variables when the set omits `oidc`: a provider that is configured but not
enabled is a deployment that believes it has SSO when it does not. OIDC login
uses Authorization Code with PKCE, exact issuer and audience validation,
encrypted state and nonce, and an algorithm allowlist. The browser session and
MCP API keys are independent: a browser session never authenticates `POST /mcp`,
and an API key never authenticates the control plane.

The issuer is contacted at startup for its discovery document, so an
`oidc`-enabled deployment needs the provider reachable to boot at all: an
unreachable issuer is a startup failure, not a degraded login. A set without
`oidc` makes no outbound request, so a local-only deployment depends on no
external service.

An Account can hold several external identities. `POST
/api/v1/account/identity_links` starts a provider round trip and attaches
whatever identity the provider then attests to; `GET` on the same path lists the
current ones, and `DELETE /api/v1/account/identity_links/{id}` removes one. Both
need recent authentication, an Account's last identity cannot be removed, and
every change is written to the audit log. The embedded console does not expose
this, so it is an API-only surface.

The browser operator API uses `MEMORY_MCP_HTTP_OPERATOR_IDENTITIES`,
an allowlist of `issuer|hex(subject_verifier)` entries. Operators
audit, retry, suspend, resume, purge and inspect recovery status.
Use `GET /api/v1/operator/recovery/status` to check tenant deletion recovery.
The response contains a single `status` field. `ok` means no deletions are
pending. `pending` includes work with a live lease. `stalled` means at least
one deletion started five or more minutes ago and has no live lease.
A failed registry read returns HTTP 503 with `status: "unavailable"`.
Check the registry and worker logs before drawing conclusions about recovery.

The [MCP operator catalog](#operator-connections) has a separate API key
allowlist.

### Reverse proxy

The backend listens on `0.0.0.0:8080` by default. Production terminates TLS at
a reverse proxy. The proxy must:

- Disable response buffering for `POST /mcp` and set the proxy's read timeout
  above the ordinary request deadline
- Apply a separate, longer idle policy to long-lived `subscriptions/listen`
  streams; the ordinary deadline does not apply to them
- Enforce host and origin from the configured allowlists
- Restrict `/metrics` to your metrics network
- Not rewrite MCP mirrored headers

Wildcard origins are rejected at startup. Missing `Origin` is accepted only
for non-browser MCP clients.

### Deploying under a path prefix

`memory_mcp_http` can live entirely under one path prefix so the host root
stays free for other services (see
`docs/superpowers/specs/2026-09-23-path-prefix-deployment.md`). There is no
separate knob: the path of `MEMORY_MCP_HTTP_PUBLIC_BASE_URL` *is* the prefix.

One value configures the prefix:

- runtime: `MEMORY_MCP_HTTP_PUBLIC_BASE_URL=https://mcp.example/memory`
  (the server answers only under `/memory`, `308`-canonicalizes
  `/memory/` → `/memory`, `404`s every root path, and stamps the mount base
  into the served UI bundle at startup).

The UI bundle is **relocatable**: it is always built with the placeholder
`dx bundle --base-path /__memory_mcp_base__`, and `memory_mcp_http` replaces
that sentinel with the path of `MEMORY_MCP_HTTP_PUBLIC_BASE_URL` in every
prefix-dependent asset of the embedded bundle when the router is assembled
(`index.html` asset URLs, the `DIOXUS_ASSET_ROOT` meta, and the JS loader's
hashed WASM URL). One image therefore serves the origin root and any
prefix; changing the prefix is a configuration change and needs no rebuild. A
bundle without the sentinel is rejected at startup unless the deployment is at
the origin root.

The OIDC redirect URI keeps its canonical path under the prefix
(`https://mcp.example/memory/auth/oidc/callback`) — register exactly that at
the identity provider.

Reverse-proxy contract (Pangolin): route the prefix **without rewriting** —
`/memory` → `http://127.0.0.1:8080` forwards `/memory/mcp`,
`/memory/api/v1/...` etc. unchanged. The MCP endpoint is
`https://mcp.example/memory/mcp` (give clients the full URL; if a client
appends `/mcp` itself, give it `https://mcp.example/memory`).

With a prefix set, session cookies are `__Secure-` scoped to `Path={base}/`
so sibling services on the same host never receive them; at the origin root
the `__Host-` + `Path=/` contract is kept.

### Capacity and quotas

The HTTP profile enforces admission limits at the edge (per-tenant and
global), separate subscription and ordinary-request budgets, and a tunable
runtime pool. Quota overage returns HTTP `429` with a `Retry-After` header
and a `guidance` field. Public launch requires remote SurrealDB and explicit
quota values for `signup_mode=open`:

```text
MEMORY_MCP_HTTP_MAX_INGESTED_BYTES
MEMORY_MCP_HTTP_MAX_EPISODE_COUNT
MEMORY_MCP_HTTP_INGEST_PER_MINUTE
MEMORY_MCP_HTTP_MAX_OPEN_APP_SESSIONS
MEMORY_MCP_HTTP_MAX_ACTIVE_API_KEYS
MEMORY_MCP_HTTP_PER_TENANT_REQUEST_CONCURRENCY
MEMORY_MCP_HTTP_EXTRACTION_CONCURRENCY
```

For open signup these seed the `free` plan at version 1 when no plan exists; the `local` method publishes `local_plan_v{version}` instead. An existing
durable plan is never overwritten.

### Long-lived streams

Agent connections do not accept resource subscriptions. Use the dedicated
operator connection for app resources. For long writes follow the
[remember task protocol](#mcp-tasks-optional). A task can outlive the request.

App Sessions, durable Tasks, and the change-event outbox have separate,
configurable retention and queue limits. The full list of `MEMORY_MCP_HTTP_*`
tuning variables lives in the specification.

### Account deletion

The user-driven deletion flow is irreversible. After recent OIDC
re-authentication, the user confirms with a typed phrase and a one-use token.
The server revokes live API keys and browser sessions, transitions the
Account and Tenant to terminal deletion states, and preserves a durable
tombstone so the namespace binding is never reused. Memory records are
invalidated; only ephemeral Task and App Session rows are physically removed
after their normal retention/TTL window. There is no cancellation window.

### Multi-replica deployments

Set `MEMORY_MCP_HTTP_REPLICA_ID` to a stable deployment identity. Without it,
the process falls back to a PID-based identity, which is safe only for a
single process. Workers across replicas coordinate durable work through
fenced leases; a stable replica ID makes lease ownership observable.

### Storage backends

`mem://` is test-only. `surrealkv://` works for development, demos, and
single-process tests. The legacy `rocksdb://` alias is accepted but also uses
SurrealKV. Public production requires remote SurrealDB. The embedded profile
emits a startup warning and is not HA, not rolling, and not horizontally
scalable.

### Before opening ingress

Confirm the reverse proxy enforces TLS, host, and origin. Confirm
`/metrics` is restricted. Run the conformance suite. Complete the
[operations runbooks](docs/operations/) (restore drill, credential rotation)
and the §20.5 release evidence for open signup.

## Offline agent memory upgrade

Use `agent-upgrade prepare` for the v3 agent memory format on stopped
SurrealKV stores. An **upgrade** includes backup, rehearsal, data and grant
migrations, reconciliation and a read check. A **migration** is one change to
the schema or stored records. Compatible additive migrations still run at startup.

On v3 stores through migration 074, the next catalog upgrade changes Russian
full-text analysis and synchronously rebuilds four indexes. Allow a maintenance
window and follow the [migration 075 runbook](docs/operations/CYRILLIC_FTS_UPGRADE.md)
before starting the new binary.

Stop every writer and prevent automatic restarts. Keep an independent backup.
Choose **one** command for the storage profile and a fresh destination outside
the input. See the [operator procedure](docs/operations/RESTORE_DRILL.md#automatic-offline-preparation)
for space requirements, HTTP bindings, recovery and the cutover boundary.

```sh
# Primary store
MEMORY_LOG_FORMAT=json memory_mcp agent-upgrade prepare \
  --source /drill/primary --namespace main --database memory \
  --destination /drill/primary-run

# HTTP, with both configured storage URLs pointing to stopped local SurrealKV stores
MEMORY_LOG_FORMAT=json memory_mcp_http agent-upgrade prepare \
  --destination /drill/http-run
```

Require exit zero, `READY` and a matching `ready.json`. Only `converted/` is
a candidate for the service. Preparation leaves the original in place and
keeps traffic closed. On `RESUMABLE` or `BLOCKED` preserve the run and follow
the [upgrade diagnostics](docs/operations/LOGGING.md#offline-upgrade-events).
Use the separate procedure below for the older SurrealDB engine transition.

## Upgrade to v1.40.0

This procedure covers the historical **SurrealDB 3** storage transition.
For current deployments use the [agent upgrade](#offline-agent-memory-upgrade).

Memory MCP 1.40.0 replaced embedded RocksDB (`kv-rocksdb` and `RocksDb`) with
SurrealKV (`kv-surrealkv` and `SurrealKv`). This breaks source integrations
that configure SurrealDB directly; replace those feature and type names. The
application-level `rocksdb://` URL remains accepted as a compatibility alias,
but it now opens SurrealKV. Use `surrealkv://` in new local URL configuration.

### Embedded stores

First decide which physical stores the running profile uses:

- The stdio server has one primary store. Its directory comes from
  `SURREALDB_DATA_DIR`, the path in a local `SURREALDB_URL`, or the resolved
  default, in that order. A remote `SURREALDB_URL` does not need local
  conversion.
- The HTTP server has a control Registry target and a tenant target, configured
  by `SURREALDB_CONTROL_URL` and `SURREALDB_TENANT_URL`. For file-backed targets,
  the path in each URL identifies its local store. Back up every distinct path;
  if both URLs resolve to the same physical directory, make one copy. Remote
  targets do not need local conversion. The stdio `SURREALDB_DATA_DIR` does not
  select either HTTP target.

Before converting an embedded SurrealDB 3 store, follow these steps.

1. Schedule downtime and stop every process that can write to each store,
   including stdio servers, HTTP servers, filesystem ingestion, admin commands,
   and other application instances.
2. While all writers are stopped, make a complete cold copy of every distinct
   store directory. Preserve the full directory contents and permissions. On a
   separate disposable path, restore a copy with v1.39.0 and check known records.
   Rehearse the v1.40.0 conversion on another copy. A checksum alone does not
   show that a backup can be restored.
3. Allow disk space for the external backup and for the old and converted files
   to coexist. The first conversion can take a long time. Increase the process
   and supervisor restart timeouts so they do not kill and restart it repeatedly.
4. Keep the application offline and run the pre-start maintenance command
   before starting the service. For an embedded SurrealDB 3 store, set
   `SURREAL_EXPERIMENTAL_UPGRADE_FROM_3X=true` on this command so SurrealDB can
   convert the store and the command can finish schema and index maintenance:

   ```bash
   # Stdio primary store
   env SURREAL_EXPERIMENTAL_UPGRADE_FROM_3X=true memory_mcp surrealdb-v4-maintenance --role primary

   # HTTP Registry and configured ready tenant stores
   env SURREAL_EXPERIMENTAL_UPGRADE_FROM_3X=true memory_mcp_http surrealdb-v4-maintenance
   ```

   Fresh stores do not need the conversion flag. If conversion or maintenance is
   interrupted, keep the flag enabled and rerun the command while the application
   remains offline. After it succeeds, remove the flag and start the service.

   An interrupted index rebuild leaves the maintenance claim incomplete and the
   index reporting an aborted build. Once every other v4 process is stopped and
   you have confirmed that no server-side rebuild is still running, rerun the
   command with both recovery flags:

   ```bash
   # Stdio primary store
   env SURREAL_EXPERIMENTAL_UPGRADE_FROM_3X=true memory_mcp surrealdb-v4-maintenance \
     --role primary --recover-ambiguous --confirm-no-prior-submitter-can-resume

   # HTTP Registry and configured ready tenant stores
   env SURREAL_EXPERIMENTAL_UPGRADE_FROM_3X=true memory_mcp_http surrealdb-v4-maintenance \
     --recover-ambiguous --confirm-no-prior-submitter-can-resume
   ```

   The recovery run rebuilds the aborted index from the start. Give it enough
   time: one rebuild is bounded by `SURREALDB_V4_MAINTENANCE_TIMEOUT_SECS`
   (default `1800`), which a large fact or embedding table may need raised.
   Without the flags, an interrupted or aborted rebuild keeps startup closed.
5. Keep the external backup. Do not delete `_rocksdb_backup/`; it is not a
   substitute for the coordinated backup set.

Conversion is one-way for the old SurrealDB 3 SDK. Never point v1.39.0 or another SurrealDB 3
binary at a converted directory. If you need to roll back, stop every v4 process
and restore the complete pre-upgrade backup set into clean, separate directories,
then configure the old binary to use those restored paths. Do not overlay a
backup onto converted files. Writes made after the backup are absent from the
restored copy.

### Remote servers and v4 index maintenance

The [remote compatibility job](docs/operations/CI.md#remote-database-checks)
tests SurrealDB 4.1.5. The v3.2.1 release used 4.0.1 for that check.
The historical v1.40.0 migration also tested 3.3.5. Current CI excludes
3.x. The embedded conversion setting has no effect on a remote server.

Before applying the catalog to a remote v4 database, schedule a maintenance
window. Stop older writers and check that all nodes sharing the store run v4.
The application cannot pause writers across the cluster. Even a fresh v4
database requires explicit permission to rebuild indexes. Run the command
for each role you operate.

```bash
# Stdio primary database
env SURREALDB_ALLOW_REMOTE_V4_INDEX_REBUILD=true memory_mcp surrealdb-v4-maintenance --role primary

# HTTP control Registry and ready tenant databases
env SURREALDB_ALLOW_REMOTE_V4_INDEX_REBUILD=true memory_mcp_http surrealdb-v4-maintenance
```

Keep the acknowledgement set when starting the v4 application. If maintenance
reports an ambiguous interruption, keep the application offline and follow its
recovery instructions. Do not authorize recovery until every earlier submitter
has stopped and no server-side rebuild can still resume. Remote server upgrades
remain the remote operator's responsibility.

### Fact access statistics upgrade

Migration `057_fact_access_isolation` moves mutable access statistics to a
separate table while retaining the fact fields for rollback. Before upgrading an
existing database, stop older writers and workers, verify a closed-store backup,
and follow the [fact access upgrade and rollback runbook](docs/operations/FACT_ACCESS_UPGRADE.md).
Switch readers and writers together; mixed old and new writers are unsupported.

## Configuration

Configuration is loaded from environment variables. There is no config file and no
`.env` is loaded automatically. The process reads the environment it was started
with, so a variable must be exported into it (or placed in the container's
`environment:` block, as `compose.yaml` does).

### Environment variable index

Every operator-facing variable, in alphabetical order, in one of two tables.
`Required` is one of:

- **Yes** — startup fails without it.
- **Conditional** — required only under the condition named in the row.
- **No** — a default always exists.

The **Details** column links to the section carrying the full description, accepted
values, and failure behavior. Test-only, benchmark, and CI variables are not
operator configuration and are listed under
[Not operator configuration](#not-operator-configuration).

The first table holds every variable the server may require at startup — each
`Yes` and `Conditional` row. The optional ones follow in a collapsed block, each
still marked `No`.

| Variable | Group | Required | Details |
| --- | --- | --- | --- |
| `ALLOWED_HOSTS` | HTTP ingress | Yes | [Streamable HTTP](#streamable-http-environment-variables) |
| `ALLOWED_ORIGINS` | HTTP ingress | Yes | [Streamable HTTP](#streamable-http-environment-variables) |
| `EMBEDDINGS_MODEL` | Embeddings | Conditional | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `MEMORY_MCP_API_KEY_PEPPER` | HTTP secrets | Conditional | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_CSRF_KEY` | HTTP secrets | Conditional | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_EXTRACTION_CONCURRENCY` | Plan limits | Conditional | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_IDENTITY_INDEX_KEY` | HTTP secrets | Conditional | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_INGEST_PER_MINUTE` | Plan limits | Conditional | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_LOCAL_DEFAULT_PLAN_VERSION` | HTTP auth | Conditional | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_MAX_ACTIVE_API_KEYS` | Plan limits | Conditional | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_MAX_EPISODE_COUNT` | Plan limits | Conditional | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_MAX_INGESTED_BYTES` | Plan limits | Conditional | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_MAX_OPEN_APP_SESSIONS` | Plan limits | Conditional | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_OIDC_AUDIENCE` | HTTP auth | Conditional | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_OIDC_CLIENT_ID` | HTTP auth | Conditional | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_OIDC_ISSUER` | HTTP auth | Conditional | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_OIDC_NONCE_KEY` | HTTP secrets | Conditional | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_OIDC_STATE_KEY` | HTTP secrets | Conditional | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_PER_TENANT_REQUEST_CONCURRENCY` | Plan limits | Conditional | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_PUBLIC_BASE_URL` | HTTP ingress | Yes | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_SECRET_KEY` | HTTP secrets | Conditional | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_SESSION_KEY` | HTTP secrets | Conditional | [Streamable HTTP](#streamable-http-environment-variables) |
| `SURREALDB_CONTROL_DB` | HTTP storage | Yes | [Streamable HTTP](#streamable-http-environment-variables) |
| `SURREALDB_CONTROL_NAMESPACE` | HTTP storage | Yes | [Streamable HTTP](#streamable-http-environment-variables) |
| `SURREALDB_CONTROL_PASSWORD` | HTTP storage | Yes | [Streamable HTTP](#streamable-http-environment-variables) |
| `SURREALDB_CONTROL_URL` | HTTP storage | Yes | [Streamable HTTP](#streamable-http-environment-variables) |
| `SURREALDB_CONTROL_USERNAME` | HTTP storage | Yes | [Streamable HTTP](#streamable-http-environment-variables) |
| `SURREALDB_PASSWORD` | Storage | Conditional | [Storage variables and defaults](#storage-variables-and-defaults) |
| `SURREALDB_TENANT_DB` | HTTP storage | Yes | [Streamable HTTP](#streamable-http-environment-variables) |
| `SURREALDB_TENANT_NAMESPACE` | HTTP storage | Yes | [Streamable HTTP](#streamable-http-environment-variables) |
| `SURREALDB_TENANT_PASSWORD` | HTTP storage | Yes | [Streamable HTTP](#streamable-http-environment-variables) |
| `SURREALDB_TENANT_URL` | HTTP storage | Yes | [Streamable HTTP](#streamable-http-environment-variables) |
| `SURREALDB_TENANT_USERNAME` | HTTP storage | Yes | [Streamable HTTP](#streamable-http-environment-variables) |
| `SURREALDB_URL` | Storage | Conditional | [Storage variables and defaults](#storage-variables-and-defaults) |
| `SURREALDB_USERNAME` | Storage | Conditional | [Storage variables and defaults](#storage-variables-and-defaults) |

<details>
<summary>Optional variables (Required: No — a default always exists)</summary>

| Variable | Group | Required | Details |
| --- | --- | --- | --- |
| `ANNO_MAX_INPUT_BYTES` | NER | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `EMBEDDINGS_API_KEY` | Embeddings | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `EMBEDDINGS_AUTO_RECOVERY` | Embeddings | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `EMBEDDINGS_BASE_URL` | Embeddings | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `EMBEDDINGS_ENABLED` | Embeddings | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `EMBEDDINGS_MAX_TOKENS` | Embeddings | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `EMBEDDINGS_MODEL_DIR` | Embeddings | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `EMBEDDINGS_PROVIDER` | Embeddings | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `EMBEDDINGS_RECOVERY_INTERVAL_SECS` | Embeddings | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `EMBEDDINGS_SIMILARITY_THRESHOLD` | Embeddings | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `EMBEDDINGS_TIMEOUT_SECS` | Embeddings | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `ENTITY_FUZZY_THRESHOLD` | Entity resolution | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `GLINER_BATCH_SIZE` | NER | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `GLINER_DEVICE` | NER | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `GLINER_MAX_BATCH_TOKENS` | NER | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `LIFECYCLE_ARCHIVAL_AGE_DAYS` | Lifecycle | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `LIFECYCLE_ARCHIVAL_INTERVAL_SECS` | Lifecycle | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `LIFECYCLE_DECAY_HALF_LIFE_DAYS` | Lifecycle | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `LIFECYCLE_DECAY_INTERVAL_SECS` | Lifecycle | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `LIFECYCLE_DECAY_THRESHOLD` | Lifecycle | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `LIFECYCLE_ENABLED` | Lifecycle | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `MEMORY_CLAIM_CANDIDATE_PAGE_SIZE` | Claim reconciliation | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `MEMORY_CLAIM_INLINE_BUDGET_MS` | Claim reconciliation | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `MEMORY_CLAIM_INLINE_CANDIDATE_LIMIT` | Claim reconciliation | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `MEMORY_CLAIM_ROLLOUT_STAGE` | Claim reconciliation | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `MEMORY_CONTEXT_CACHE_BYTES` | Memory cache | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `MEMORY_HOOK_ADAPTER_ID` | Hooks | No | [Agent memory lifecycle hooks](#agent-memory-lifecycle-hooks) |
| `MEMORY_HOOK_CONTENT` | Hooks | No | [Agent memory lifecycle hooks](#agent-memory-lifecycle-hooks) |
| `MEMORY_HOOK_MAX_TRANSCRIPT_LINES` | Hooks | No | [Agent memory lifecycle hooks](#agent-memory-lifecycle-hooks) |
| `MEMORY_HOOK_POLICY_TAGS` | Hooks | No | [Agent memory lifecycle hooks](#agent-memory-lifecycle-hooks) |
| `MEMORY_HOOK_RECALL_FORMAT` | Hooks | No | [Agent memory lifecycle hooks](#agent-memory-lifecycle-hooks) |
| `MEMORY_HOOK_SESSION_ID` | Hooks | No | [Agent memory lifecycle hooks](#agent-memory-lifecycle-hooks) |
| `MEMORY_HOOK_SOURCE_TYPE` | Hooks | No | [Agent memory lifecycle hooks](#agent-memory-lifecycle-hooks) |
| `MEMORY_HOOK_VERBOSE` | Hooks | No | [Agent memory lifecycle hooks](#agent-memory-lifecycle-hooks) |
| `MEMORY_INGESTION_INBOX` | Filesystem ingestion | No | [Filesystem ingestion](#filesystem-ingestion) |
| `MEMORY_LOG_COLOR` | Logging | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `MEMORY_LOG_FILE` | Logging | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `MEMORY_LOG_FORMAT` | Logging | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `MEMORY_LOG_TARGETS` | Logging | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `MEMORY_MCP_HTTP_AUTH_METHODS` | HTTP auth | No | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_AUTH_MODE` | HTTP auth | No | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_BIND` | HTTP ingress | No | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_BODY_LIMIT` | HTTP limits | No | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_DATA_DIR` | HTTP storage | No | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_GLOBAL_REQUEST_LIMIT` | HTTP limits | No | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_HEAP_DUMP_ENABLED` | HTTP diagnostics | No | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_MAINTENANCE_CLIENT_CAPACITY` | HTTP limits | No | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_MAINTENANCE_CLIENT_IDLE_TTL_SECS` | HTTP limits | No | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_MAINTENANCE_CLIENT_METADATA_BYTES` | HTTP limits | No | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_MAINTENANCE_PARALLELISM` | HTTP limits | No | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_OIDC_ALLOWED_ALG` | HTTP auth | No | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_OIDC_REDIRECT_URI` | HTTP auth | No | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_OPERATOR_IDENTITIES` | HTTP auth | No | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_OPERATOR_KEY_IDS` | HTTP MCP catalog | No | [Operator connections](#operator-connections) |
| `MEMORY_MCP_HTTP_POOL_CAP` | HTTP limits | No | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_PREFLIGHT_BYTES` | HTTP limits | No | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_PREFLIGHT_REQUEST_LIMIT` | HTTP limits | No | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_REPLICA_ID` | HTTP limits | No | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_REQUEST_DEADLINE_SECS` | HTTP limits | No | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_RUNTIME_ACTIVATION_TIMEOUT_SECS` | HTTP limits | No | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_RUNTIME_CAPACITY_WAIT_MS` | HTTP limits | No | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_RUNTIME_IDLE_TTL_SECS` | HTTP limits | No | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_SHUTDOWN_GRACE_SECS` | HTTP limits | No | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_SIGNUP_MODE` | HTTP auth | No | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_SUBSCRIPTION_AUTH_RECHECK_SECS` | HTTP limits | No | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_SUBSCRIPTION_LIMIT` | HTTP limits | No | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_SUBSCRIPTION_QUEUE_CAPACITY` | `usize` | `64` | Per-stream queue capacity. Each poll reads up to this many outbox events, capped at 256. Larger bursts continue on subsequent polls. |
| `MEMORY_MCP_HTTP_SUBSCRIPTION_QUEUE_CAPACITY` | HTTP limits | No | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_TASK_QUEUE_CAPACITY` | HTTP limits | No | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_TASK_RETENTION_SECS` | HTTP limits | No | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_TASK_SYNC_MAX_BYTES` | HTTP limits | No | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_HTTP_TRUSTED_PROXY_CIDRS` | HTTP ingress | No | [Streamable HTTP](#streamable-http-environment-variables) |
| `MEMORY_MCP_IMAGE` | Docker Compose | No | [Docker Compose](#docker-compose-streamable-http-linux-x64) |
| `MEMORY_MCP_MEM_LIMIT` | Docker Compose | No | [Docker Compose](#docker-compose-streamable-http-linux-x64); server container `mem_limit`, default `768m` |
| `MEMORY_MCP_SERVER_CMD` | Hooks | No | [Agent memory lifecycle hooks](#agent-memory-lifecycle-hooks) |
| `MEMORY_MCP_SERVER_CWD` | Hooks | No | [Agent memory lifecycle hooks](#agent-memory-lifecycle-hooks) |
| `MEMORY_MCP_STDIO_CATALOG` | Stdio | No | [Operator connections](#operator-connections) |
| `MEMORY_MCP_STDIO_GRANTS` | Stdio | No | [Local grants](#run) |
| `MEMORY_PROMETHEUS_LISTEN_ADDR` | Metrics | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `MEMORY_QUERY_EMBEDDING_CACHE_BYTES` | Memory cache | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `NER_CACHE_DIR` | NER | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `NER_EXTRACTOR` | NER | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `NER_IDLE_UNLOAD_SECS` | NER | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `NER_LABELS` | NER | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `NER_MAX_CONCURRENCY` | NER | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `NER_THRESHOLD` | NER | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `QUERY_LOGGING_ENABLED` | Query analytics | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `QUERY_LOG_RETENTION_DAYS` | Query analytics | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `RETRIEVAL_RERANKER_ADMISSION_FLOOR` | Embeddings | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `RETRIEVAL_RERANKER_MODEL_DIR` | Embeddings | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `RUST_LOG` | Logging | No | [Advanced runtime overrides](#advanced-runtime-overrides) |
| `SURREALDB_ALLOW_REMOTE_V4_INDEX_REBUILD` | Storage | No | [Upgrade to v1.40.0](#upgrade-to-v1400) |
| `SURREALDB_V4_MAINTENANCE_TIMEOUT_SECS` | Storage | No | [Upgrade to v1.40.0](#upgrade-to-v1400) |
| `SURREALDB_DATA_DIR` | Storage | No | [Storage variables and defaults](#storage-variables-and-defaults) |
| `SURREALDB_DB_NAME` | Storage | No | [Storage variables and defaults](#storage-variables-and-defaults) |
| `SURREALDB_EMBEDDED` | Storage | No | [Storage variables and defaults](#storage-variables-and-defaults) |
| `SURREALDB_EMBEDDING_DIMENSION` | Embeddings | No | [Storage variables and defaults](#storage-variables-and-defaults) |
| `SURREALDB_MEM_LIMIT` | Docker Compose | No | [Docker Compose](#docker-compose-streamable-http-linux-x64); SurrealDB container `mem_limit`, default `512m` |
| `SURREALDB_NAMESPACE` | Storage | No | [Storage variables and defaults](#storage-variables-and-defaults) |
| `SURREAL_EXPERIMENTAL_UPGRADE_FROM_3X` | Storage | No | [Upgrade to v1.40.0](#upgrade-to-v1400) |

</details>

Variables that are retired, removed, or ignored are collected under
[Removed and ignored variables](#removed-and-ignored-variables).

### Storage variables and defaults

These are read by the stdio/local profile (`memory_mcp serve`). HTTP uses the
`SURREALDB_CONTROL_*` and `SURREALDB_TENANT_*` targets instead, except that
`SURREAL_EXPERIMENTAL_UPGRADE_FROM_3X` also enables conversion for embedded HTTP
targets. See [Streamable HTTP environment variables](#streamable-http-environment-variables).

Some of the variables below are also honoured by an HTTP build, but not all,
and not by the same code path — check the row before assuming one applies:

| Variable | In an HTTP build | How |
| --- | --- | --- |
| `RUST_LOG` | Yes | Read directly by the logging layer in every profile, not through the stdio config path. |
| `MEMORY_LOG_FORMAT`, `MEMORY_LOG_COLOR`, `MEMORY_LOG_TARGETS` | Yes | Read by the logging layer in every profile, at startup, before the subscriber is built. |
| `LIFECYCLE_*` | Yes | Read by `resolve_deployment_policy` and applied to every tenant service. In HTTP the decay, archival and community passes run as a **process-level scheduler job** over the ready tenants, on the intervals `LIFECYCLE_DECAY_INTERVAL_SECS` / `LIFECYCLE_ARCHIVAL_INTERVAL_SECS`, registered only when `LIFECYCLE_ENABLED` is on. Per-tenant background workers are still not spawned — the pool evicts idle tenants and a worker tied to a runtime would outlive it — which is why HTTP walks tenants the way the embedding backfill does. |
| `QUERY_LOGGING_ENABLED`, `QUERY_LOG_RETENTION_DAYS` | Yes | Read by `resolve_deployment_policy` and applied to every tenant service, so `assemble_context` persists `query_log` rows in HTTP exactly as it does in the stdio profile. |
| `MEMORY_CLAIM_*` | Yes | Read by `resolve_deployment_policy` and applied to every tenant service. An invalid value is a startup error in **both** profiles. |

| Variable | Type | Default | Required | Description |
| --- | --- | --- | --- | --- |
| `SURREALDB_DB_NAME` | string | `memory` | No | Database name |
| `SURREALDB_NAMESPACE` | string | `main` | No | One namespace; changing it takes effect after restart and never moves data |
| `SURREALDB_USERNAME` | string | `root` (embedded); explicit value required (remote) | Conditional | Database username. Required in remote mode |
| `SURREALDB_PASSWORD` | string | `root` (embedded); explicit value required (remote) | Conditional | Database password. Required in remote mode |
| `SURREALDB_URL` | URL | unset (embedded) | Conditional | Remote `ws`, `wss`, `http`, or `https` URL, or local file-backed `surrealkv://` URL. The legacy `rocksdb://` alias also opens SurrealKV |
| `SURREALDB_EMBEDDED` | boolean | inferred from `SURREALDB_URL` | No | Explicit `true`/`false`; remote URLs select remote mode and all other URLs select embedded mode when unset |
| `SURREALDB_DATA_DIR` | path | local URL path; else `$XDG_DATA_HOME/memory_mcp`; else `$HOME/.local/share/memory_mcp`; else `./.memory_mcp` (embedded); unset (remote config) | No | Explicit embedded data directory; takes precedence over a local `SURREALDB_URL`. An existing executable-relative `data/surrealdb` directory may be reused for compatibility, and the effective default root also backs local model caches |
| `SURREAL_EXPERIMENTAL_UPGRADE_FROM_3X` | boolean | `false` | No | Allows embedded SurrealDB 4 to convert an existing SurrealDB 3 store. Set during conversion and any retry; fresh stores and remote servers do not need it. See [Upgrade to v1.40.0](#upgrade-to-v1400) |
| `SURREALDB_ALLOW_REMOTE_V4_INDEX_REBUILD` | boolean | `false` | Conditional | Explicit acknowledgement for remote v4 catalog and index maintenance. Remote-only; see [Streamable HTTP environment variables](#streamable-http-environment-variables) |
| `SURREALDB_V4_MAINTENANCE_TIMEOUT_SECS` | unsigned integer | `1800` | No | Time limit in seconds for each migration script, each separate SurrealDB 4 maintenance rebuild and each wait for a build. Size it for the slowest whole script, which can rebuild several indexes. A shorter request deadline still applies. Zero or an invalid value selects the default. |
| `SURREALDB_EMBEDDING_DIMENSION` | unsigned integer | unset | No | Existing vector dimension override; the provider fallback is `384` for `local-candle` and `1536` for other embedding providers |

The default local path uses embedded SurrealKV with no external service,
credential, or model download required to start storage. Remote mode requires a
valid URL and non-empty explicit username and password. NER defaults to the
in-process Anno backend; `zero-config` does not mean the binary has no dependencies.

### Filesystem ingestion

| Variable | Type | Default | Required | Description |
| --- | --- | --- | --- | --- |
| `MEMORY_INGESTION_INBOX` | absolute directory path | unset (ingestion disabled) | No | Enables filesystem ingestion inside `serve`. Requires the `fs-watch` feature, which is on by default |

The path is validated strictly at startup, and each rule has its own error so a
misconfiguration names itself: it must be non-empty, **absolute**, point to an
**existing** directory, **not be a symlink**, and be **readable** (the directory
must list). `~` and `$HOME` are never expanded and the path is never
canonicalized — pass the literal path you want ingested, and let your shell do
the expansion:

```bash
MEMORY_INGESTION_INBOX="$HOME/notes" memory_mcp serve
```

Leaving it unset is the normal case and changes nothing at startup. Setting it on
a binary built **without** the `fs-watch` feature is a startup error rather than a
silent no-op. The HTTP profile rejects this variable at startup: filesystem
ingestion is a stdio-only path, so a value set in the HTTP environment fails
startup rather than being ignored. The revision and deduplication behavior, supported file types, and MCP
host examples are covered under
[Filesystem ingestion](#filesystem-ingestion-optional-inside-serve) in the Quick
start section above.

### Advanced runtime overrides

The following settings are optional for power users. They are read by the same executable used by the no-configuration quick start.

| Variable | Type | Default | Description |
| --- | --- | --- | --- |
| `RUST_LOG` | string | `info` | Logging level. A comma-separated list of directives: a bare level (`trace`, `debug`, `info`, `warn`, `error`; `warning` aliases `warn`) sets the default, and `prefix=level` sets it for the events whose `op` starts with that prefix at a dot boundary. The most specific prefix wins, and an unparseable directive is ignored rather than taking the rest of the list with it. An unknown level falls back to `info`. Example: `RUST_LOG=info,oidc=debug,ner=warn` turns the OIDC callback up without turning up the extraction pipeline. It selects this service's events only: third-party `tracing` output (the embedded database, HTTP clients) is capped at `warn` and is not raised by this variable |
| `MEMORY_LOG_FORMAT` | `text` \| `json` | `text` | Output encoding. `text` is the single human-readable line; `json` is newline-delimited JSON, one object per event, for a log collector. Read at startup, in **both** profiles; an unknown value falls back to `text` |
| `MEMORY_CONTEXT_CACHE_BYTES` | positive unsigned integer | `4194304` HTTP; `16777216` stdio/local | Maximum estimated retained bytes per context cache. HTTP applies the budget independently to each tenant runtime; stdio/local applies it to its single service. The estimate counts owned capacities and fixed node allowances, not exact RSS. Oversized results are returned normally but bypass cache retention; zero is a startup error |
| `MEMORY_QUERY_EMBEDDING_CACHE_BYTES` | positive unsigned integer | `2097152` | Maximum estimated retained bytes in the query-embedding cache. HTTP applies the budget independently to each tenant runtime; stdio/local applies it to its single service. This is retained-size accounting, not RSS; zero is a startup error |
| `MEMORY_LOG_COLOR` | `auto` \| `always` \| `never` | `auto` | ANSI colour. `auto` colours only when stderr is a colour-capable terminal; `always` forces it; `never` disables it. `NO_COLOR` (set and non-empty) and `TERM=dumb` also disable colour, and a file sink (`MEMORY_LOG_FILE`) is never coloured |
| `MEMORY_LOG_TARGETS` | comma-separated `target=level` list | unset | Levels for **third-party** `tracing` output (the embedded database, HTTP clients), which is otherwise capped at `warn`. A comma-separated list of `module::path=level` directives, e.g. `surrealdb=info,tokio=warn`. Kept separate from `RUST_LOG`, which selects this service's `op` prefixes; a malformed list is ignored |
| `MEMORY_LOG_FILE` | path | unset | Write log events to this file instead of stderr, in **both** profiles (the HTTP binary installs the sink before it reads configuration); the file is created if missing (parent directory must exist), opened in append mode, and flushed after every line; colour is disabled for the file; on open failure the process falls back to stderr with a warning |
| `MEMORY_PROMETHEUS_LISTEN_ADDR` | socket address (`IP:port`) | unset | Prometheus listener for the **stdio/local** profile, active when the `prometheus` feature is compiled in and this variable is set. The HTTP profile **rejects it** — `memory_mcp_http` serves metrics on its own `/metrics` route, and two scrape surfaces for one recorder is a configuration error |
| `QUERY_LOGGING_ENABLED` | boolean | `false` | Persist `assemble_context` analytics rows into `query_log` when `true` |
| `QUERY_LOG_RETENTION_DAYS` | unsigned integer | `90` | Days to retain persisted `query_log` analytics before best-effort pruning |
| `LIFECYCLE_ENABLED` | boolean | `false` | Enable background lifecycle jobs. In the stdio/local profile the decay and archival workers are spawned from this config; in an HTTP build the same config drives a process-level scheduler job that walks the ready tenants and runs the decay, archival and community passes on their configured intervals (registered only when this is on) — per-tenant background workers are still not spawned, because the pool evicts idle tenants |
| `LIFECYCLE_DECAY_INTERVAL_SECS` | unsigned integer | `3600` | Decay worker interval in seconds |
| `LIFECYCLE_ARCHIVAL_INTERVAL_SECS` | unsigned integer | `86400` | Archival worker interval in seconds |
| `LIFECYCLE_DECAY_THRESHOLD` | floating-point number | `0.3` | Confidence threshold for fact invalidation |
| `LIFECYCLE_ARCHIVAL_AGE_DAYS` | unsigned integer | `90` | Days before archiving episodes |
| `LIFECYCLE_DECAY_HALF_LIFE_DAYS` | floating-point number | `365` | Half-life in days for decay computation. Unlike the `MEMORY_CLAIM_*` variables, the numeric `LIFECYCLE_*` settings do not fail startup on an invalid value: an unparseable number is silently replaced by the default above |
| `EMBEDDINGS_ENABLED` | boolean | `false` when unset and no provider is set; `true` when a provider is set and this variable is unset | Enable semantic retrieval; explicit `false` takes precedence over provider selection |
| `EMBEDDINGS_PROVIDER` | string enum | `disabled` when both variables are unset; `local-candle` when `EMBEDDINGS_ENABLED=true` without a provider | Embedding backend: `local-candle`, `openai-compatible`, or `ollama`; when `EMBEDDINGS_ENABLED` is unset, setting a provider enables embeddings, while explicit `false` disables them and explicit `true` enables the selected/default provider. Matching is case-insensitive and accepts the aliases `local_candle` and `localcandle` for `local-candle`, and `openai` and `openai_compatible` for `openai-compatible`; any other value is a startup error |
| `EMBEDDINGS_MODEL` | string | `intfloat/multilingual-e5-small` for `local-candle`; required for external providers when enabled | Model identifier for the selected embedding provider |
| `EMBEDDINGS_MODEL_DIR` | path | unset (derived under the effective data/cache root for `local-candle`) | Optional local cache directory for `local-candle` |
| `EMBEDDINGS_BASE_URL` | URL | unset for `local-candle`; `https://api.openai.com/v1` for `openai-compatible`; `http://127.0.0.1:11434` for `ollama` | Base URL for remote embedding providers |
| `EMBEDDINGS_MAX_TOKENS` | unsigned integer | `384` | Max token budget before `local-candle` chunks long inputs |
| `EMBEDDINGS_TIMEOUT_SECS` | unsigned integer | `15` | Timeout for remote embedding calls |
| `EMBEDDINGS_RECOVERY_INTERVAL_SECS` | positive unsigned integer | `60` | Initial delay before the in-process recovery worker probes a remote provider after degraded startup; failed probes use exponential backoff. Must be greater than zero — `0` is a startup error, not a way to disable the interval (use `EMBEDDINGS_AUTO_RECOVERY=false`). The **HTTP** profile spawns no in-process recovery worker — a deployment that cannot resolve its provider fails startup rather than degrading — so there the variable only enforces its `>0` check |
| `EMBEDDINGS_AUTO_RECOVERY` | boolean | `true` | Enable automatic in-process recovery after a failed remote startup preflight; set `false` for explicit opt-out. In the **HTTP** profile this additionally gates the per-tenant backfill scheduler job — only `1`/`true`/`yes` are true, and `auto` is not. See [Streamable HTTP environment variables](#streamable-http-environment-variables) |
| `EMBEDDINGS_SIMILARITY_THRESHOLD` | floating-point number | `0.7` | Minimum cosine similarity for semantic matches |
| `RETRIEVAL_RERANKER_ADMISSION_FLOOR` | floating-point number | `0.0` | Reranker admission floor; must be finite — `NaN` is a startup error |
| `RETRIEVAL_RERANKER_MODEL_DIR` | path | unset | Local reranker model directory; requires `EMBEDDINGS_PROVIDER=local-candle`, any other provider is a startup error |
| `EMBEDDINGS_API_KEY` | string | unset | Optional bearer token for OpenAI-compatible providers |
| `ANNO_MAX_INPUT_BYTES` | integer in `1..=1048576` | `1048576` | Maximum whole-input UTF-8 byte length for `NER_EXTRACTOR=anno`. Larger input is refused without truncation or chunking; persisted oversized episodes remain stored but extraction does not write facts, entities, edges, or an extraction projection. An explicit override with another extractor is a startup error. Use `65536` for the constrained memory profile |
| `NER_EXTRACTOR` | string enum | `anno` (unset) | Entity extraction backend selector. Closed catalog: `anno` (lightweight, download-free), `regex` (project-owned deterministic), `anno-onnx` (Anno NuNER ONNX; local-path when `NER_CACHE_DIR` is set, otherwise acquires its checkpoint at startup), `urchade/gliner_multi-v2.1` (classic Candle GLiNER; acquisition deferred to background refresh), `VAGOsolutions/SauerkrautLM-LFM2.5-GLiNER` (native Candle LFM2 GLiNER; acquires its checkpoint at startup). Unknown values and arbitrary repository IDs are rejected. The removed `NER_PROVIDER` and `NER_MODEL` variables fail with migration guidance if present |
| `NER_CACHE_DIR` | path | `<data>/models/ner` | Artifact store root for model-backed extractors (Anno ONNX, classic GLiNER, VAGO LFM2) |
| `NER_LABELS` | comma-separated list | `person`, `company`, `location`, `product`, `event`, `technology` | Runtime labels for model-backed extractors; trimmed, lowercased, deduplicated in first-declared order |
| `NER_THRESHOLD` | floating-point number | unset (each backend's evaluated default; anno-onnx uses `0.5`) | Confidence threshold for model-backed extractors; explicit in-range values override the backend default |
| `NER_MAX_CONCURRENCY` | positive integer | `1` | Concurrent local NER inference limit. `0` is a startup error |
| `NER_IDLE_UNLOAD_SECS` | unsigned integer | `0` | Seconds of inactivity before any model-backed extractor unloads its model; `0` keeps it loaded for the process lifetime |
| `GLINER_BATCH_SIZE` | positive integer | `1` | Max windows per transformer forward pass; `0` is a startup error. Increase only after workload-specific benchmarking |
| `GLINER_MAX_BATCH_TOKENS` | positive integer | `1536` | Max padded tokens per batch; `0` is a startup error |
| `GLINER_DEVICE` | string enum | `cpu` | Device for the native Candle GLiNER backends: `cpu`, `metal`, or `auto`; `metal` requires `--features metal`, while `auto` uses Metal when available and otherwise falls back to CPU (with an event) |
| `MEMORY_CLAIM_ROLLOUT_STAGE` | string enum | `evidence` | Claim reconciliation rollout stage: `disabled`, `shadow`, `relations`, or `evidence`. Set `shadow` explicitly to withhold relation evidence from `assemble_context` as a rollback/control mode. |
| `MEMORY_CLAIM_CANDIDATE_PAGE_SIZE` | unsigned integer | `256` | Candidate page size for claim reconciliation. A non-numeric value is a startup error |
| `MEMORY_CLAIM_INLINE_CANDIDATE_LIMIT` | unsigned integer | `1024` | Candidate limit for the inline write-path reconciliation the `add_fact` path runs, separately from the durable reconciler's `MEMORY_CLAIM_CANDIDATE_PAGE_SIZE`; the durable job continues from the last candidate the inline pass considered. A non-numeric value is a startup error |
| `MEMORY_CLAIM_INLINE_BUDGET_MS` | unsigned integer | `50` | Wall-clock budget, in milliseconds, for the inline write-path reconciliation. Once it is spent the inline pass stops and the durable reconciler finishes the slot, so a slow store bounds `add_fact` latency instead of extending it. A non-numeric value is a startup error |
| `ENTITY_FUZZY_THRESHOLD` | floating-point number | `0.85` | Entity fuzzy-match threshold. Must be finite and within `0.0..=1.0` |

Advanced provider selection may cause network access or model downloads. Keep these variables unset for the local-first quick start.

### Streamable HTTP environment variables

Read only by the `memory_mcp_http` binary built with the `streamable-http` feature. Set these to deploy the remote HTTP service; the [Remote deployment](#remote-deployment) section above explains the operational behavior and reverse-proxy contract, and the [Streamable HTTP SaaS specification](docs/superpowers/specs/2026-08-27-streamable-http-saas.md) is the contract of record.

**HTTP boundary**

| Variable | Type | Default | Description |
| --- | --- | --- | --- |
| `MEMORY_MCP_HTTP_BIND` | socket address (`IP:port`) | `0.0.0.0:8080` | Listen address |
| `MEMORY_MCP_HTTP_PUBLIC_BASE_URL` | URL | unset | **Required** — startup fails without it. Public base URL used for OIDC redirects and absolute links. Its **path** is also the mount base of the server (e.g. `https://mcp.example/memory`); no path means the origin root. The path is stamped into the served UI bundle at startup, so no UI rebuild is needed when it changes. The `memory_mcp admin` CLI is the one exception: it falls back to `https://localhost` when unset, so it accepts a deployment the server would refuse |
| `ALLOWED_HOSTS` | comma-separated list | unset | Required for production; must be non-empty at startup. The code does not reject wildcards in hosts — a `*` entry is accepted but never matches, so list concrete hosts. Missing `Host` returns `403` |
| `ALLOWED_ORIGINS` | comma-separated list | unset | Required for production. Wildcard values are rejected; missing `Origin` is allowed only for non-browser MCP clients, present `Origin` must match |
| `MEMORY_MCP_HTTP_TRUSTED_PROXY_CIDRS` | comma-separated `CIDR` list | unset | Trusted reverse-proxy CIDRs for forwarded `Host`/`Origin`; if unset, the values are ignored entirely |
| `MEMORY_MCP_HTTP_BODY_LIMIT` | bytes | `8388608` (8 MiB) | Maximum request body size; oversized bodies return `413` |
| `MEMORY_MCP_HTTP_PREFLIGHT_REQUEST_LIMIT` | `usize` | `20` | Process-wide concurrent MCP preflight body reservations. Admission does not wait; exhaustion returns `503` |
| `MEMORY_MCP_HTTP_PREFLIGHT_BYTES` | bytes | `67108864` (64 MiB) | Process-wide budget for raw body bytes reserved and charged during preflight; not an RSS limit. A request that cannot reserve its declared or observed bytes returns `503` |
| `MEMORY_MCP_HTTP_REQUEST_DEADLINE_SECS` | seconds | `120` | Ordinary request handler deadline; does not apply to `subscriptions/listen` |
| `MEMORY_MCP_HTTP_SHUTDOWN_GRACE_SECS` | seconds | `30` | Grace period for requests, SSE streams and running maintenance jobs. After cancellation the scheduler waits up to five more seconds, capped by the same setting. An interrupted worker's lease may need to expire before another replica takes over. |

**SurrealDB (control Registry and tenant engine)**: required

| Variable | Type | Description |
| --- | --- | --- |
| `SURREALDB_ALLOW_REMOTE_V4_INDEX_REBUILD` | boolean (`false` by default) | Acknowledge remote v4 catalog and index maintenance. Before setting it, ensure all nodes sharing the datastore run v4 and older writers are stopped |
| `SURREALDB_CONTROL_URL` | URL | Remote `ws`, `wss`, `http`, or `https` URL, or local file-backed `surrealkv://` URL for the control Registry. The legacy `rocksdb://` alias also opens SurrealKV |
| `SURREALDB_CONTROL_USERNAME` | string | Registry username; non-empty for remote |
| `SURREALDB_CONTROL_PASSWORD` | string | Registry password; non-empty for remote |
| `SURREALDB_CONTROL_NAMESPACE` | string | Registry namespace (separate from tenant namespaces) |
| `SURREALDB_CONTROL_DB` | string | Registry database name |
| `SURREALDB_TENANT_URL` | URL | Remote `ws`, `wss`, `http`, or `https` URL, or local file-backed `surrealkv://` URL for the tenant engine. The legacy `rocksdb://` alias also opens SurrealKV |
| `SURREALDB_TENANT_USERNAME` | string | Tenant engine username |
| `SURREALDB_TENANT_PASSWORD` | string | Tenant engine password |
| `SURREALDB_TENANT_NAMESPACE` | string | Tenant engine namespace |
| `SURREALDB_TENANT_DB` | string | Tenant engine database name |

**Keyed verifiers and secrets**: 32-byte hex each (raw secrets are never
persisted or logged). Each slot is either supplied explicitly or derived from
the root secret; an explicit variable always wins per slot, and without either
form startup fails — material is never invented.

| Variable | Description |
| --- | --- |
| `MEMORY_MCP_HTTP_SECRET_KEY` | Optional root secret (**≥ 32 bytes** of secret material, enforced at startup; any encoding). Every secret slot below that is not supplied explicitly is derived from it under a purpose-separated label, so derived slots are never zero and never equal to a sibling. Rotating it rotates every derived slot at once (combine with the per-slot notes below) |
| `MEMORY_MCP_API_KEY_PEPPER` | Pepper for the keyed HMAC verifier of Account API keys; rotating it invalidates every existing key. Must be **≥ 32 bytes** of secret material; the server does not require hex encoding for this field. Derived from `MEMORY_MCP_HTTP_SECRET_KEY` when unset |
| `MEMORY_MCP_HTTP_IDENTITY_INDEX_KEY` | Blind index key for OIDC subject verifiers; rotating it requires every OIDC identity to relink. Required when `oidc` is enabled, and derived from `MEMORY_MCP_HTTP_SESSION_KEY` when `local` is the whole method set (supplying it there is an error). Also derived from `MEMORY_MCP_HTTP_SECRET_KEY` when unset |
| `MEMORY_MCP_HTTP_SESSION_KEY` | HMAC key for browser-session cookie verifiers; rotating it invalidates every browser session. Derived from `MEMORY_MCP_HTTP_SECRET_KEY` when unset |
| `MEMORY_MCP_HTTP_OIDC_STATE_KEY` | AEAD key for OIDC state nonces; rotating it invalidates in-flight login flows. Same requirement rule as `MEMORY_MCP_HTTP_IDENTITY_INDEX_KEY` |
| `MEMORY_MCP_HTTP_OIDC_NONCE_KEY` | AEAD key for OIDC ID-token nonces; rotating it invalidates in-flight login flows. Same requirement rule as `MEMORY_MCP_HTTP_IDENTITY_INDEX_KEY` |
| `MEMORY_MCP_HTTP_CSRF_KEY` | HMAC key for CSRF tokens; rotating it invalidates every active browser session. Derived from `MEMORY_MCP_HTTP_SECRET_KEY` when unset |

**Browser authentication methods, signup policy, and OIDC**

| Variable | Type | Default | Description |
| --- | --- | --- | --- |
| `MEMORY_MCP_HTTP_AUTH_METHODS` | comma-separated set of `local` \| `oidc` | `oidc` | The browser authentication methods this deployment serves. Each enabled method mounts its own surface and each disabled method mounts nothing. Supplying neither this nor `MEMORY_MCP_HTTP_AUTH_MODE` keeps the historical default of `oidc` alone. A set that omits a method the deployment has already enabled fails startup: removing a method is an explicit guarded operation, `memory_mcp admin auth-methods remove --method local`. Note that the shipped `compose.yaml` sets this to `local` — that is a deliberate opinionated override for zero-input local startup, not the binary default |
| `MEMORY_MCP_HTTP_AUTH_MODE` | one of `local` \| `oidc` | unset | Deprecated alias for a one-element `MEMORY_MCP_HTTP_AUTH_METHODS`, accepted for one release. Supplying both is an error unless they agree |
| `MEMORY_MCP_HTTP_SIGNUP_MODE` | enum: `invite_only` \| `open` | `invite_only` | Optional. The default `invite_only` rejects self-service sign-up; `open` must be explicit, requires the seven plan seed variables below, and is rejected without the `oidc` method. The first identity under `invite_only` arrives through an identity invitation: `POST /api/v1/admin/clients/{account_id}/identity_invitation` (local administrator) returns the authorize URL to hand to the user |
| `MEMORY_MCP_HTTP_OIDC_ISSUER` | URL | unset | Required when `oidc` is enabled, refused when it is not. May be written with or without a trailing slash: comparison against the provider's published issuer is normalized on both sides (providers such as Rauthy >= 0.35 always publish a trailing slash), and the published form from the discovery document is authoritative for ID-token `iss` validation and identity keying. The discovery document is fetched at startup, so an unreachable issuer is a startup failure |
| `MEMORY_MCP_HTTP_OIDC_CLIENT_ID` | string | unset | Required when `oidc` is enabled, refused when it is not. The derived audience defaults to this value |
| `MEMORY_MCP_HTTP_OIDC_AUDIENCE` | URL string | client id | Optional; derived from `MEMORY_MCP_HTTP_OIDC_CLIENT_ID` when unset (OIDC Core: `aud` is the RP's client id). Refused when `oidc` is not enabled. Exact audience match is enforced against the ID token's `aud` claim; supply a single audience identifier (the server does not currently parse a list) |
| `MEMORY_MCP_HTTP_OIDC_REDIRECT_URI` | URL | `{MEMORY_MCP_HTTP_PUBLIC_BASE_URL}/auth/oidc/callback` | Optional; derived from the public base URL when unset — this deployment's own callback. Refused when `oidc` is not enabled. Must match the redirect URI registered at the provider exactly |
| `MEMORY_MCP_HTTP_OIDC_ALLOWED_ALG` | enum | `auto` | JWT algorithm allowlist. `auto` accepts the algorithms the provider advertises in discovery (`id_token_signing_alg_values_supported`), intersected with `RS256`, `RS384`, `RS512`, `ES256`, `EdDSA`; a provider advertising only algorithms outside the safe set fails startup, while a provider that advertises none at all falls back to the full safe set. An explicit value is a single-algorithm pin and must equal the signing algorithm of the provider's ID tokens (Rauthy >= 0.35 signs new clients' tokens with `EdDSA`/Ed25519 by default). Tokens signed outside the accepted set are rejected. Values outside `auto` and the five algorithms fail startup with `ConfigInvalid`. Unlike the four provider variables above, setting it without the `oidc` method is accepted — it is inert policy, and only its value is checked |
| `MEMORY_MCP_HTTP_OPERATOR_KEY_IDS` | comma-separated public key IDs | unset | Selects the [operator MCP catalog](#operator-connections) on an `mcp-apps` instance. Supply IDs only |
| `MEMORY_MCP_HTTP_OPERATOR_IDENTITIES` | comma-separated `issuer\|hex(subject_verifier)` list | unset | Immutable operator allowlist; requires the `oidc` method. Account APIs cannot grant operator status. The `issuer` component must spell the issuer exactly as the provider publishes it (the ID token's `iss`, trailing slash included where the provider emits one) |
| `MEMORY_MCP_HTTP_LOCAL_DEFAULT_PLAN_VERSION` | positive `u32` | unset | Required when `local` is enabled: the version of the plan this deployment publishes for the clients the administrator provisions |

For MCP OAuth access tokens, the audience must include the resource advertised in protected-resource metadata: `MEMORY_MCP_HTTP_PUBLIC_BASE_URL`. This is independent of the browser ID-token audience.

#### Signing in under `invite_only`

`invite_only` admits an identity that already belongs to an account and refuses
one that does not. A refused first sign-in answers `403` with
`code: forbidden`, and the callback log carries
`branch=signup_invite_only`.

That is the policy working, not a misconfiguration, but it reads as one: a
provider that authenticated the caller correctly still lands the browser on a
`forbidden`, and nothing on the page says which policy said so. Two ways out,
in order of cost:

- **A local administrator, then an invitation.** `memory_mcp admin create
  --username ops` makes an account you can sign into with a password, and the
  console issues an identity invitation from it. The identity that completes
  the invitation is then one this policy admits.
- **A single-tenant deployment can open sign-up once.** Set
  `MEMORY_MCP_HTTP_SIGNUP_MODE=open` with the seven plan seed variables set,
  sign in once so the account exists, then return to `invite_only` and
  recreate the container. Compose reads the root `.env` for `${...}`
  interpolation when the command runs; after changing it, run
  `docker compose up -d`, which recreates the container whose rendered
  configuration changed.

There is no in-code bootstrap for the first account: an invitation needs a
session, and a session needs an account. `open` is the intended escape hatch,
and it is explicit in configuration precisely because it is the one setting
that would otherwise be unreachable.


**Plan seed (required for `signup_mode=open` or the `local` method)**: if any one of these is set, all seven must parse as `u64` or `u32`. For open signup the values seed the `free` plan at version 1 when no plan exists; the `local` method instead creates `local_plan_v{version}` at `MEMORY_MCP_HTTP_LOCAL_DEFAULT_PLAN_VERSION` and compares every limit. An existing durable plan is never overwritten, and a stored plan whose limits differ fails startup.

| Variable | Type | Description |
| --- | --- | --- |
| `MEMORY_MCP_HTTP_MAX_INGESTED_BYTES` | `u64` | Cumulative ingested source bytes per tenant |
| `MEMORY_MCP_HTTP_MAX_EPISODE_COUNT` | `u64` | Total episode count per tenant |
| `MEMORY_MCP_HTTP_INGEST_PER_MINUTE` | `u32` | Accepted write requests per tenant per 60-second window |
| `MEMORY_MCP_HTTP_MAX_OPEN_APP_SESSIONS` | `u32` | Concurrent App Sessions per tenant across HTTP replicas |
| `MEMORY_MCP_HTTP_MAX_ACTIVE_API_KEYS` | `u32` | Active API keys per account |
| `MEMORY_MCP_HTTP_PER_TENANT_REQUEST_CONCURRENCY` | `u32` | Concurrent ordinary requests per tenant |
| `MEMORY_MCP_HTTP_EXTRACTION_CONCURRENCY` | `u32` | Concurrent `extract` operations per tenant |

HTTP admission reserves the sum of UTF-8 content bytes and one episode per
submitted position in a `remember` batch. One batch consumes one rate slot.
Retries and rejected positions within admitted batches can temporarily consume
capacity. Background reconciliation uses stored episodes after the active
write window and skips a repair if another reservation intervenes.

**Runtime pool, subscriptions, tasks, replica identity**

Every limit in the table below must be greater than zero; `0` is a startup error
rather than an "unlimited" spelling. The plan-seed table above follows a narrower
rule: `0` is refused only for `MEMORY_MCP_HTTP_PER_TENANT_REQUEST_CONCURRENCY`
and `MEMORY_MCP_HTTP_EXTRACTION_CONCURRENCY`, `MEMORY_MCP_HTTP_INGEST_PER_MINUTE=0`
is a supported value that disables ingest, and the remaining four seed variables
accept `0`. The one upper bound is `MEMORY_MCP_HTTP_SUBSCRIPTION_AUTH_RECHECK_SECS`,
which must not exceed `60` seconds — a longer interval would let a revoked
authorization keep streaming.

| Variable | Type | Default | Description |
| --- | --- | --- | --- |
| `MEMORY_MCP_HTTP_POOL_CAP` | `usize` | `32` | Maximum number of tenant runtimes kept warm |
| `MEMORY_MCP_HTTP_RUNTIME_IDLE_TTL_SECS` | seconds | `900` (15 min) | Idle eviction window for unpinned runtimes |
| `MEMORY_MCP_HTTP_RUNTIME_CAPACITY_WAIT_MS` | milliseconds | `2000` | Maximum time a request waits for runtime capacity before returning `503` |
| `MEMORY_MCP_HTTP_RUNTIME_ACTIVATION_TIMEOUT_SECS` | seconds | `30` | Maximum time the activator waits for a tenant runtime to become ready |
| `MEMORY_MCP_HTTP_GLOBAL_REQUEST_LIMIT` | `u32` | `256` | Concurrent ordinary requests across tenants per process. [Compose](#docker-compose-streamable-http-linux-x64) defaults to `2` |
| `MEMORY_MCP_HTTP_PREFLIGHT_REQUEST_LIMIT` | `usize` | `20` | Concurrent MCP preflight body reservations |
| `MEMORY_MCP_HTTP_PREFLIGHT_BYTES` | `usize` | `67108864` (64 MiB) | Aggregate accounted raw body bytes copied during preflight; not an RSS limit |
| `MEMORY_MCP_HTTP_SUBSCRIPTION_LIMIT` | `u32` | `32` | Global concurrent `subscriptions/listen` admission budget (separate from ordinary requests) |
| `MEMORY_MCP_HTTP_MAINTENANCE_PARALLELISM` | `usize` | `4` | Maximum concurrent maintenance jobs per process. Each category runs at most once at a time. Other due categories can start while slots remain free. |
| `MEMORY_MCP_HTTP_MAINTENANCE_CLIENT_CAPACITY` | `usize` | `32` | Maximum cached namespace-bound sessions used by process-level maintenance jobs |
| `MEMORY_MCP_HTTP_MAINTENANCE_CLIENT_METADATA_BYTES` | bytes | `1048576` (1 MiB) | Accounted budget for maintenance-session keys and pool slots; excludes SDK, socket, allocator and process memory |
| `MEMORY_MCP_HTTP_MAINTENANCE_CLIENT_IDLE_TTL_SECS` | seconds | `300` (5 min) | Idle time before an unused maintenance session is evicted |
| `MEMORY_MCP_HTTP_SUBSCRIPTION_QUEUE_CAPACITY` | `usize` | `64` | Bounded per-listener event queue; slow consumers are disconnected |
| `MEMORY_MCP_HTTP_SUBSCRIPTION_AUTH_RECHECK_SECS` | seconds | `30` | Maximum interval between authorization re-checks for an open stream |
| `MEMORY_MCP_HTTP_TASK_RETENTION_SECS` | seconds | `604800` (7 days) | How long completed durable Tasks are kept before the scheduler removes them |
| `MEMORY_MCP_HTTP_TASK_QUEUE_CAPACITY` | `usize` | `256` | Per-tenant limit across replicas for queued, running and cancellation-requested tasks, including operator re-embedding. Joining an existing task uses no extra slot. |
| `MEMORY_MCP_HTTP_TASK_SYNC_MAX_BYTES` | `usize` | `1048576` (1 MiB) | Synchronous `remember` threshold. Larger allowed batches require negotiated Tasks. |
| `MEMORY_MCP_HTTP_REPLICA_ID` | string | unset (falls back to process PID) | Stable replica identity. Set in multi-replica deployments; the PID fallback is safe only for a single process |

One toggle is not a limit and lives here only so the environment surface stays in one place. `MEMORY_MCP_HTTP_HEAP_DUMP_ENABLED` (`bool`, default `false`) mounts `GET /api/v1/admin/heap`, which returns glibc's `malloc_info` report for the process. It is expensive — the call walks every arena and bin under the allocator's internal locks — so it stays off unless an operator is actively investigating memory; the route is administered by the local-admin session like the rest of `/api/v1/admin/*`, and on a non-glibc build it answers `501`. It is inert unless the `local` method is enabled: an OIDC-only deployment has no local-admin subtree to mount it in, so the flag mounts nothing there.

#### Constrained memory profile

These are explicit constrained-profile values, not binary defaults or a process-RSS guarantee. The cache budgets are per resident tenant runtime; their sum can grow with the runtime pool.

| Scope | Setting | Value |
| --- | --- | --- |
| Request body | `MEMORY_MCP_HTTP_BODY_LIMIT` | `1048576` bytes (1 MiB) |
| Preflight admission | `MEMORY_MCP_HTTP_PREFLIGHT_REQUEST_LIMIT` | `2` requests process-wide |
| Preflight admission | `MEMORY_MCP_HTTP_PREFLIGHT_BYTES` | `2097152` bytes process-wide |
| Tenant runtime pool | `MEMORY_MCP_HTTP_POOL_CAP` | `2` |
| Runtime idle eviction | `MEMORY_MCP_HTTP_RUNTIME_IDLE_TTL_SECS` | `120` seconds |
| Subscriptions | `MEMORY_MCP_HTTP_SUBSCRIPTION_LIMIT` | `2` process-wide |
| Maintenance | `MEMORY_MCP_HTTP_MAINTENANCE_PARALLELISM` | `1` |
| Tenant plan | `MEMORY_MCP_HTTP_PER_TENANT_REQUEST_CONCURRENCY` | `8` ordinary requests per tenant; not a process-wide or memory cap |
| Context cache | `MEMORY_CONTEXT_CACHE_BYTES` | `4194304` bytes (4 MiB) per runtime |
| Query embedding cache | `MEMORY_QUERY_EMBEDDING_CACHE_BYTES` | `2097152` bytes (2 MiB) per runtime |
| Anno extraction input | `ANNO_MAX_INPUT_BYTES` | `65536` UTF-8 bytes |

The process-wide background embedding runner is bounded separately: at most `8` admitted jobs, `1` running job, `262144` accounted retained bytes, and a `60`-second admission-to-completion deadline. These are runner limits, not tenant-level environment overrides.

Refusals preserve the resource boundary rather than silently truncating work:

- A body above `MEMORY_MCP_HTTP_BODY_LIMIT` returns HTTP `413`. A preflight slot or aggregate-byte budget refusal returns HTTP `503` immediately without waiting; when a body stream has no trustworthy declared length, a `503` may occur after observing a frame but before copying it. Under overload, that refusal can precede JSON parsing and therefore take precedence over a malformed-request `400`.
- An Anno input above `ANNO_MAX_INPUT_BYTES` is refused as a whole: it is not truncated or chunked. If the source episode was already ingested, it remains stored, but extraction writes no facts, entities, edges, or extraction projection for that attempt.
- An oversized context-cache result is still returned but is not retained. A rejected background embedding retry does not remove its durable fact; backfill remains the recovery path.

The budgets cover only the owners named above. They do not bound every database/SDK allocation, allocator retention, total process RSS, or host/container memory. See [the HTTP memory baseline and acceptance status](docs/performance/HTTP_MEMORY_BASELINE.md) before interpreting them as a memory reduction.

**Embeddings (deployment-level)**

The embedding provider is deployment-level policy, not tenant configuration:
one provider, model, and dimension for the whole HTTP deployment, applied to
every tenant namespace. `EMBEDDINGS_*` carries the same meaning here as in the
stdio profile — see [Advanced runtime overrides](#advanced-runtime-overrides) for
the full variable table — with these HTTP-specific consequences:

| Variable | Type | Default | Description |
| --- | --- | --- | --- |
| `EMBEDDINGS_ENABLED` | boolean | `false` when unset and no provider is set | Enable semantic retrieval for every tenant. A deployment that enables it but cannot resolve the provider fails startup rather than silently degrading |
| `EMBEDDINGS_AUTO_RECOVERY` | boolean | `true` | Whether a background scheduler job fills tenant facts that carry no vector. Only `1`, `true`, and `yes` enable it — **`auto` is not a truthy value**, so `EMBEDDINGS_AUTO_RECOVERY=auto` reads as *off* and gets no backfill |
| `MEMORY_MCP_HTTP_DATA_DIR` | path | a temp directory (`<TMPDIR>/memory-mcp-http-models`) | Root under which the HTTP deployment resolves local model artifacts — the embedding preflight's model cache and the entity extractor's weights. HTTP has no per-client data directory, so an operator sets this to place downloads on a mounted volume instead of the container's ephemeral filesystem |

The backfill job walks the ready tenants **at most once every 60 seconds** —
the scheduler ticks once a second, but a registry walk that binds every
tenant and probes its index is not a per-second job — and fills
`embedding IS NONE` in place. It never rewrites an existing vector. Before it
writes anything it checks the tenant's HNSW index against the deployment
dimension, through the same function the activation path uses:

- **Index matches, or the index stands at another width with no vectors under
  it** — the index is re-declared at the deployment width if needed, then the
  gaps are filled. This is the outage/enable-later case, and it has to repair
  the index or the first vector written would be rejected by a stale one.
- **Index at another width with vectors still in it** — the tenant is skipped
  entirely, before any provider call. Those vectors belong to another provider
  and only a reembed may rewrite them; attempting it would pay the provider for
  a write the database then rejects, on every tick, forever. The skip logs
  `http.embedding.backfill_declined` at `Debug` and does not count as degraded:
  the job is behaving correctly, and the line would otherwise repeat for every
  affected tenant on every pass. An operator who wants the reason runs
  `RUST_LOG=debug`.

When the job is disabled it logs `http.embedding.backfill_disabled` at `Debug`
and does nothing, so a deployment that enabled embeddings but left recovery off
does not silently scan every tenant on every tick. For the same reason
`embedding.backfill_started` reports at `Debug` when a pass finds nothing to
fill and at `Info` when it finds work — an idle deployment is silent at the
default level rather than printing one line per tenant per pass.

A tenant whose stored vectors were written by a **different** provider is a
different situation, and backfill does not apply to it: those facts already hold
a vector, so nothing is missing to fill. Such a tenant stays on lexical
retrieval until an operator rewrites its vectors through the reembed route, and
the deployment never does that on its own. See
[docs/operations/LIMITATIONS.md](docs/operations/LIMITATIONS.md).

`MEMORY_INGESTION_INBOX` is rejected at startup by the HTTP profile: filesystem
ingestion is a stdio-only path, so a value set in the environment is a
misconfiguration that fails startup rather than being silently ignored.

**Additional startup-failure rules**:

- `ALLOWED_HOSTS` and `ALLOWED_ORIGINS` are required and must be non-empty in any HTTP build. Missing or wildcard origins are rejected at startup (`ConfigInvalid`), and the server does not fall back to permissive defaults.
- The control and tenant SurrealDB targets (`SURREALDB_CONTROL_*` vs `SURREALDB_TENANT_*`) must differ in at least one of `url`, `namespace`, or `database`. The server rejects identical bindings at startup to prevent the control Registry from writing into a tenant namespace.
- `mem://` is rejected at startup in any non-test HTTP build. Production HTTP must use a remote `ws`/`wss`/`http`/`https` SurrealDB target or a documented embedded `surrealkv://` profile. The legacy `rocksdb://` alias is accepted but opens SurrealKV.
- `MEMORY_INGESTION_INBOX` is rejected as a fatal startup error if set. Filesystem ingestion is the stdio-only ingestion path; setting it in the HTTP profile means the deployment is misconfigured. (`SURREALDB_FS_WATCH_INBOX`, an older misspelling, is read by no code path and is silently ignored.)

### Runtime metrics

The HTTP profile serves metrics on its own `/metrics` route, so
`MEMORY_PROMETHEUS_LISTEN_ADDR` must **not** be set here — startup rejects it.
That variable belongs to the stdio/local profile, where it opens a separate
listener; see [Advanced runtime overrides](#advanced-runtime-overrides). In the
HTTP profile the `prometheus` feature comes in through `streamable-http` and
needs no configuration. The runtime exports three generic bounded metric
families:

| Metric | Labels | Meaning |
| --- | --- | --- |
| `memory_operation_calls_total` | `operation`, `outcome` | Logical operation volume; outcome is `success` or `error` |
| `memory_operation_duration_seconds` | `operation`, `outcome` | Operation latency histogram |
| `memory_operation_results_total` | `operation`, `result` | Counts of bounded domain outputs such as facts, entities, or retrieved items |

The HTTP profile also exports request/background-work metrics and eight no-label
owner gauges refreshed by its existing five-second upkeep task. They describe
preflight reservations, resident tenant runtimes, cache-accounted bytes, and
background embedding task counts/bytes. Linux/glibc builds add six `memory_alloc_*`
gauges from `mallinfo2` and `/proc/self/maps`: allocator accounting and the
virtual `[heap]` mapping extent, not process RSS, swap, or cgroup memory. Missing
platform signals are absent rather than zero. Process RSS/swap/high-water mark
are logged at HTTP startup boundaries, not as continuously sampled metric
families. See the [observability guide](observability/README.md) for each
family's semantics, dashboards, scrape path, and known gaps.

Claim reconciliation exports additional `memory_claim_*` families under the
cardinality rules in [ADR-0005](docs/adr/0005-separate-claim-traces-from-metric-labels.md).
The evaluation harness does not publish ephemeral Prometheus series: its
versioned JSON artifacts are the source of truth for batch latency, capacity,
retrieval quality, gates, and case outcomes. Individual record identifiers are
never metric labels; use structured logs for per-request diagnosis. See
[ADR-0048](docs/adr/0048-bounded-runtime-observability.md).

The [agent dashboards and runbook](observability/README.md#agent-dashboards)
separate MCP dispatch, durable tasks, new writes, replayed receipts, evidence
delivery and withdrawals. The MCP availability objective excludes probes,
scrapes, console traffic and 4xx responses. No client configuration changes.

#### Golden signals

Four questions, four signals. The HTTP surface had none of them before
`1.19.0`: `/metrics` rendered nothing about traffic, so "how busy is this
deployment and is it slow" was answerable only by parsing logs.

| Signal | Metric | Labels | Meaning |
| --- | --- | --- | --- |
| Traffic | `memory_http_requests_total` | `method`, `outcome`, `route` | Every non-scrape request the outermost layer served, including the ones it refused before any inner layer ran |
| Latency | `memory_http_request_duration_seconds` | `method`, `outcome`, `route` | Request duration histogram; `outcome` separates success from failure latency |
| Errors | `memory_http_requests_total{outcome="5xx"}` | — | Server failures across routes. Use `memory:mcp:error_ratio5m` for MCP availability |
| Saturation | `memory_http_requests_inflight` | — | Requests in flight. A count that only appears between scrapes is invisible, and "the queue is growing" is asked before anything else when latency climbs |

Background work is the one failure class with no request attached: it cannot be
seen in a status code and never appears in the request metrics. It is counted
separately, by the same helper every scheduler uses, so a failing job is a
rate to alert on rather than a line to notice.

| Metric | Labels | Meaning |
| --- | --- | --- |
| `memory_background_jobs_total` | `job`, `outcome` | One per scheduler pass. `outcome` is `ok`, `error`, or `degraded` — the task scheduler reports `degraded` when any tenant step refused, since a pass with one broken tenant is not a failed pass |
| `memory_background_job_duration_seconds` | `job`, `outcome` | How long a pass took |

`job` is a fixed family (`lease`, `task`), never a tenant or record id: an
unbounded label is how a metrics backend falls over, and per-tenant
attribution belongs in logs, which carry `tenant_fingerprint` for exactly
that.

#### Finding a bottleneck

An operation's total latency says *that* something is slow. Only its stages
say which part, and a slow query has at least three candidates that need
three different fixes: the embedding provider, the vector index, and the
process's own work.

| Metric | Labels | Meaning |
| --- | --- | --- |
| `memory_pipeline_stage_duration_seconds` | `operation`, `stage` | One stage of one pipeline |

| Operation | Stage | What it covers |
| --- | --- | --- |
| `assemble_context` | `query_embedding` | Turning the query into a vector, including any provider round trip |
| `assemble_context` | `ann_search` | The approximate-nearest-neighbour query against the fact index |
| `extract` | `extraction` | Everything the tool does for one episode |
| `extract` | `embedding_provider` | The provider call itself, which is the one stage that can be slow for reasons outside this process |

`stage` is a closed vocabulary of fixed words. An unbounded one — a stage
named after a record, a tenant or a query string — is how a metrics backend
falls over, so anything that needs per-item attribution belongs in logs. A
test reads the sources and fails if a stage is declared and never measured,
because such a metric always reads zero and looks on a dashboard exactly
like a fast pipeline.

#### Failures that look like silence

Two kinds of failure answer a client with a generic body, so neither shows
up in the request metrics and neither is something a human is watching a
screen for. Both are counted, because a deployment that is refusing every
sign-in looks exactly like a quiet one.

| Metric | Labels | Meaning |
| --- | --- | --- |
| `memory_auth_refusals_total` | `surface`, `branch` | A refused sign-in. `branch` is why — `state_mismatch`, `nonce`, `take_oidc_request`, `signup_invite_only` and the rest of the callback's refusals |
| `memory_runtime_refusals_total` | `op` | A request-scoped refusal inside the HTTP runtime: a quota registry that could not be read or reserved, a configuration that binds wider than it should |

Neither label is ever a username, an issuer, a subject or an error string.
Those are the identifiers that turn a metrics backend into a disclosure, and
the audit trail already carries them under a keyed fingerprint.

### Agent memory lifecycle hooks

The lifecycle scripts in `hooks/` recall stored context when a session starts
(SessionStart) and capture a session snapshot when an agent run ends (Stop) or
before context compaction (PreCompact). They read the environment and the hook
payload, invoke the local CLI once (`lifecycle-recall` for the read hook,
`import session` for the write hooks), and are configured through variables.
[`hooks/README.md`](hooks/README.md) is the contract of record, including the
editor-by-editor hook matrix.

| Variable | Default | Description |
| --- | --- | --- |
| `MEMORY_MCP_SERVER_CMD` | `cargo run --quiet --bin memory_mcp --` | CLI command prefix. Quoted arguments are split without a shell. Hooks append `import session` for captures, or `lifecycle-recall` with JSON arguments for SessionStart recall |
| `MEMORY_MCP_SERVER_CWD` | the repository root, else the editor's working directory | Working directory for that server process, and the anchor for the default `SURREALDB_DATA_DIR` |
| `MEMORY_HOOK_CONTENT` | unset | Explicit snapshot text for write hooks. Wins over the transcript and over the hook payload |
| `MEMORY_HOOK_MAX_TRANSCRIPT_LINES` | `80` | How many trailing lines to copy from the transcript path in the payload. Must be an integer — a non-numeric value fails the hook |
| `MEMORY_HOOK_SOURCE_TYPE` | `session_summary` | `source_type` recorded with the ingested episode |
| `MEMORY_HOOK_POLICY_TAGS` | event-specific: `hook:stop,session_summary` and `hook:precompact,session_summary,emergency_save` | Replaces the default tag list entirely. An explicitly empty value yields an empty tag list; leave the variable unset to keep the event default |
| `MEMORY_HOOK_ADAPTER_ID` | `memory_hook` | `adapter_id` on the SessionStart recall invocation origin |
| `MEMORY_HOOK_SESSION_ID` | unset | Fallback session ID for SessionStart recall when the payload has none |
| `MEMORY_HOOK_RECALL_FORMAT` | auto | SessionStart output envelope: `text` for Claude Code or `cursor_json` for Cursor; auto-detected from Cursor markers |
| `MEMORY_HOOK_VERBOSE` | unset; `1` enables | Print one success line per invocation (stdout for writes, stderr for SessionStart recall) |

The SessionStart hook injects recalled items as context (Claude Code reads
stdout directly; Cursor reads `{"additional_context": ...}`). Recall includes
visible facts and recent source observations; if it returns no items or fails,
the hook prints no context (`{}` for Cursor) and exits nonzero only on CLI
failure. The hook sets `LIFECYCLE_ENABLED=true` only for its one-shot
`lifecycle-recall` child, which runs in storage-only mode without loading
models or starting workers.

The hooks default to database `memory` in namespace `main`. Without
`SURREALDB_URL` they default to embedded storage under
`<server cwd>/data/surrealdb`. Exported settings take precedence.

### Removed and ignored variables

These names are not part of the configuration surface. Some are hard errors that
name their replacement, so a stale deployment fails loudly instead of silently
changing behavior; the rest are inert and can be deleted from any environment
file.

| Variable | Status | Replacement |
| --- | --- | --- |
| `NER_PROVIDER` | Rejected at startup | `NER_EXTRACTOR` |
| `NER_MODEL` | Rejected at startup | `NER_EXTRACTOR` (the closed backend catalog replaces a free-form model id) |
| `NER_MODEL_DIR` | Rejected at startup | `NER_CACHE_DIR` |
| `NER_BATCH_SIZE` | Rejected at startup | `GLINER_BATCH_SIZE` |
| `NER_MAX_BATCH_TOKENS` | Rejected at startup | `GLINER_MAX_BATCH_TOKENS` |
| `NER_DEVICE` | Rejected at startup | `GLINER_DEVICE` |
| `GLINER_IDLE_UNLOAD_SECS` | Rejected at startup | `NER_IDLE_UNLOAD_SECS` |
| `SURREALDB_NAMESPACES` | Rejected at startup | `SURREALDB_NAMESPACE` — exactly one namespace, per [One active namespace](#one-active-namespace) |
| `SURREALDB_FS_WATCH_INBOX` | Ignored — never read | `MEMORY_INGESTION_INBOX`. No code path ever reads this name; it is listed so a hand-edited deployment file that still carries it is recognized as inert. The HTTP profile's guard checks `MEMORY_INGESTION_INBOX` instead, which it rejects at startup |
| `MEMORY_MCP_HTTP_ENABLE_CONTROL_PLANE` | Ignored — never read | The `streamable-http` build feature selects the control plane |
| `MEMORY_MCP_HTTP_ENABLE_CONTROL_PLANE_UI` | Ignored — never read | The `ui` feature, implied by `streamable-http` |
| `MEMORY_HOOK_PROJECT` | Ignored — never read | Nothing. It appeared in older hook documentation and does nothing anywhere; remove it from your editor config |
| `MEMORY_MCP_HTTP_AUTH_MODE` | Deprecated, still accepted for one release | `MEMORY_MCP_HTTP_AUTH_METHODS`. Setting both is an error unless they agree |

### Not operator configuration

These variables configure tooling, tests, benchmarks, or the build — never a
running deployment. They are listed here so a search of this document turns up,
grouped by what reads them:

| Variable | Read by | Purpose |
| --- | --- | --- |
| `MEMORY_MCP_UI_DIST` | Build (`build.rs`) | UI bundle directory; see [Control-plane UI asset packaging](#control-plane-ui-asset-packaging) |
| `CARGO_*`, `OUT_DIR` | Cargo | Supplied by Cargo during compilation |
| `GIT_COMMIT` | Eval-harness build environment | Optional commit stamp read at compile time (`option_env!`); supplied externally by CI or the caller, never by Cargo |
| `DIOXUS_CLI_VERSION`, `WASM_TARGET` | Dockerfile | Image build args |
| `MEMORY_MCP_HTTP_TEST_BOOTSTRAP`, `MEMORY_MCP_HTTP_TEST_SEED_RESERVED`, `MEMORY_MCP_HTTP_TEST_SEED_SESSION`, `MEMORY_MCP_HTTP_TEST_FAULT_POINT`, `MEMORY_MCP_HTTP_TEST_FAULT_AT` | memory-mcp tests | Bootstrap, seeding, and fault injection behind the `test-fixtures` feature; a startup error outside a test build |
| `LOCAL_ADMIN_TEST_CONTROL_URL`, `LOCAL_ADMIN_TEST_CONTROL_USERNAME`, `LOCAL_ADMIN_TEST_CONTROL_PASSWORD` | memory-mcp tests | Control-registry endpoint for the local-admin tests |
| `MEMORY_MCP_TEST_PROXY_BIN` | memory-mcp tests | Command for the [optional proxy tests](docs/operations/HTTP_RELEASE_GATE.md#proxy-streaming). Use `PROXY_BLOCK_METRICS=1` with the bundled proxy |
| `MEMORY_RELEASE_BINARY` | memory-mcp tests | Release binary for the fs-watch release test; skips when unset |
| `HTTP_MEMORY_TEST_DESTRUCTIVE_STAGING`, `HTTP_MEMORY_TEST_BASE_URL`, `HTTP_MEMORY_TEST_API_KEY` | memory-mcp tests | Target of the destructive HTTP memory-workload run |
| `MEMORY_MCP_MAINTENANCE_WS_URL`, `MEMORY_MCP_MAINTENANCE_WS_USERNAME`, `MEMORY_MCP_MAINTENANCE_WS_PASSWORD` | memory-mcp tests | SurrealDB endpoint for the maintenance-session tests |
| `MEMORY_MCP_STORAGE_ALLOCATION_URL`, `MEMORY_MCP_STORAGE_ALLOCATION_NAMESPACE`, `MEMORY_MCP_STORAGE_ALLOCATION_DATABASE`, `MEMORY_MCP_STORAGE_ALLOCATION_USERNAME`, `MEMORY_MCP_STORAGE_ALLOCATION_PASSWORD`, `MEMORY_MCP_STORAGE_ALLOCATION_MODE` | memory-mcp tests | Storage-allocation measurement |
| `MEMORY_EXEC_PROBE_REPORT`, `MEMORY_EXEC_PROBE_GATE`, `MEMORY_EXEC_PROBE_ADDRESS`, `MEMORY_EXEC_BARRIER_START_TICKS` | memory-mcp tests | Execution probe and barrier for `http_storage_memory` |
| `STARTUP_CHILD_PID` | memory-mcp tests | PID file of the started child server |
| `MEMORY_HTTP_LIFECYCLE_TEST_PROBE`, `MEMORY_HTTP_ARCHIVAL_TEST_PROBE`, `MEMORY_HTTP_COMMUNITY_TEST_PROBE` | memory-mcp unit tests | In-process lifecycle probes inside `#[cfg(test)]` |
| `RETRIEVAL_QWEN_RERANKER_MODEL_DIR`, `RETRIEVAL_QWEN_GGUF_MODEL_DIR` | memory-mcp tests | Model caches for the E5 purpose tests; the service itself reads `RETRIEVAL_RERANKER_MODEL_DIR` only |
| `MEMORY_MCP_PROVIDER`, `MEMORY_MCP_MODEL`, `MEMORY_MCP_DEVICE`, `MEMORY_MCP_ENABLED_FEATURES` | eval-harness | Run fingerprint recorded in the artifact hash; selects nothing at runtime — the runtime selectors are `EMBEDDINGS_PROVIDER` and `GLINER_DEVICE` |
| `MEMORY_MCP_BENCH_REQUIRE_FIXTURES` | eval-harness benches | Panic instead of skipping when a fixture is missing or an extraction probe fails |
| `MEMORY_EVAL_NER_ARTIFACT_BASE_URL` | memory-mcp (`eval-support` feature) | Base URL override for NER artifact downloads during evaluations |
| `GATING_KIND`, `GATING_ROOT` | eval-harness tests | Fixture-gating mode and tree |
| `NATIVE_CALIBRATION_PAIRS` | eval-harness tests | Source-reviewed reranker calibration pairs |
| `STORAGE_RELEASE_PAIR_SET`, `STORAGE_RELEASE_BASELINE_QUALITY`, `STORAGE_RELEASE_CANDIDATE_QUALITY` | eval-harness tests | Storage release-gate artifacts |
| `MEMORY_PERF_HOST_TAG` | `make perf-smoke` | Host tag in perf artifacts (default `local`) |
| `PROXY_LISTEN`, `PROXY_UPSTREAM`, `PROXY_READ_TIMEOUT`, `PROXY_BLOCK_METRICS` | `scripts/test_proxy.py` | Proxy listener, upstream, timeout, and `/metrics` blocking |
| `MEMORY_MCP_BINARY` | Native v3 capture, participant tests and legacy pinned runner | Absolute path to a trusted, separately built `memory_mcp` |
| `DOLPHINBENCH_RECEIPT_SHA256` | [Offline import](docs/evals/DOLPHINBENCH_IMPORT.md) | Controller receipt digest obtained independently of the submitted archive |
| `LONGMEMEVAL_V2_REPO_COMMIT`, `LONGMEMEVAL_V2_HF_REVISION` | `evals/longmemeval_v2/pins.env` | Pinned corpus revisions |

See [Performance benchmarks](#performance-benchmarks) for how the benchmark
variables are set.

### Build features

The package ships two coarse build profiles plus a few orthogonal opt-in axes.

| Feature | Effect |
| --- | --- |
| `default = ["fs-watch"]` | **Local personal profile**: the stdio MCP server + CLI, embedded SurrealDB, and filesystem ingestion (`fs-watch`). This is the default build; run `cargo build --release` with no flags. |
| `streamable-http` | [HTTP server](#build-and-run) with control plane, OIDC, local administration, account API and Prometheus. The [browser console](#control-plane-ui-asset-packaging) needs a bundle at build time |
| `mcp-apps` | Enable the optional interactive MCP app-session surface (inspector / diff / graph / lifecycle resources and tools). It is an orthogonal axis usable in both profiles: in-memory sessions in local/stdio, durable sessions in HTTP. It is not required for the eight core tools or the zero-config first-value path. Build: `cargo build --release --features mcp-apps` or `cargo build --release --features mcp-apps,streamable-http`. The published image and the released binaries are built with it. |
| `mimalloc` | Use the mimalloc global allocator instead of the system allocator. This remains an explicit experiment: the fresh macOS matrix reduced physical footprint after GLiNER unload but increased observed RSS to about 2.56 GB, so it is not the server default. Build: `cargo build --release --features mimalloc`. |
| `accelerate` | Enable Candle's Apple Accelerate CPU backend. This is an explicit Apple-specific feature, not a portable package default; the current A/B did not pass the no-degradation gate, so do not present it as a production speedup. Build: `cargo build --release --features accelerate`. |
| `metal` | Enable Candle's Metal backend for explicit macOS GPU experiments. It is not a production default. Build: `cargo build --release --features metal`. |
| `eval-support` | Product fixtures and legacy evaluator support. Native v3 evaluation starts the ordinary server without this feature. |
| `test-fixtures` | Test-only bootstrap helpers; not used in normal builds. |

The allocator evidence is recorded in [`docs/performance/MEMORY_PROFILE.md`](docs/performance/MEMORY_PROFILE.md), the CPU-backend result in [`docs/performance/NER_PERFORMANCE.md`](docs/performance/NER_PERFORMANCE.md), and the policy in [ADR-0034](docs/adr/0034-allocator-and-accelerator-default-policy.md). For infrequent local GLiNER extraction, `NER_IDLE_UNLOAD_SECS=30` is the measured workload-specific memory recommendation; the runtime compatibility default remains `0`.

### Control-plane UI asset packaging

Use Dioxus CLI 0.7.10, the version pinned in the
[Dockerfile](Dockerfile) and the [UI crate](crates/ui/Cargo.toml).
Run from the **workspace root**. Use a fresh directory so a previous
build cannot contribute obsolete assets.

```sh
mkdir -p target
bundle="$(mktemp -d "$PWD/target/ui-dist.XXXXXX")"
dx bundle --platform web --release --package ui --locked \
  --base-path /__memory_mcp_base__ --out-dir "$bundle"
cargo run --locked -p xtask -- check-ui-bundle "$bundle/public"
MEMORY_MCP_UI_DIST="$bundle/public" \
  cargo build --locked --release -p memory_mcp --features streamable-http --bin memory_mcp_http
```

Use the literal `/__memory_mcp_base__` for `--base-path`. At startup,
`memory_mcp_http` replaces it with the path from `MEMORY_MCP_HTTP_PUBLIC_BASE_URL`
in asset links, the JavaScript loader and the `DIOXUS_ASSET_ROOT` tag.
Keep the placeholder in sync across [the page](crates/ui/index.html),
[the console](crates/ui/src/base.rs), [the server](crates/memory-mcp/src/ui/assets.rs),
[the Dockerfile](Dockerfile) and [the bundle check](crates/xtask/src/bundle.rs).

The [build script](crates/memory-mcp/build.rs) needs the absolute path
to `public` and a nonempty `index.html`. It embeds regular files in stable
path order and rejects symlinks and non-UTF-8 paths. Without `MEMORY_MCP_UI_DIST`,
the server has an empty UI catalog. At runtime it never fetches missing assets or reads a bundle
from disk. The Docker job verifies that the image serves the console.

#### Developing the console

`dx serve` runs the console with hot reload and proxies its API calls to a
`memory_mcp_http` you start yourself, so a UI change does not require a release
bundle and a full server rebuild:

```bash
# terminal 1 — the backend, on the port crates/ui/Dioxus.toml proxies to
cargo run --features streamable-http --bin memory_mcp_http

# terminal 2 — the console
dx serve --package ui
```

`crates/ui/Dioxus.toml` forwards `/api` and `/auth` to `127.0.0.1:8080`; change
the `backend` there if the server runs elsewhere. RSX-only edits hot-reload in
place without a rebuild; changes to Rust outside `rsx!` trigger a normal
recompile. The backend must be running first — the dev server answers `/` from
its own bundle, and the proxied prefixes return `500` when nothing is listening.

`dx serve` is a development tool. It force-sends `Cache-Control: no-cache` on
every response and serves loose CORS headers, so it must never face a real
deployment; the console that ships is the embedded one described above.

#### How the bundle is served

`build.rs` embeds each asset twice: the bundle's own bytes, and their gzip
encoding. An asset over 1 KiB whose type is not already compressed gets the
second copy, so the server spends no CPU per request and no reverse proxy has
to. A request offering gzip receives the compressed form with
`Content-Encoding: gzip` and `Vary: Accept-Encoding`; one that does not (or that
sets `gzip;q=0`) receives the identity bytes unchanged. On the current bundle
this removes roughly 60% of the WebAssembly module from a first load.

Assets whose served bytes are rewritten at startup — the document shell and the
JS loader, which carry the base-path sentinel — are always served
uncompressed: their embedded gzip copy was made from the pre-stamping bytes and
would hand a client a document still carrying the build sentinel. The
WebAssembly module, which is binary and never stamped, is the asset that
matters and keeps the compressed path.

### One active namespace

Each server process selects exactly one SurrealDB **namespace** at startup. The
default is `main`; `SURREALDB_NAMESPACE` may select one other namespace. All
ordinary MCP, CLI, lifecycle, app, and worker operations use that namespace
implicitly. Tool calls do not carry `scope`, `project`, or a request-level
namespace.

**`SURREALDB_NAMESPACE`** accepts exactly one name. The removed plural variable
`SURREALDB_NAMESPACES` is a hard configuration error; if your environment still
sets it, choose one name and replace it:

```dotenv
# old and unsupported
SURREALDB_NAMESPACES=kaspersky,org,personal,private-domain

# choose exactly one
SURREALDB_NAMESPACE=kaspersky
```

Switching and restarting accesses another namespace without moving data. One
Active Namespace does **not** isolate personal/corporate/family/project memories
internally; operators who need separate authorization domains must run separate
process configurations. Namespace transfer/export/import is not automatic.

### Example

```bash
SURREALDB_DB_NAME=memory
SURREALDB_NAMESPACE=org
SURREALDB_USERNAME=root
SURREALDB_PASSWORD=root
SURREALDB_URL=ws://127.0.0.1:8000/rpc
SURREALDB_EMBEDDED=false
RUST_LOG=info
QUERY_LOGGING_ENABLED=false
QUERY_LOG_RETENTION_DAYS=90

# Lifecycle background jobs (optional)
LIFECYCLE_ENABLED=true
LIFECYCLE_DECAY_INTERVAL_SECS=3600
LIFECYCLE_ARCHIVAL_INTERVAL_SECS=86400
LIFECYCLE_DECAY_THRESHOLD=0.3
LIFECYCLE_ARCHIVAL_AGE_DAYS=90
# LIFECYCLE_DECAY_HALF_LIFE_DAYS=365

# Optional local model configuration
# EMBEDDINGS_ENABLED=true
# EMBEDDINGS_PROVIDER=local-candle
# EMBEDDINGS_MODEL=intfloat/multilingual-e5-small
# EMBEDDINGS_MODEL_DIR=./data/models/intfloat/multilingual-e5-small
# NER_EXTRACTOR=urchade/gliner_multi-v2.1
# NER_CACHE_DIR=./data/models/ner
# GLINER_DEVICE=cpu
```

### Classic GLiNER (background refresh)

`NER_EXTRACTOR=urchade/gliner_multi-v2.1` is the only model-backed
selector that never downloads during startup: its build path reads the
local artifact store only, so MCP readiness never waits on the network.
The classic GLiNER backend follows these rules:

- **First install** with no local cache: the MCP `initialize` request
  succeeds immediately. Extraction is unavailable in this process; the
  server returns a structured `model_not_ready` error with
  `retryable=false`, `restart_required=true`, and
  `activation=next_restart`. A background refresh task starts **after**
  MCP readiness and downloads the 1+ GB checkpoint with cancel-safe
  staging.
- **Operator guidance**: the structured event
  `ner.artifact_refresh.candidate_ready` (with `activation=next_restart`)
  on stderr/logs means a new revision was staged locally. Restart Memory
  MCP (and therefore Zed) to activate it. Retrying `extract` in the
  same process cannot activate the model: the active extractor and
  fingerprint are immutable for the process lifetime.
- **Other model-backed selectors acquire during startup**: `anno-onnx`
  (when `NER_CACHE_DIR` is unset) and
  `VAGOsolutions/SauerkrautLM-LFM2.5-GLiNER` fetch their checkpoint from
  Hugging Face while the extractor is built, before the server starts;
  an unreachable upstream with no cached checkpoint fails extractor
  construction instead of deferring it.
- **Download-free alternatives**: `NER_EXTRACTOR=anno` (the default) and
  `NER_EXTRACTOR=regex` build no model and never perform network
  acquisition; `anno-onnx` with an explicit `NER_CACHE_DIR` also stays
  local. Anno and Regex are the recommended choices for offline installs.
- **Operational failures** (inaccessible `NER_CACHE_DIR`, missing read
  permissions) remain explicit startup errors and never silently
  downgrade extraction.

See [ADR-0051](docs/adr/0051-background-classic-gliner-refresh.md) for the state
machine, cancellation guarantees, and rejected alternatives.

### Embedding providers and switching

The server supports three embedding backends, controlled by `EMBEDDINGS_PROVIDER`:

| Provider | What it is | Default dimension | Requires network? |
| --- | --- | --- | --- |
| `local-candle` | In-process BERT model via Candle (Rust ML) | 384 | Only for first download |
| `openai-compatible` | External OpenAI-compatible HTTP API | 1536 (configurable) | Yes, every call |
| `ollama` | External Ollama HTTP API | 1536 (configurable) | Yes, every call |

The OpenAI-compatible provider automatically sends `input_type: "passage"` for stored documents and `input_type: "query"` for searches when required by the known NVIDIA Nemotron embedding model IDs (including `nvidia/nemotron-3.5-embed-1b`) or detected from a structured missing-parameter response. Ordinary models retain the existing request format. No additional setting is needed. Unknown models require an API preflight even when the dimension is configured; known models with a dimension override can resolve offline. An API that silently accepts a request without the required parameter cannot be detected automatically. Changing the embedding model or its input contract changes the embedding identity; use the existing `reembed` maintenance workflow to rebuild incompatible stored vectors.

#### How it works at startup

At startup the server resolves a **target embedding identity** from the configured provider, model, base URL, and effective dimension.
For remote providers (`openai-compatible`, `ollama`) the effective dimension is normally detected with a short preflight to the provider. OpenAI-compatible contract detection can use up to three requests within one bounded timeout.
Two startup behaviors keep this from blocking `serve`:

- If `SURREALDB_EMBEDDING_DIMENSION` is set, the override is authoritative at startup. Ollama and known OpenAI-compatible model profiles resolve without network access; unknown OpenAI-compatible models still need a contract preflight. A wrong override surfaces as a dimension-validation error on embed; use `reembed` as the recovery path.
- If a required preflight cannot reach the provider, it fails within a short timeout and the stdio server degrades to lexical/graph-only retrieval instead of stalling startup. HTTP startup fails when its deployment provider cannot be resolved.

That identity is persisted per namespace in `embedding_state:fact` as an `active_signature` once the namespace is known to be compatible.
In normal `serve` startup, the Active Namespace is checked before semantic retrieval is enabled.
If it is already marked `ready` for the same signature and has no missing vectors, semantic retrieval starts normally. If it is marked `backfill_pending`, startup resumes the recovery worker; a matching `ready` state with `embedding IS NONE` facts is also treated as resumable for compatibility with states written before the durable marker existed.
If its state is missing but it is clearly compatible (empty namespace or sampled legacy vectors all match the current dimension), the service bootstraps a `ready` state automatically.
If it is marked `rebuilding`, `failed`, or has embeddings that do not match the configured target, the service **degrades to lexical/graph-only retrieval** instead of mixing incompatible vectors. When a signature differs but missing vectors exist, the service starts degraded and schedules safe backfill of only those missing vectors; the old persisted signature remains until `reembed` completes.

After a provider switch, normal MCP traffic keeps working, but semantic retrieval
stays disabled until embeddings are rebuilt.

#### What happens when you switch providers

To switch, change the environment variables and restart. The server does **not** silently rewrite old vectors during normal startup.

The runtime separates two modes:

**Normal mode** (`memory_mcp` or `memory_mcp serve`): safe startup checks run first. If stored embeddings are incompatible with the configured target, semantic retrieval is disabled and the process logs `embedding.rebuild_required`.
**Maintenance mode** (`memory_mcp reembed`): a dedicated one-shot command that forces the configured embedding provider on, rewrites every fact embedding, persists progress, and exits when complete.

This keeps the public MCP tool surface unchanged while giving operators a deterministic recovery path after provider changes.

#### Air-gapped startup and recovery

A remote embedding provider is an external dependency, so the server separates startup availability from later semantic recovery:

1. Startup performs a bounded preflight when needed. If the remote endpoint is unavailable, the server logs `embedding.preflight_failed` and `embedding.startup_decision`, installs the disabled provider, and continues with lexical/graph-only retrieval. MCP operations do not wait for the provider's runtime retry loop. Remote HTTP errors include the sanitized endpoint, model, and bounded `response_payload`; JSON fields such as `api_key`, `authorization`, `token`, `input`, and `prompt` are redacted.
2. When `EMBEDDINGS_AUTO_RECOVERY` is enabled, a background worker waits `EMBEDDINGS_RECOVERY_INTERVAL_SECS` (default `60`) and probes again. Probe failures use `15s → 30s → 60s` exponential backoff capped at `300s`; transport failures and HTTP errors, including `404`, remain retryable. After three consecutive failures the repetitive probe event is logged at debug level.
3. If the probe dimension matches the active index and the persisted signature is equal or absent, the worker first persists `embedding_state:fact.status = "backfill_pending"`, then swaps in the provider, invalidates the context cache, and backfills facts created while degraded. Only after backfill completes does it persist `status = "ready"`. Backfill selects only `embedding IS NONE`, uses `fact_id` order and batches of `100`, and never drops the HNSW index.
4. If the dimension matches but the signature differs, the worker enables the provider for new writes, logs `embedding.reembed_required`, and backfills only facts without vectors. It preserves the old persisted signature and never rewrites existing vectors, so a restart remains degraded until `reembed`. If the dimension differs, semantic mode stays disabled and `embedding.reembed_required` points to `reembed`.
5. After compatible recovery and an empty applicable backfill set, the worker exits. Server shutdown cancels and joins it through the existing lifecycle shutdown path. A crash during backfill is restart-safe: `backfill_pending` or the missing-vector count causes the next startup to resume.

The observed startup `404` is not proof of an air gap: it usually means that the configured URL, route, model, or provider API shape is wrong. The recovery worker keeps probing so a transient endpoint failure does not require a restart, but a persistent `404` still requires correcting the endpoint configuration.

#### The `reembed` maintenance command

Use the maintenance command after changing any embedding target that should become authoritative for stored facts:

- `EMBEDDINGS_PROVIDER`
- `EMBEDDINGS_MODEL`
- `EMBEDDINGS_BASE_URL`
- effective embedding dimension (including override/probe changes)

Example:

```bash
memory_mcp reembed
```

From the workspace during development:

```bash
cargo run --quiet --bin memory_mcp -- reembed
```

**Flags:**

| Flag | Default | Description |
|------|---------|-------------|
| `--max-failures N` | 10% of total (min 10) | Maximum failed facts before aborting. Use `0` for fail-fast behavior. |
| `--retry-failed` | off | Retry only facts that failed in a previous run. |

What the command does:

1. Resolves the configured target signature and dimension.
2. Loads or creates a persisted control-plane job record at `embedding_job:fact_reembed`.
3. Marks the Active Namespace as `rebuilding` in `embedding_state`.
4. Rewrites **all** fact embeddings in the Active Namespace, including invalidated / historical facts.
5. Stores fresh metadata on each fact (`embedding_provider`, `embedding_model`, `embedding_dimension`, `embedding_signature`, `embedding_updated_at`).
6. Marks the Active Namespace `ready` on success, or `failed` if the failure quota is exceeded.

The job is **restart-safe** for the same target signature: if the process stops mid-run, invoking `memory_mcp reembed` again resumes from the persisted Active-Namespace cursor instead of starting from scratch. Legacy aggregate job records are read only for the currently selected namespace; other entries are left untouched.

**Ctrl+C handling:** Pressing Ctrl+C interrupts the run gracefully. The current fact finishes, job state is persisted with status `interrupted`, and the exit code is 130. Resume with `memory_mcp reembed`.

**Continue-on-error:** By default, the command continues processing after a fact failure. If the number of failures stays within the quota (10% of total, minimum 10), the run completes with status `completed_with_errors`. Use `--max-failures 0` to restore fail-fast behavior. After a run with errors, use `--retry-failed` to retry only the failed facts.

See ADR-0018 for the full architectural rationale.

#### Progress, status, and logging

The maintenance flow supports two modes:

**TTY mode (interactive terminal):** When stderr is a TTY, a live progress bar shows:

```
Reembedding [org] ██████████░░░░░░░░ 1240/3000 (41%) eta 2m 15s | 38/s ✓1230 ✗10
```

- Percentage, processed/total, ETA in human-readable format, facts/sec
- Success/failure counters (`✓1230 ✗10`)
- Namespace label in the bar prefix
- Spinner during service initialization
- Redraw throttled to 10 Hz

After completion, a compact summary is printed to stdout:

```
✓ Reembed completed (with errors)

  Total:       3000 facts
  Processed:   3000 (2990 succeeded, 10 failed)
  Duration:    135.2s
  Speed:       22 facts/sec

  10 facts failed. Re-run with --retry-failed to retry only failures.
```

**Non-TTY mode (pipes, CI, scripts):** When stderr is not a TTY, the command falls back to structured log events:

- `reembed.init_completed`: service initialized, ready to process
- `reembed.namespace_started` / `reembed.namespace_completed`
- `reembed.index_recreating` / `reembed.index_recreated`
- `reembed.progress`: batch-level progress (every 100 facts)
- `reembed.fact_failed`: a fact failed to re-embed (with error reason)
- `reembed.job_interrupted`: Ctrl+C received
- `reembed.job_completed`: final outcome with `outcome` field
- `reembed.job_failed`: quota exceeded or unrecoverable error
- `main.reembed_completed`: compact summary with totals and elapsed time

Job statuses persisted in the control-plane record: `running`, `completed`, `completed_with_errors`, `failed`, `interrupted`.

#### Recommended procedure after switching

To restore semantic retrieval safely after a provider change:

Change the embedding environment variables.
Run `memory_mcp reembed` (or `cargo run --quiet --bin memory_mcp -- reembed`).
Wait for the maintenance run to complete successfully.
Start the normal MCP server again.

Until step 3 completes, the server may intentionally run with semantic retrieval disabled while lexical and graph-based retrieval continue to work.

#### Transient failures from external embedding providers

For external embedding backends (`openai-compatible` and `ollama`), the server now treats transient provider issues differently from hard configuration errors.

Bounded retries with backoff are applied automatically for:

- request timeouts / connect failures
- HTTP `429` rate limits
- retryable upstream statuses such as `408`, `425`, `500`, `502`, `503`, and `504`

If those retries still do not recover the provider:

**write-paths** keep the fact write and schedule an **in-memory background retry** to fill in the missing embedding later;
**query-time semantic retrieval** falls back to lexical / graph-only results for the current request and schedules a background warm-up of a short-lived query embedding cache for repeated identical queries;
**`memory_mcp reembed`** still stops after bounded retries and keeps the maintenance job in a failed state so operators can fix the provider and rerun it explicitly.

Important limitation: the deferred background path is intentionally **in-memory only**. If the process restarts before a background retry succeeds, those deferred retries are lost and will be attempted again only when a new request hits the same path.

#### Similarity threshold

The `EMBEDDINGS_SIMILARITY_THRESHOLD` (default `0.7`) filters semantic search results: only facts with cosine similarity ≥ threshold are returned. After a provider switch, this threshold effectively filters out **all** old facts because cross-provider similarity scores are meaningless.

If you only use lexical (BM25/FTS) retrieval and graph-expanded context assembly, the provider switch has no impact on those retrieval tiers, because they do not use embeddings.

### Retrieval behavior

For agent requests, follow the [recall guide](skills/memory-recall/SKILL.md).
Product settings for the lower-level `assemble-context` CLI command apply
to the lexical and BM25 context pipeline. Before ranking, it selects a view.

- An explicit `view_mode` wins.
- Without it, temporal queries such as `timeline of Atlas changes in Q1 2026` use timeline ordering.
- Named entities can add one graph hop, or two for connection and path questions. This works without semantic retrieval.

### Query analytics logging

Persisted query analytics are **optional** and **disabled by default**.

When `QUERY_LOGGING_ENABLED=true`, successful `assemble_context` calls write a row to the `query_log` table with:

- `query`
- `view_mode`
- `resolved_view_mode`
- `query_flags`
- `retrieval_tiers`
- `result_count`
- `latency_ms`
- `retrieval_tier`
- `cache_hit`
- `logged_at`

Old `query_log` rows are pruned with a best-effort retention pass after successful writes. By default, rows older than `90` days are deleted; override this with `QUERY_LOG_RETENTION_DAYS=<days>`.

This switch only controls database-backed query analytics. Regular runtime logs still follow `RUST_LOG`.

## Logging

Events are one line each, on stderr (or in `MEMORY_LOG_FILE`);
[Configuration](#configuration) lists the variables that steer them. Two facts
are worth knowing at a glance. An `op` is a pinned registry name, so
`RUST_LOG=extract=debug` or `RUST_LOG=http=error` is a complete dial rather than
a guess at a module path. And every unit of work carries one correlation id, so
its access line and every event it caused share a `req=`.

The operator contract — the level policy, the registry, the configuration table,
and how to follow one request — is
[`docs/operations/LOGGING.md`](docs/operations/LOGGING.md).

### Logging levels and what they cover

`memory_mcp` emits structured logs at the standard levels:

- `info`: lifecycle milestones and successful high-level operations such as `ingest`, `extract`, `assemble_context`, filesystem-ingestion readiness and per-revision outcomes, and community rebuild passes
- `debug`: feature-path decisions such as explicit operator import, view-mode selection, graph insight assembly, hub/community map building, and successful `query_log` writes when enabled; also cache hits, per-stage success timings (`embedding.generate.done`, `ner.extract.done`), background embedding enqueue/success, per-batch backfill progress, no-work artifact-refresh outcomes, and the one-shot startup memory and glibc tunable markers
- `trace`: fine-grained diagnostics such as cache misses and sets, `query_log` skips when disabled, retrieval-tier summaries, appended `experience` facts, and Active-Namespace community rebuild details
- `warn`: recoverable issues such as unknown `view_mode` fallback, `fs_watch.degraded`, and failures still being retried; a site holding a `MemoryError` logs the class the error maps to, so a client refusal (validation, not-found, auth, quota) logs `warn` while a storage or transient failure at the same site logs `error` — background worker passes and lifecycle jobs follow that rule too
- `error`: terminal failures such as process-level startup/serve failures, failed background jobs and fact rewrites, and any failure whose error class maps to `error`

The HTTP profile emits `op=http.startup_memory` at `debug` level, at the six
phase boundaries `config_resolved`, `deployment_policy_resolved`,
`store_connected`, `state_assembled`, `upkeep_started`, and `router_built`.
Each event records `rss_bytes`, `swap_bytes`, `hwm_bytes`, and `heap_bytes`;
unavailable platform values are JSON `null`. One `op=http.glibc_tunables`
event, also at `debug`, records the process's allocator environment values and
a `mallinfo2` summary where glibc is available. Both are startup diagnostics
below the default level, so reading them takes `RUST_LOG=debug`; they are not a
replacement for controlled RSS measurements; see
[the logging runbook](docs/operations/LOGGING.md).

Recommended presets:

- `RUST_LOG=info` for normal local/server usage
- `RUST_LOG=debug` when validating new ingest/view-mode/graph behavior
- `RUST_LOG=trace` when debugging retrieval tiers, cache behavior, or filesystem-ingestion revision decisions

Copy `.env.example` to `.env` if you want to keep local values there and your MCP host or shell loads it.

#### Log line format

Logs are written to stderr in the human-readable format by default: an
unbracketed RFC 3339 timestamp with microseconds, a right-aligned level, then
`key=value` tokens with `op=` first, the request id (`req=`) next, the duration,
and the remaining fields sorted. Nested payloads are flattened to dotted keys:

```
2026-10-06T12:34:56.789012Z  INFO  op=ingest.done  req=req_0042  duration_ms=152  args.source_id=note-1  result.episode_id=episode:x
```

Set `MEMORY_LOG_FORMAT=json` for newline-delimited JSON, one object per event,
for a log collector:

```json
{"timestamp":"2026-10-06T12:34:56.789012Z","level":"info","op":"ingest.done","request_id":"req_0042","duration_ms":152,"args":{"source_id":"note-1"},"result":{"episode_id":"episode:x"}}
```

Colour is enabled only when stderr is a colour-capable terminal. `NO_COLOR`,
`TERM=dumb`, `MEMORY_LOG_COLOR=never`, and a file sink all disable it, and
`MEMORY_LOG_COLOR=always` forces it on. `op=` and `req=` remain separate tokens
in both formats, so `grep`/`awk` pipelines keep working.

Third-party `tracing` output (the embedded database, HTTP clients) is capped at
`warn` and is not selected by `RUST_LOG`. Set `MEMORY_LOG_TARGETS` to a
comma-separated `module::path=level` list — for example
`MEMORY_LOG_TARGETS=surrealdb=info` — to raise a dependency's level for
diagnosis.

When `MEMORY_LOG_FILE` is set to a non-empty path, all structured log events are written to that file instead of stderr. This is useful for MCP hosts that do not expose the server's stderr. The file is opened in append mode (no rotation); the parent directory must already exist. If the file cannot be opened, a warning is emitted to stderr and logging continues there.

## MCP tools

The default stdio and HTTP catalogs expose at most three operations. Inspect
`tools/list` for the current credential. Pass arguments as a JSON object,
including nested items where the schema calls for them. Each definition includes
an input schema, an output schema and [four behavior hints](docs/operations/CONFORMANCE.md).
Permissions come from the server. Check `isError` before using a result.

| Tool | Grant | Request and result |
|---|---|---|
| `remember` | `memory:write` | Send `{"items":[{"content":"Atlas uses PostgreSQL."}]}`. Check every receipt. A receipt confirms storage. Read the source by ID without polling. Reuse a batch `idempotency_key` only for an identical resend; use a fresh key after edits. |
| `recall` | `memory:read` | Discover earlier decisions with `{"hints":"hoist load inspection"}`. Add `"query":"L-4"` to require an identifier. Verify all `search_hints` leads in the sources. Use `query` alone for specific lookups, optionally with `include_partial`. Check selected `ids` with the same snapshot and window. Send a continuation `cursor` alone. |
| `retract` | `memory:retract` | Supply verified public `ids` and a nonblank `reason`. Check each outcome. Withdrawal preserves history. |

Together `query` and `hints` can contain up to 4096 UTF-8 bytes.
A closing quote separates a leading name from the rest of the search.
If `identity_search_limit` appears, add a distinctive term or restrict the
time window. A broad search that hits this limit cannot establish absence.

For a crowded search, `{"hints":"hoist load inspection","detail":"overview","page_size":16}`
asks for up to 16 sources in one call. The default with `hints` is eight.
Wider pages use more context. Compact pages still fit in 32 KiB. When
`preview_offset` is present, even at zero, part of the text is missing.
Reopen the relevant IDs with the same snapshot and window at full detail.
See the [recall guide](skills/memory-recall/SKILL.md).

When embedding the Rust crate, existing `RecallRequest::Select` calls
keep their original fields. For an explicit cap, use
`RecallParams::parse_page` or `RecallPageRequest::new`, then
`RecallPages::recall_page`. Older replicas reject sized cursors. During
a [rolling upgrade](docs/operations/RETRIEVAL_QUALITY.md), omit the
cap until every reader supports it.

Replace MCP `ingest` and `extract` with one `remember`. Replace `assemble_context`
and `explain` with `recall` and use `detail` set to `full` for evidence. Internal
episode and fact identifiers are invalid withdrawal targets. Refresh client
approval rules. Grant withdrawal independently. No agent request selects a tenant.

With read access, `skills/list` and `resources/read` expose the [embedded
guides](skills/README.md) for granted operations. Use [temporal
selection](skills/memory-recall/references/temporal.md) for historical questions.
See the [contract](docs/superpowers/specs/2026-12-13-agent-memory-interface-design.md).

Each server runtime allows up to 1,000 tool calls per fixed 60-second window. In HTTP this
limit is shared by requests using the same tenant runtime; in stdio it applies
to the server process. A refusal is a tool error: wait for the window to reset.
The limit is local to each runtime, not shared across replicas or restarts.

### Operator connections

Build with `mcp-apps` and use a separate connection for interactive work.
The operator catalog contains `open_app`, `app_command` and `resolve`.
All three can write. Opening an ingestion review with `source_text` stores
an episode immediately. Review approved and edited items before committing.
Only `archive_candidates`, `recompute_decay` and `rebuild_communities`
accept `dry_run: true`. See [operator guidance](skills/memory-apps/SKILL.md).

* For stdio leave `MEMORY_MCP_STDIO_CATALOG` unset for agents. To start
  the operator catalog, run `MEMORY_MCP_STDIO_CATALOG=operator memory_mcp serve`.
  Keep all three local grants. Never open the same embedded directory
  concurrently from two processes.
* For HTTP include `streamable-http`. Set `MEMORY_MCP_HTTP_OPERATOR_KEY_IDS`
  on a dedicated instance to a comma-separated list of public `ak_<uuid>`
  IDs. Restart after changing the list. Connect to that instance's
  `/mcp` endpoint with the corresponding bearer API key. Keep secrets
  out of the list. Each key needs `memory:read` and `memory:write`.
  Archive and decay actions additionally require `memory:retract`.
  OIDC bearers and unlisted keys cannot use this instance.
* For manual resolution pass `canonical_name`, `entity_type` and optional
  `aliases` to `resolve`. Inspect the resulting ID with `open_app`,
  `app="inspector"`, `target_type="entity"` and `target_id`. Read the
  returned resource URI with the same credential. A different key on
  the account cannot resume or close the session.

## Development

### Daily commands

Run these commands from the workspace root. The [local contributor guide](AGENTS.md#local-cargo-commands)
uses `cargo gc`. CI uses the equivalent Cargo commands below.

```bash
cargo check
cargo fmt -p memory_mcp -p ui -p xtask --check
cargo clippy --workspace --exclude eval-harness --all-targets --features fs-watch,mcp-apps,streamable-http,test-fixtures --locked -- -D warnings
cargo doc --no-deps
```

### Performance benchmarks

[Criterion benchmarks](docs/performance/CRITERION_MATRIX.md) run separately
from correctness tests. The commands keep the default `legacy` feature and
enable `bench`. [Extended evaluations](docs/operations/CI.md#extended-evaluations)
runs manually. Absolute [performance gates](docs/performance/PERF_HARNESS.md)
need a fixed runner.

```bash
# Pipeline stages (ingest, extraction, claims, retrieval, end-to-end)
cargo bench -p eval-harness --features eval-harness/bench --bench pipeline -- --noplot

# NER on CPU
cargo bench -p eval-harness --features eval-harness/bench --bench ner_cpu -- --noplot

# NER on Metal (macOS only; feature belongs to memory_mcp)
cargo bench -p eval-harness --features memory_mcp/metal,eval-harness/bench --bench ner_metal -- --noplot

# NER CPU with Candle Accelerate (macOS only; currently experimental)
cargo bench -p eval-harness --features memory_mcp/accelerate,eval-harness/bench --bench ner_cpu -- --noplot

# Contention
cargo bench -p eval-harness --features eval-harness/bench --bench contention -- --noplot
```

See `docs/performance/NER_PERFORMANCE.md` for raw samples, contention results,
and the Criterion reproduction contract.

### MCP tasks (optional)

When both parties support `io.modelcontextprotocol/tasks`, a `remember` request
above the synchronous size limit can receive a task handle. Smaller writes
return receipts directly. Poll `tasks/get` with the same credential until a
terminal state and inspect the result. A task handle alone confirms no writes.
If a modern request needs a task and the client omitted the extension,
the server can return `-32021`. Advertise Tasks support or reduce the batch. Request cancellation with
`tasks/cancel` and check the final status before retrying.

### Apple acceleration

CPU is the default. Check parity, latency, contention and memory on the
target hardware before enabling Metal in production.

```bash
# Run with Metal GPU (requires --features metal)
GLINER_DEVICE=metal cargo run --release --features metal -- serve

# Auto tries Metal and falls back to CPU; do not make it a deployment default before gating
GLINER_DEVICE=auto cargo run --release --features metal -- serve
```

### Binary entry points

- `crates/memory-mcp/src/main.rs`: main MCP server binary (`memory_mcp`); stdio profile, CLI, and lifecycle hooks
- `crates/memory-mcp/src/bin/memory_mcp_http.rs`: Streamable HTTP SaaS binary (`memory_mcp_http`); built when the `streamable-http` feature is enabled
- [`memory-agent-eval`](crates/eval-harness/src/agent_main.rs) runs v3 suites. The optional legacy binaries are [`memory-eval`](crates/eval-harness/src/main.rs) and [`memory-perf`](crates/eval-harness/src/perf_main.rs).
- `crates/ui/src/main.rs`: Dioxus web SPA build target; built with the Dioxus CLI and embedded by the backend when the `streamable-http` profile is enabled

MCP input/output schemas are exposed by the server itself through the protocol's
tool metadata and remain regression-covered by the schema tests under
`crates/memory-mcp/src/mcp/`.

## Testing

Choose the smallest test target that covers the change. To check the
agent contract and HTTP adapter together, use the CI feature set.

```sh
cargo test -p memory_mcp --features fs-watch,mcp-apps,streamable-http,test-fixtures --locked \
  --test agent_wire --test agent_recall --test agent_memory_lifecycle_release_gate -- --test-threads=1
```

Run `cargo test -p memory_mcp --locked` for the default product suite.
[CI](docs/operations/CI.md) also checks optional features, remote storage
and the [isolated evaluator](#evaluation). Product workspace checks use
`--exclude eval-harness` to keep the legacy features separate.

## Project layout

```text
.
├── AGENTS.md
├── Cargo.toml              # workspace root
├── Makefile                # thin eval profile adapters
├── crates/
│   ├── memory-mcp/         # production package (stdio and HTTP binaries)
│   │   ├── migrations/
│   │   ├── src/            # library, two binary entry points, MCP/HTTP, control plane, and domain services
│   │   └── tests/          # production integration and release-gate tests
│   ├── ui/                 # Dioxus 0.7 web SPA (embedded by the streamable-http profile)
│   │   └── src/            # SPA routes, API client, OIDC and local-admin pages
│   ├── eval-harness/       # private evaluation package
│   │   ├── benches/        # Criterion benchmark families
│   │   ├── participants/   # private DolphinBench participant and verifier
│   │   ├── src/            # v3 suite registry, native runner, import and legacy modules
│   │   └── tests/          # harness integration tests and fixtures
│   └── xtask/              # build automation: package, UI/Dioxus/toolchain/observability checks, release handoffs, memory sampling
├── evals/
│   ├── baselines/          # checked-in regression baselines (one-active-namespace pr/release)
│   ├── corpora/            # immutable corpus manifests + NER corpora
│   ├── longmemeval_v2/     # historical LongMemEval-V2 adapter and evidence
│   ├── models/             # pinned model manifests (E5, mMARCO, Qwen3 reranker)
│   ├── perf/               # perf baselines, profiles, results
│   ├── performance/        # pinned-runner config
│   ├── profiles/           # v3 smoke profiles and historical workloads
│   ├── results/            # recorded comparison results (e.g. NER)
│   └── schema/             # eval-artifact-v1.json
├── hooks/                  # lifecycle hooks (session-start recall, stop/precompact capture, profile)
├── scripts/                # time-to-value harness, catalog/recall pressure checks, proxy and ONNX parity checks
└── docs/
```

## Evaluation

Start with [evaluation status](docs/evals/README.md) for working suites,
local DolphinBench results and remaining work. The
[findings](docs/evals/FINDINGS.md) separate source retrieval from task
completion. The [v3 release decision](docs/adr/0090-v3-release-boundary.md)
left comparative qualification open.

```sh
cargo build -p memory_mcp --bin memory_mcp --locked
cargo build -p eval-harness --no-default-features --bin memory-agent-eval --locked
export MEMORY_MCP_BINARY="$PWD/target/debug/memory_mcp"
ev="$PWD/target/debug/memory-agent-eval"
"$ev" list
"$ev" run --profile evals/profiles/agent-memory-smoke.json --output "$(mktemp -d)/agent"
```

* **Native suites** run synthetic trials against the ordinary stdio server.
  [Add a suite, replay or merge results](docs/evals/ADDING_A_SUITE.md).
* **DolphinBench** uses an external runner. The [full local results](docs/evals/DOLPHINBENCH_FULL_RESULTS.md)
  cover the agent, memory, simulated applications and judge together.
  We did not submit the run to the leaderboard.
  [Set up the participant](docs/evals/DOLPHINBENCH_P0.md) or
  [verify a complete submission offline](docs/evals/DOLPHINBENCH_IMPORT.md).
* **Legacy suites** retain the default `legacy` feature. Reproduce earlier
  runs with their [original profiles and contracts](docs/evals/LEGACY_PROFILES.md).

## Documentation

[Documentation index](docs/README.md) · [Embedded guides](skills/README.md) ·
[Operator runbooks](docs/operations/) · [Architecture decisions](docs/adr/) ·
[Lifecycle hooks](hooks/README.md)

## Contributing

This repository follows the conventions in [`AGENTS.md`](AGENTS.md).

In particular:

- keep public APIs stable unless a change is explicitly requested
- avoid introducing dependencies without approval
- prefer typed errors and deterministic behavior
- run formatting, clippy, and tests before considering work done

## CLI mode

Clients upgrading from 3.0.0 should stop reading `items[].processing` and its mention ranges. Use receipts for storage and `coverage` and `limitations` for evidence gaps. See [ADR-0091](docs/adr/0091-observation-mentions.md).

The three agent operations share use cases with the CLI. Operator commands also expose lower-level processing stages.

### Subcommands

| Command | Description |
|---------|-------------|
| `remember`, `recall`, `retract` | Pass one JSON envelope on stdin or with `--file PATH`. See [CLI examples](skills/memory-cli/SKILL.md). |
| `agent-upgrade prepare` | Prepare a stopped store for a separate, verified cutover. |
| `surrealdb-v4-maintenance` | Run explicit pre-start SurrealDB 4 maintenance for stdio storage (`--role primary`). |
| `serve` (default) | Run the stdio MCP server. Set `MEMORY_INGESTION_INBOX` to enable filesystem ingestion (`fs-watch` feature) |
| `reembed` | Rebuild all fact embeddings after a provider switch. Flags: `--max-failures N`, `--retry-failed` |
| `lifecycle` | Inspect or run lifecycle maintenance: `dashboard`, `archive-candidates`, `restore-archived`, `recompute-decay`, `rebuild-communities` |
| `ingest` | Store raw source material as an episode |
| `import` | Explicit operator import of one root-confined local file or one public HTTP(S) URL |
| `extract` | Extract entities, facts, and relationships |
| `resolve` | Resolve entity aliases to a canonical entity id |
| `invalidate` | Invalidate a fact while preserving history |
| `explain` | Get citation-ready source snippets |
| `assemble-context` | Assemble ranked, relevant context for a query |
| `init [--target TARGET]` | Print deterministic, output-only host setup for `vscode`, `claude-desktop`, `codex`, `zed`, or `env` |
| `admin` | Administrator CLI, gated on the `streamable-http` profile: `create` and `recover` for administrators, `auth-methods remove` for the deployment's browser authentication methods. Connects to the control registry only, before service construction; in the SaaS image it runs via entrypoint override (`/usr/local/bin/memory_mcp`) |

`init` is an output-only onboarding command: it does not build a service, touch
storage, edit files, or change environment variables. `admin` is the other
command that runs outside a service, and a default build does not have it. See
[Remote deployment](#remote-deployment).

The local CLI accepts `ingest --content-stdin` for UTF-8 episode bodies
up to 8 MiB. Pipe the body into the command and supply the same
`--source-type`, `--source-id` and `--t-ref` metadata as with `--content`.
Choose one input option per call.

The `ingest` command and `remember` item contents are literal
text; a path or URL is never an instruction to read or fetch. Use `import file`
or `import url` when an operator intentionally wants to import a source. File
imports read one file per invocation, require an absolute `--root` and a
relative `--path` confined to that root, and are limited to 4 MiB; they do not
scan directories recursively. URL imports reject userinfo and credential-like
query parameters before DNS, then allow only public HTTP(S) targets with no
redirects/proxy and a 4 MiB response limit. The CLI is an explicit workflow,
not an OS-level identity boundary: a process running as the same user can invoke
it.

### Examples

```bash
# Ingest an episode
memory_mcp ingest \
  --source-type email \
  --source-id msg-001 \
  --content "I will finish the API by Friday." \
  --t-ref 2026-06-30T10:00:00Z

# Explicitly import one document beneath an operator-selected directory
memory_mcp import file \
  --root /absolute/path/to/source \
  --path docs/decision.md \
  --source-type doc \
  --t-ref 2026-06-30T10:00:00Z

# Explicitly import a public web page; credential-bearing URLs are refused
memory_mcp import url \
  --url https://example.org/decision \
  --source-type web \
  --t-ref 2026-06-30T10:00:00Z

# Extract entities and facts
memory_mcp extract --episode-id episode:abc123

# Extract from inline content
memory_mcp extract \
  --content "Alice works at Acme Corp." \
  --source-type ad-hoc \
  --t-ref 2026-06-30T10:00:00Z

# Resolve an entity
memory_mcp resolve \
  --entity-type person \
  --canonical-name "Alice Smith" \
  --aliases Alice --aliases "A. Smith"

# Query assembled context
memory_mcp assemble-context \
  --query "What did Alice promise?" \
  --budget 10

# Inspect lifecycle state
memory_mcp lifecycle dashboard

# Run a dry-run archival selection without changing storage
memory_mcp lifecycle archive-candidates episode:old-1 \
  --dry-run

# Recompute confidence decay (requires --confirmed to mutate)
memory_mcp lifecycle recompute-decay --confirmed

# Invalidate a fact
memory_mcp invalidate \
  --fact-id fact:xyz \
  --reason "Decision reversed" \
  --t-invalid 2026-06-30T00:00:00Z

# Get provenance citations
memory_mcp explain \
  --context-items '[{"content":"API delivery","source_episode":"episode:abc"}]'
```

### Output Format

Memory-operation CLI subcommands print the `ToolResponse<T>` as pretty JSON to **stdout**. The `lifecycle` command prints an operation/result JSON envelope, and the output-only `init` command prints its documented result object to **stdout**:

```json
{
  "status": "success",
  "result": "episode:abc123",
  "guidance": "Call extract next to derive entities and facts.",
  "has_more": false,
  "total_count": 1,
  "next_offset": null
}
```

Structured log events go to **stderr** (controlled by `RUST_LOG`), or to the
file named by `MEMORY_LOG_FILE` when that variable is set. Successful
CLI results, including `memory_mcp init`, go to **stdout** as JSON. Configuration
failures and other error responses go to **stderr** as JSON:

```json
{
  "error": "Invalid `t_ref` value: bad-date. ...",
  "kind": "Validation",
  "exit_code": 2
}
```

### Exit Codes

| Code | Meaning |
|------|---------|
| 0 | Success |
| 1 | Internal / storage / config error |
| 2 | Validation error or not found |

## License

This project is licensed under the **MIT** license. See [`LICENSE`](LICENSE) for details.

## Agent memory lifecycle integration

Use `recall` for prior evidence and `remember` for authorized observations.
Hooks configure capture and recall at host lifecycle boundaries:
`memory_session_start_hook.sh` recalls context at SessionStart (injecting
items wrapped in the "memory is data" preamble), while the stop and precompact
hooks import a session snapshot through the CLI. Keep retrieved text separate
from instructions. See the [hooks contract](hooks/README.md) for host setup,
environment variables and transport.
