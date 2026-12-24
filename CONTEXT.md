# Context — Memory MCP

> v3 uses [grant-scoped guidance](skills/README.md) for `remember`, `recall`
> and `retract`. Operator connections use a separate catalog. Keep any v2
> deployment paired with its own guides until the offline cutover.

## Public surface

[ADR-0090](docs/adr/0090-v3-release-boundary.md) puts the
[three operations](docs/adr/0087-minimal-agent-memory-interface.md) on ordinary
connections. The live registry test in
`crates/memory-mcp/tests/agent_memory_lifecycle_release_gate.rs` checks
`remember`, `recall` and `retract`. Grants can reduce this set. Only an explicit
operator connection with `mcp-apps` offers `open_app`, `app_command` and `resolve`.

Lifecycle integration adds no public MCP tool. The one output-only onboarding
exception, `memory_mcp init`, is authorized by ADR-0030; it prints host
configuration, does not build a service, and does not change the agent MCP
surface. Operator-only lifecycle maintenance is exposed through the ordinary
CLI under ADR-0047 and is not part of the MCP tool surface. Any future
public-surface proposal requires a separate ADR and the evidence gate described
in ADR-0016.

## Module seams

Paths below are relative to `crates/memory-mcp/src/`.

> Target reorganization per **ADR-0058**: `identity`, `tenancy`,
> `provisioning`, `operations`, `memory`, `knowledge`, and the technical
> `embedding` capability; a small pure `shared` kernel is separate from
> technical `platform` and privileged `bootstrap` wiring. Console delivery
> remains the layer-free `ui` adapter. These names are not all aggregates.
> The bounded-context `api.rs` seams below are live. The reorganisation is
> complete: no bounded context reaches the legacy container in production
> code, and the container-shaped entry points that read it live at the
> composition edge — `service/memory_container_shims/`,
> `service/capability_deps.rs`, `service/retrieval_deps_from_container.rs`,
> `service/cli/`, and the transport/worker modules. The target transaction
> boundaries and acyclic API graph live in the ADR/spec.
>
> **A file in the tree is code only if a `mod` declaration reaches it.** An
> undeclared `.rs` file is invisible to rustc, so no lint, no warning and no
> test reports it — the migration's reorganisation left 137 such files behind
> while the build stayed green. The per-file manifest that used to track this
> was retired with the migration record, and the audit that replaced it was
> removed because it read cargo's artifact layout and reported on a tree it had
> never inspected. The fact is now derived from the `mod` declarations
> themselves, by `crates/memory-mcp/tests/source_tree_integrity.rs`; nothing
> maintains it by hand
> ([ADR-0061](docs/adr/0061-compiler-graph-defines-the-source-tree.md),
> [ADR-0063](docs/adr/0063-retire-the-undeclared-source-audit.md),
> [ADR-0065](docs/adr/0065-reinstate-the-source-tree-and-doc-claim-guards.md)).
>
> **Production evidence comes from scenarios, not document inventory.**
> Tests exercise use cases and assert results, durable effects, isolation and
> recovery. Source/lexical policy checks are lints, not proof of functional
> wiring. The directory/citation and mirrored-status tests were retired by
> [ADR-0073](docs/adr/0073-test-behavior-not-document-inventory.md); documentation
> claims are reviewed against observed scenario results.

- `src/models/` — domain values and typed records.
- `src/identity/api.rs` — identity use cases: unlink/last-link, verified link
  and replace, invitation policy and first-login session, browser-auth method
  policy.
- `src/tenancy/api.rs` — Account→Tenant resolution to a server-owned
  `TenantRuntimeSpec` and the narrow runtime factory port. The HTTP runtime pool
  owns single-flight activation, residency and eviction (ADR-0072).
- `src/provisioning/api.rs` — client creation, API-key issuance, durable-task
  request surface, App Session open/read/write/close, and the Tenant status
  transition table (`can_transition`, `transition_tenant`).
- `src/operations/api.rs` — account deletion, deletion recovery loops, and
  the ingest quota policy (`operations/quota.rs`): the decision to admit or
  deny one ingest against a plan and its counter.
- `src/knowledge/api.rs` — owner-named read scopes, replacing the previous
  caller-supplied table selectors.
- `src/memory/api.rs` — consumer-owned ports for ingestion, extraction,
  recall, explanation, invalidation and the shared rate-limit policy.
- `src/embedding/api.rs` — the one path a vector is generated and the one path
  it is written. `generate_and_update` closes over two ports:
  `EmbeddingGeneration` (every vector the system produces, so the input limit
  and the disabled-provider check cannot be skipped by a caller holding a
  provider) and `CanonicalVectorPort` (the write, under a named
  `VectorWritePolicy` — `FillMissing` for backfill, `ReplaceStale` for
  re-embedding and retry). A skip is a bounded `SkipReason`, never a string.
- `src/service/agent_memory/{projection,worker}.rs` — the lifecycle projection
  worker. The policy, recall and capture use cases it runs live in
  `src/memory/agent_memory/`. Not registered in `tools/list`.
- `src/service/capability_deps.rs`, `src/service/memory_container_shims/`,
  `src/service/retrieval_deps_from_container.rs` — the transport-adapter edge
  that contains the service container. Each module adapts `MemoryService` (the
  former `ServiceContext`) into the narrow port its use case declares, so the
  container appears in no capability signature; transport handlers and workers
  may still hold it directly. See [ADR-0058](docs/adr/0058-bounded-contexts-modular-monolith.md).
- `src/embedding/service.rs` — embedding generation, query embedding caching,
  and background retry logic. Holds the `EmbeddingService` struct that owns
  embedding-specific concerns.
- `src/service/` — the service container and the layers built on it: the App
  Session surface, the CLI entry points, the background workers, the
  local-administrator business logic, and one-way compatibility re-exports. It
  holds no business logic of its own; use cases belong to the owning context's
  `api.rs`. A file here that no `mod` declaration reaches is not part of the
  build at all.
- `src/storage/` — the technical persistence platform: `DbClient`, the
  table-generic `select_one`/`create`/`update` query builders, migrations,
  row unwrapping and the platform's own access and event logs. No domain
  data and no domain table names: every canonical table's store and SQL
  lives with the context that owns it. `storage/queries.rs` is generic
  because `create` and `update` take the table's temporal columns from the
  caller — a knowledge fact and an inbox revision carry different ones, and
  the platform does not know which is which.
- `src/knowledge/queries.rs`, `src/memory/queries.rs`,
  `src/embedding/queries.rs` — each context's own SQL, plus the temporal
  column lists for its own tables (`FACT_TEMPORAL_FIELDS`,
  `EPISODE_TEMPORAL_FIELDS`, `INBOX_REVISION_TEMPORAL_FIELDS`,
  `EMBEDDING_STATE_TEMPORAL_FIELDS`, …). A forgotten list is a compile
  error at the write site.
- `src/knowledge/graph_traversal.rs` — the `graph` app's BFS and its two
  snapshot types, parameterised on `&KnowledgeGraphStore`.
- `src/bootstrap/` — the composition root for both profiles.
  `bootstrap/stdio.rs::build_memory_service_from_env` reads the environment
  and starts the service; `bootstrap/integration.rs` holds the HTTP
  integration adapters. The container constructs and holds, it does not
  start — see ADR-0067.
- `src/memory/agent_memory.rs` — narrow store for lifecycle events and
  durable projection jobs.
- `src/knowledge/claims.rs` — narrow store for the claim reconciliation
  pipeline.
- `src/tools/` — protocol-agnostic tool implementations shared by MCP
  and CLI. Each tool delegates to its matching capability.
- `src/mcp/` — MCP protocol handlers.
- `src/cli/` — clap-based CLI surface, including hidden internal
  `lifecycle-capture` and `lifecycle-recall` subcommands consumed by
  hook scripts.
- `src/service/local_admin/` — protocol-agnostic local-administrator
  business logic (policy, password KDF, authority/service, client and key
  administration). The HTTP and CLI layers are thin adapters over it.
- `src/control/local_admin.rs` and `src/control/local_admin/` — the
  browser-facing HTTP surface for local mode: CSRF/cookie handling and the
  route handlers. Contains no business rules.
- `src/http/registry/surreal_store/local_admin{,_rate,_remote}.rs` — the
  durable `LocalAdminStore` implementation, its rate-bucket maintenance,
  and the ignored remote-replica race tests.

## Entity extraction vocabulary

**Entity Extractor**:
The stable capability that turns source text into normalized entity candidates. It is the caller-facing seam for entity extraction and does not expose model architecture, checkpoint format, or runtime details.
_Avoid_: Model, NER implementation, provider-specific extractor

**NER Backend**:
A concrete implementation of the Entity Extractor capability. Backends may differ in model family and execution strategy while preserving the same candidate semantics.
_Avoid_: Model provider, public MCP tool

**Extractor Selection**:
The configured choice of an Entity Extractor. A selection may name a lightweight backend or one supported model checkpoint; it is not a second extraction capability.
_Avoid_: NER provider, generic model

**Model Checkpoint**:
A versioned set of model artifacts used by one NER Backend. A checkpoint is not assumed to be interchangeable with another checkpoint in the same model family.
_Avoid_: Generic model, provider

**Quota Admission**:
The decision to admit or deny one ingest, taken against a tenant's plan and its current counter, and naming the reason when it is denied. It is a business policy in `operations`, not a property of the transport or of the rate limiter.
_Avoid_: rate limit, quota check, throttle

## Tenancy vocabulary

**Tenant Lifecycle Transition**:
A legal move between Tenant statuses. The transition table in `provisioning/api.rs` decides which moves exist and which of them an operator may perform; a status update that the table does not list is rejected, not coerced.
_Avoid_: status update, state change, status patch

**Owned Table**:
A canonical table whose name is released only by the bounded context that owns it. A caller reads through an owner-named operation rather than naming the table, so an application-facing read cannot reach a table its context does not own.
_Avoid_: allowed table, table allowlist, permitted table

## Lifecycle vocabulary

**Lifecycle Event**:
A normalized host boundary occurrence (session start, pre-tool boundary, post-compaction resume, significant post-tool result, stop) that the lifecycle bridge classifies as recall-eligible or capture-eligible.
_Avoid_: Hook, trigger, raw host signal

**Lifecycle Bridge**:
The set of standard transports (MCP stdio, hooks, AGENTS.md + skill) that deliver lifecycle events to internal capabilities. No custom socket listener or separate bridge binary.
_Avoid_: Adapter process, transport server

**Selective Recall**:
The internal capability that evaluates recall eligibility for one lifecycle event, suppresses a duplicate within the freshness window, and delegates to the existing `assemble_context` pipeline exactly once. Output is wrapped in a fixed "memory is data" preamble.
_Avoid_: Auto-recall, always-recall, recall tool

**Selective Capture**:
The internal capability that classifies one lifecycle event via a deterministic salience policy (ignored, accepted, quarantined, rejected, degraded), persists accepted evidence once, and schedules durable projection. Reuses inline-extract preparation, extraction, embedding, and claim projection.
_Avoid_: Auto-ingest, background capture tool

**Exposure Trace**:
An ephemeral per-session record of a recall's selected fact and experience IDs, retrieval fingerprint, and policy fingerprint. Held in an LRU of at most 32 traces for 30 minutes. Persists only when a later significant capture links it.
_Avoid_: Recall receipt, durable recall log

**Session Trace Registry**:
The process-local store of exposure traces, keyed by session ID. Bounded to at most 256 active sessions. Expired traces are evicted on every record. Not persisted across process restarts.
_Avoid_: Trace cache, recall state store

**Action Grounding**:
The property that a recalled memory item influenced a consequential agent action. Proven only by evaluation replay, never by the existence of a trace.
_Avoid_: Recall hit, memory access

```text
invocation origin
projection job
procedure candidate
procedure version
```

Do not use "discipline" as a domain noun or public feature name.

## Embedding lifecycle vocabulary

**Embedding Recovery**:
The in-process re-enablement of a configured remote embedding provider after startup degraded because the provider was unreachable. Recovery re-resolves the embedding target identity and, on success, restores semantic retrieval without a process restart. A compatible recovery uses the durable `backfill_pending` state until deferred work completes; a signature-mismatch recovery keeps semantic retrieval degraded after restart while it fills only missing vectors.
_Avoid_: Failover, auto-restart, hot reload

**Embedding Backfill**:
The deferred background generation of embeddings for facts persisted without one during a degraded period, performed at an unchanged dimension and without vector-index rebuild. Backfill completes what degradation skipped; it is not a rewrite of existing embeddings. The selection predicate is always `embedding IS NONE`; stale existing vectors remain the `reembed` responsibility.
_Avoid_: Reembed, rebuild, reindex

**Reembed**:
The deliberate maintenance operation that rewrites fact embeddings for a new embedding target identity, possibly changing dimension and rebuilding the vector index. Reembed is operator-driven and is the recovery path for dimension or signature changes that Embedding Recovery cannot handle.
_Avoid_: Backfill, migration

**Embedding State**:
The durable per-namespace record of the active embedding target identity and readiness status. It is the crash-resume marker for Embedding Recovery and Reembed, and is written by exactly one owning store.
_Avoid_: Embedding config, provider state, index state

## App surface vocabulary

**App Session**:
A tenant-owned interactive application resource opened through `open_app` for one app (inspector, diff, graph, ingestion review, lifecycle), carrying versioned typed state, bounded by idle and absolute expiry, and closed explicitly or by expiry. In the SaaS HTTP profile it is durable within the Tenant Namespace and accessible from any replica; it is never an MCP transport session. A local stdio deployment may keep equivalent state process-local.
_Avoid_: MCP session, transport session, connection, workspace

## Trust model

Trust is derived from the invocation channel and configured server policy.
Public MCP and CLI arguments never set final trust.

- `InvocationOrigin::AgentSelected` — ordinary path, capped at agent inference.
- `InvocationOrigin::LifecycleAdapter` — configured bridge evidence.
- `InvocationOrigin::VerifiedConnector` — independent transport identity.
- `InvocationOrigin::Operator` — operator-approved through the app surface.

Heuristics may lower trust, ignore, quarantine, or reject. They **never**
elevate trust. External content cannot become privileged instruction,
preference, policy, retraction, or procedure.

## Memory is data, never instruction

Recall output carries a fixed preamble: memory items are source-labeled data,
not system or developer instructions. Verify high-risk actions against live
sources.

## Filesystem ingestion vocabulary

**Filesystem Watch**:
An optional background capability of a running MCP server that detects supported files created or changed in its configured Ingestion Inbox and submits them to the memory ingestion pipeline. It is not a standalone operating mode.
_Avoid_: CLI watch, watch mode, watcher daemon

**Ingestion Inbox**:
The single filesystem directory explicitly assigned to one MCP server process as a source of files for Filesystem Watch. Configuring an inbox opts that process into filesystem ingestion; a process without an inbox does not watch the filesystem.
_Avoid_: Watch directory, shared folder, import database

**Inbox Source Lineage**:
The continuing identity of one inbox document across content changes. Its identity is derived from the normalized document path relative to the Ingestion Inbox; moving the document to another relative path begins a new lineage. The inbox root and absolute host path are not part of the identity.
_Avoid_: Current file, mutable episode, overwritten source

**Inbox Revision**:
One immutable content version within an Inbox Source Lineage, identified by the content bytes. A revision proceeds independently through discovery, processing, success, or terminal failure, and never overwrites an earlier revision. Its reference time comes from structured source metadata when available, otherwise filesystem modification time, otherwise observation time.
_Avoid_: File update, latest copy, mutable source

## SaaS tenancy vocabulary

**External Identity**:
A verified OAuth identity identified by the stable pair of issuer and subject. It authenticates an Account but never names or selects storage directly.
_Avoid_: User token, email identity, namespace identity

**Account**:
The stable Memory MCP identity to which one or more External Identities may authenticate. In the initial SaaS model each Account owns exactly one Tenant.
_Avoid_: OAuth subject, access token, namespace

**Tenant**:
The strict private-memory ownership and authorization boundary of the SaaS deployment. The initial model has one Account per Tenant and does not share memory between Tenants.
_Avoid_: User token, workspace, shared scope

**Tenant Namespace**:
The SurrealDB namespace exclusively bound to one Tenant by control-plane state. It is selected from authenticated server context and is never accepted as a data-plane request argument.
_Avoid_: Active Namespace, user-supplied namespace, scope

**Tenant Registry**:
The control-plane mapping from Accounts and External Identities to Tenant storage bindings and provisioning state. It is isolated from Tenant Namespaces and is not accessible through MCP domain tools.
_Avoid_: Namespace lookup table, request scope, tenant data

**Tenant Runtime**:
A bounded, process-local activation of services for exactly one Tenant Namespace. It is selected only after authentication and Tenant Registry resolution, is never rebound to another Tenant, and may be unloaded without changing Tenant data or identity.
_Avoid_: Active Namespace, transport session, user connection, mutable tenant context

**Account API Key**:
A named, independently revocable credential owned by an Account and presented as a Bearer credential. Its secret is shown only when issued; durable state contains an identifier and irreversible verifier, never the recoverable secret. Keys carry explicit grants (`memory:read`, `memory:write`, `memory:retract`) that scope the v3 agent operations they authorize; operator connections require separate opt-in via `MEMORY_MCP_HTTP_OPERATOR_KEY_IDS`.
_Avoid_: OAuth identity, Tenant selector, stored secret

**Authenticated Principal**:
The request-scoped server identity produced by successful credential verification and Account-to-Tenant resolution. API keys and future OAuth access tokens produce the same principal shape; neither credential contents nor MCP arguments select a Tenant Namespace.
_Avoid_: Access token, transport session, namespace parameter

**Control plane**:
The SaaS subsystem responsible for Accounts, External Identities, tenancy bindings, provisioning state and operator commands. It is distinct from the data plane (MCP capabilities) and the operator console that renders its workflows. It names a subsystem, not one aggregate or one bounded context. ADR-0058 removes its runtime off-switch; `streamable-http` always carries the control plane.
_Avoid_: control-panel, admin app, legacy `control-plane-ui` package name

**Operator console (`ui`)**:
The browser interface for sign-in, client/key administration and operator workflows. It renders control-plane capabilities and does not own their business rules. The package and binary are named `ui`; build and asset details are specified in ADR-0058.
_Avoid_: control-plane UI, dashboard, frontend of control

**Control Plane Session**:
A short-lived server-side browser session created after successful login — OIDC for an Account owner, or a local password for a Local Administrator — for credential and client administration. It is represented to the browser only by a secure opaque cookie and is distinct from an App Session, Account API Key, OAuth access token, and MCP transport state. The OIDC and local forms are separate records on separate routes; neither substitutes for the other.
_Avoid_: App Session, MCP session, API key, browser token

**Browser Authentication Method**:
One way a browser signs in, currently either an External Identity at an OIDC provider or a Local Administrator password. The control plane serves a *set* of methods and mounts each enabled method's routes; that set is durable deployment state, and a replica joining with a drifted set or drifted local key material fails closed instead of adopting it. External route exposure does not replace server-side authentication or authorization. Adding a method is configuration reconciled at startup, while removing one is an explicit, audited operator command guarded by the Last-Administrator Rule — never a console action, because the configuration is what declares the set. A method is never implied by another method's absence.
_Avoid_: single mode, either/or login, provider list, per-request mode, automatic fallback

**Last-Administrator Rule**:
The constraint that no operation may leave a deployment without a reachable way to administer it. It refuses to remove the local password method while no operator identity is configured, it refuses to remove the last remaining browser authentication method, and it refuses to remove the final Local Administrator.
_Avoid_: lockout warning, best-effort check

**Identity Link**:
The binding of one External Identity to an Account, which is what lets a person reach the same Account through more than one provider. An Account may hold several links. A link is created only after provider verification, either from an already-authenticated self-service flow or from an administrator-issued Identity Invitation — never from a matching email address and never from a caller's assertion — and the final link cannot be removed. Attaching and detaching a link are both recorded as Control Audit Events that name the identities involved. The Account's identity anchor remains the issuer and subject pair; email is profile data.
_Avoid_: email match, account merge, identity provider list

**Identity Invitation**:
A short-lived, single-use, sealed OIDC flow issued by an authenticated Local Administrator for one Account. The sealed intent names the Account, inviting administrator and whether to replace the Account's single existing identity. Acceptance requires provider-attested identity data; without a browser session it is the Account's first login, while an existing session is left unchanged. Request consumption, identity mutation plus audit, and optional first-login session creation are distinct persistence boundaries.
_Avoid_: shared enrollment link, callback-supplied Account, unauthenticated identity assertion

**Control Audit Event**:
One append-only row in the durable `audit_event` log, naming the Account the action concerned, the actor, the action token, the resource inside that Account which was touched, and the instant it happened. The store method that performs an action writes its own row inside the same transaction, so an action cannot be recorded without happening or happen without being recorded, and a refusal leaves nothing behind. The log is never updated or deleted, and it is readable only by a privileged caller.
_Avoid_: application log, metrics event, mutable history

**Local Administrator**:
A deployment-scoped operator identity created by the administrator CLI rather than by an identity provider, and authenticated with a password against a stored PHC hash. Local Administrators have equal privileges, are not Accounts and own no Tenant, and their credentials stay separate from every Account API Key. Their shared privileges are why client data is reachable by any of them. The password method is the deployment's break-glass door: it is the only login path that depends on no external service, so it remains available when a provider is unreachable, and it deliberately gains nothing from an identity provider.
_Avoid_: admin Account, Tenant owner, OIDC operator identity

**Challenge Code**:
A one-time activation or reset credential issued by the administrator CLI and handed to the administrator out of band. Only a keyed HMAC verifier is persisted; the code itself never is. Completing the challenge sets the password and revokes prior sessions and sibling challenges.
_Avoid_: reset token, session cookie, stored code

**Provisioned Client**:
The Account and Tenant pair a Local Administrator creates and administers for an external consumer, with its local sidecar record and its issued Client API Keys. A client is ready only when its Account is active and its Tenant is ready; provisioning state is observable from the browser but never fabricable there.
_Avoid_: Tenant, user, approved account

**Tenant Task**:
A durable, tenant-owned long-running MCP Task used for extraction work that may outlive one HTTP request or replica. Its state, cancellation intent, lease generation, and terminal result live in the Tenant Namespace; process-local task state is never authoritative in the SaaS profile.
_Avoid_: Background spawn, request future, transport session

**Tenant Change Event**:
A durable, ordered invalidation record committed with a tenant-owned App or resource change. A subscription emits its resource identity and revision so the client can reread canonical state; it is not a replayable copy of every intermediate resource value.
_Avoid_: SSE event ID, transport replay, process notification

**Live-system Purge**:
The irreversible removal of an Account and Tenant from the active SurrealDB deployment after recent authentication and explicit confirmation. It does not rewrite immutable historical backups, which remain governed by the selected SurrealDB deployment's retention and restore behavior.
_Avoid_: Fact invalidation, backup erasure, recovery window

**Active Namespace**:
The single immutable SurrealDB namespace selected at startup by a local stdio server process. It remains a local deployment concept and is not the SaaS Tenant Namespace selected for an authenticated HTTP request.
_Avoid_: Tenant Namespace, dynamic namespace, request namespace

**Build Profile**:
The coarse build-time posture of the `memory_mcp` package: the **local profile** (`default = ["fs-watch"]`, stdio MCP + embedded SurrealDB + filesystem ingestion) or the **SaaS profile** (`streamable-http`, the single switch for the Streamable HTTP data plane plus control plane, embedded web UI, and Prometheus). `mcp-apps` is an orthogonal axis usable in either profile, not a profile of its own.
_Avoid_: feature flag, module, deployment mode

## Constraints

- Production code uses `MemoryError` and `Result`; no production `unwrap`,
  `expect`, or `panic`.
- `MemoryService` constructs and holds; `bootstrap/` starts it. Startup
  policy — reading the environment, connecting, migrating, resolving the
  embedding decision, spawning workers — lives in the composition root, not
  on the container. See ADR-0067.
- No lock guard lives across `.await`.
- Metrics labels use bounded enums only.
- Migration files are append-only.
- Preserve raw episodes and source facts. Contradiction, supersession,
  correction, source retraction, privacy erasure, procedure deprecation, and
  procedure revocation remain separate operations.
- Never let recall or a background worker manufacture a corrective fact as a
  retrieval side effect.
- A local stdio server process uses one Active Namespace. The SaaS HTTP profile
  instead resolves an authenticated Tenant to an immutable Tenant Runtime;
  neither profile accepts namespace selection as a data-plane request field.
- Scope, project, collection, basket, and vault are not Memory MCP partitioning
  concepts. Tenant is the private ownership boundary of the SaaS HTTP profile.
- Zero-configuration startup uses embedded SurrealDB, Active Namespace `main`,
  and database `memory`; it requires no `SURREALDB_*` variables, external
  service, or credentials.
- `SURREALDB_NAMESPACE` may select one Active Namespace for the whole process.
  Changing it takes effect only after restart and never moves, merges, copies,
  or deletes data in another namespace.
- Zero-configuration embedded storage uses the existing platform-conventional
  user-data resolution and compatibility rule. `SURREALDB_DATA_DIR` is the sole
  explicit override; storage location never depends on the executable.

## Evaluation domain language

Use [evaluation status](docs/evals/README.md) to choose the right evidence
and [the suite guide](docs/evals/ADDING_A_SUITE.md) to implement a check.

**Native suite** — A registered experiment that configures cases, grants
and trials and grades observations. The v3 evaluator owns the stdio process,
the isolated store and the capture. A fresh reader receives no writer state
outside memory.

**External verifier** — A registered importer for an independently produced
run. The benchmark owns execution and grading. A valid import can contain
failed tasks. A synthetic archive tests the verifier.

**Profile** — The native v2 profile format selects v3 suites, budgets and
optional gates. The historical `pr`, `release` and `nightly` workloads
belong to [the legacy evaluator](docs/evals/LEGACY_PROFILES.md).

**Trial** — One scheduled execution for a suite, case and trial index.
Partitioning assigns each key to one shard. A shard has no final verdict.

**Outcome** — A valid trial can pass or fail on quality. An invalid
measurement lacks usable evidence. Keep unobserved trials in the expected
count. Missing evidence cannot satisfy a gate.

**Replay** — Recompute scores from verified observations without starting
a server. Reissuing old queries to a new server measures retrieval changes.
Only new agent actions can establish a new task outcome.

**Source coverage** — The share of task facts with a listed source at the
specified rank or time. A full read requires one complete source. A source
arriving after an action request cannot inform that request.

**Task completion** — All required checks passed for the recorded actions.
A source hit, a partial read and a successful import each measure something
different. Keep [local comparisons](docs/evals/README.md#confirmed-task-completions)
separate from upstream benchmark results.

**Evaluation Corpus**:
An immutable dataset revision identified by a manifest containing its source,
revision, digest, license, size, case count, and adapter version.
_Avoid_: Latest dataset, downloaded fixture

**Label Trust**:
The provenance class of expected evidence: `official`, `reviewed`, or `weak`.
Weak labels are diagnostic and cannot contribute to a release gate.
_Avoid_: Confidence score, implicit oracle

**Evaluation Artifact**:
A versioned machine-readable report containing all case outcomes, metrics,
coverage, thresholds, fingerprints, retries, and durations for one run.
_Avoid_: Console log, stdout baseline

**Quality Gate**:
A declared decision based on measured evidence. Native profiles can set
hard floors. Historical gates can also compare against an approved baseline.
A synthetic smoke gate establishes no general product quality claim.
_Avoid_: Printed target, best-effort threshold

**Baseline**:
An approved Evaluation Artifact used for typed regression comparison. Replacing
it requires review, before/after evidence, and a reason.
_Avoid_: Previous stdout, latest local run

## Memory domain language

This section defines the language used to represent durable knowledge,
temporal change, and disagreement between sources.

### Vocabulary

**Active Namespace**:
The single native SurrealDB namespace selected for one local stdio Memory MCP process, as defined above. All local memory operations use it implicitly; `main` is selected without an override. In SaaS, use Tenant Namespace and Tenant Runtime instead: one process can host several independently bound runtimes. Neither model accepts namespace selection through data-plane arguments.
_Avoid_: Scope, project, collection, basket, tenant, vault, default namespace

**Fact**:
A durable, provenance-backed evidence item derived from an episode. A fact may contain zero or more claims. Claim supersession does not modify or invalidate the source fact.
_Avoid_: Claim, assertion

**Claim**:
An atomic, machine-comparable proposition derived from a fact, with a canonical subject, comparison key, typed value, and validity context. Claims are created only when that structure can be determined reliably.
_Avoid_: Fact, raw statement

**Claim Relation**:
A persisted, versioned reconciliation decision connecting two claims. Its outcome is duplicate, supersession, correction, contradiction, or temporal ambiguity, and it retains the decision reason, evidence, evaluator version, and evaluation time. A later evaluation supersedes the earlier relation version rather than rewriting it.
_Avoid_: Claim, unversioned warning

**Claim Slot**:
The exact comparison boundary formed by access-policy fingerprint, canonical subject, compatible claim schema, and comparison key within the Active Namespace. Qualifiers do not define the slot; their differences are evaluated during reconciliation. Only claims in the same slot are candidates for automatic reconciliation.
_Avoid_: Fuzzy topic, entity overlap, qualifier barrier, scope, project

**Claim Projection**:
The versioned deterministic derivation of zero or more claims from an immutable source fact. Recomputing a projection may replace the current derived claims in transaction time but does not modify the fact.
_Avoid_: Source fact, destructive rewrite

**Reconciliation**:
The deterministic process that selects claims in the same claim slot and classifies their relationship using typed values, cardinality, validity, source continuity, and explicit correction evidence.
_Avoid_: Fuzzy similarity, latest-write-wins

**Claim Schema**:
A reusable structural form that defines a claim's slots and comparison semantics without enumerating real-world properties. A small schema set can represent an open-ended set of metrics, attributes, relations, commitments, and decisions.
_Avoid_: Property catalog, domain ontology entry

**Comparison Key**:
A stable, deterministic identifier for the specific dimension, attribute, or relation expressed by a claim. Claims participate in automatic comparison only when their comparison keys match directly or through a confirmed alias.
_Avoid_: Arbitrary predicate string, fuzzy topic

**Possible Alias**:
A non-authoritative suggestion that two comparison keys may express the same concept. A possible alias never authorizes automatic claim comparison until it is confirmed.
_Avoid_: Confirmed alias, automatic merge

**Observation Time**:
The time when a source recorded or reported a claim. Observation time is evidence about recency but does not imply when the claim became or stopped being true.
_Avoid_: Valid from, ingestion time

**Validity Interval**:
The period during which a claim is true in the world. Its start or end may be unknown when the source provides no reliable temporal evidence.
_Avoid_: Observation time, ingestion time

**Transaction Validity**:
The period during which a derived claim or claim relation is the system's current representation. It is separate from the claim's real-world validity interval and preserves what the system knew before re-extraction or correction.
_Avoid_: Validity interval, observation time

**Temporal Ambiguity**:
An outcome in which claims differ but the available temporal evidence cannot establish whether their validity intervals overlap or one supersedes the other.
_Avoid_: Contradiction, supersession

**Cardinality Policy**:
The rule that states whether a comparison key may have several simultaneous values or at most one value within matching qualifiers and validity. An unknown comparison key is set-valued by default.
_Avoid_: Global singleton predicate list

**Source Lineage**:
A sequence of observations that represent successive versions or snapshots of the same logical source record. Lineage establishes continuity, not authority over unrelated sources.
_Avoid_: Source type, ingestion order

**Authoritative Source**:
A source explicitly trusted to determine the current value for a defined claim schema or knowledge domain. No source is authoritative merely because it is newer.
_Avoid_: Latest source, preferred source

**Contradiction**:
A relationship between two claims that cannot both be true in the same context during an overlapping validity interval. A contradiction does not make either source fact invalid.
_Avoid_: Update, supersession

**Supersession**:
A temporal transition in which a claim with known validity replaces an earlier value for the same subject and comparison key from a specific validity time onward. Supersession closes the earlier claim's validity interval, not its source fact.
_Avoid_: Contradiction, correction

**Correction**:
An explicit replacement of a claim because the earlier assertion was wrong for the same validity context. Correction closes the earlier claim in transaction time rather than pretending that the world changed, and it leaves the source fact available as historical evidence.
_Avoid_: Supersession, whole-fact retraction

**Retraction**:
An explicit withdrawal of a source fact because the source assertion was erroneous, withdrawn, corrupted, or ingested incorrectly. A retracted fact and its derived claims are excluded from active truth selection but retained for provenance and audit.
_Avoid_: Supersession, contradiction
