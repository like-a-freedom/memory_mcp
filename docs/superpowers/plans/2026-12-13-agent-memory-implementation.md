# Agent Memory Implementation Plan

> For agentic workers use executing-plans task by task. Check boxes only against recorded evidence.

Execution status and evidence: [execution ledger](2026-12-13-agent-memory-execution-ledger.md).

**Goal** — provide capture, evidence recall and explicit withdrawal on both transports without losing production history, quality or tenant isolation.

**Architecture** — extend Memory and Knowledge in the existing modular monolith. One authorized operation serves each transport. Keep operator capabilities separately reachable. Use native SurrealDB tenant namespaces.

**Tech stack** — Rust 1.100.0 minimum, rolling stable, rmcp and SurrealDB. Evaluation tooling is deferred as described below.

**Spec** — [contract and examples](../specs/2026-12-13-agent-memory-interface-design.md), [sequence and promotion criteria](2026-12-13-agent-memory-interface.md), [research and counterexamples](../../evals/AGENT_MEMORY_RESEARCH_2026-12-13.md). Design baseline c67953d5. Checkmarks below track verified implementation. The execution ledger links each closure to its evidence. Comparative evaluation remains deferred.

## Evaluation scope change (2026-12-13)

The existing `eval-harness` is coupled to the old contracts. Its redesign and all
changes to that crate are outside this implementation scope and require a separate
future work package against the final contracts. Items 01–02 and the comparative
parts of 14 below describe deferred evaluation work, not prerequisites for starting
03–13 and the isolated migration rehearsal in 15. Do not adapt the old evaluator,
add compatibility scaffolding solely for it, or treat its existing results as
qualification of the new interface. Product-owned unit, integration, transport,
isolation and migration tests remain in scope and are required as each slice lands.

This scope change does not waive the quality or data-preservation gates. A release or
production cutover in 16 remains blocked until an independently suitable evaluation
is designed, executed and reviewed, all required evidence is available, and the
maintenance procedure succeeds. Existing deployed binaries and data remain intact.

## Global constraints

- The final candidate must contain no obsolete tool surface, transitional compatibility adapters,
  or unwired implementation. Remove old paths only after their required behavior and production
  data have a verified replacement. Historical data is not obsolete code and must be preserved.
- No generative model in the server. Optional embeddings, NER and non-generative decision providers
  must have a provider-off path. No inference can grant authority.
- Preserve immutable source text, separate assertions and assessments, bitemporal reads, original
  identities and withdrawals. No raw memory in diagnostics.
- One active namespace per local instance. HTTP uses authenticated registry bindings. No request
  partitions. Scope every durable key and background operation to the binding.
- Keep the eight-tool release build until qualification. Produce isolated candidate and control
  binaries from pinned revisions. No per-request mode or eleven-tool transitional catalog.
- Paths below use M = crates/memory-mcp, S = M/src, E = crates/eval-harness/src. New modules require
  registration in their parent. Respect repository approval boundaries before editing migrations,
  generated files or dependencies. Keep migration history append-only.
- Each scenario below is a separate cycle. Choose one observable assertion at its owning boundary,
  record the expected value from the spec or an independent fixture, run it and show the intended
  failure. Implement only that behavior, rerun it and affected regressions, then review duplication
  while green. Commit a coherent passing slice. Do not write a suite of future failures or empty
  ports first. A build failure alone is insufficient. For behavior already present, preserve the
  passing characterization and demonstrate sensitivity with a controlled negative case.
  Documentation, measurement and deployment steps use evidence checks instead of artificial red
  tests.

## Ownership and change boundaries

Follow [ADR-0058](../../adr/0058-bounded-contexts-modular-monolith.md) and the [dependency allowlist](../specs/2026-09-23-ddd-modular-monolith.md#directed-dependencies). File lists identify
places to inspect. Edit only those required by the current behavior.

| Owner | Single rule or operation | Boundary to test |
|---|---|---|
| Identity and Tenancy | Credential verification and account eligibility, then tenant readiness and binding respectively | Revoke credential or suspend tenant during a session |
| Provisioning | Key administration, task and app workflows through published owner APIs | Issuance, fenced claim, cancellation, app lifecycle |
| Memory | Observation admission, source lifetime, ordered receipts, recall orchestration and disclosure | Context API with controlled storage, clock, identity and queue behavior |
| Knowledge | Alias, assertion, revision, reconciliation, lineage and support rules | Published Knowledge API with fixed evidence and times |
| Embedding | Model/version compatibility and optional vector processing | Same retrieval scenario with provider present, absent and failing |
| Operations | Upgrade coordination through maintenance ports | Rehearsal and interrupted recovery on isolated stores |
| Bootstrap and adapters | Wire validation, trusted principal, binding and injected owner ports | Real protocols, persistent stores and process recovery |

Memory may consume Knowledge and Embedding APIs. Knowledge never calls Memory. Operations reaches
business contexts through Identity, Tenancy and Provisioning. Keep cross-owner persistence
integration at the existing composition boundary. No domain imports of transport DTOs, SQL clients,
service containers or task schedulers. Derive wire schemas once and share decoding and response
budgeting across CLI and MCP. A single operation descriptor supplies discovery, dispatch and
required grants. Every invocation still checks the current actor and target. Compare controlled and
real adapters against the same observable laws for commit, conflict, unavailable target and replay.
Add a narrow port only at an actual substitution point. Keep pure rules as functions and reuse
existing stores and job mechanics first.

### Acceptance for each implementation review

Apply the [project design criteria](../specs/2026-09-23-ddd-modular-monolith.md#dry-solid-kiss-and-yagni-acceptance) to the
changed behavior before closing a task.

- **TDD** — record one named case, failing observation, passing command and adjacent regressions.
  Real persistence and network behavior belong in integration targets. A documentation count never
  qualifies as behavior.
- **DDD, SRP and DRY** — identify the owner of the invariant, its transaction boundary and the one
  canonical writer. Show that CLI, MCP, background and app paths reach it. Preserve the existing
  temporal close implementation.
- **OCP, ISP and DIP** — use existing provider extension points and inject only needed capabilities.
  Reject a shared service bag, universal store, unused abstraction or a transport deciding a domain
  outcome.
- **LSP** — run the same contract cases for all applicable adapters. A controlled writer must model
  atomic abort, ordering and refusal exactly. A process-local continuation can expire on restart,
  while durable source commitments must survive it.
- **KISS** — require a demonstrated scenario for each new abstraction, durable table, queue or
  public argument. Prefer a pure rule and the existing runtime when both satisfy the case. Retire
  temporary comparison wiring from the release artifact.

### Regression ownership

| Behavior | First proof | Later verification |
|---|---|---|
| Observation admission, atomic storage, keyed retry | 03–05 | 11 task restart, 13 hooks, 15 restore |
| Traceable interpretation, authority and attribution | 05, 08 | 12 actor changes, 14 agent decisions |
| Scoped aliases and selective withdrawal | 06–07 | 09 replay, 10 paging, 15 rebuilt projections |
| Temporal coverage, citations, procedure safety | 09, 08, 10 | 11 both transports, 13 CLI, 14 abstention |
| Authenticated discovery and separate grants | 12 policy | 11 dispatch, 12 isolation, 13 operator access |
| Data preservation and operational recovery | 04 migration fixtures | 15 rehearsal, 16 verified switch |
| Comparison validity and optional enhancements | 01–02 controls | 14 frozen comparisons |

## Review focus

1. Lost acknowledgement after one committed batch item (05).
2. Same alias and retry key in different tenants (06, 12).
3. Re-extraction resurrecting a withdrawn sentence in a mixed source (07).
4. Page continuation during a change in permissions (10).
5. Successful migration into an empty or swapped namespace (15).

## Execution map

Numbers identify work packages. Execute the in-scope slices 03 → 04 → 05 → 06 → 07 → 09 → 08 →
10 → 12 (policy) → 11 (dispatch) → 12 (transport matrix) → 13 → 15 (build and rehearse).
Tasks 01–02 and comparative qualification in 14 are deferred as described above. Task 16 remains
blocked on their eventual replacement and its evidence. Start migration fixtures in 04. Test only in
isolated environments through 15. No candidate endpoint is reachable before its policy is wired.

Run the matching command from the root for each cycle. Set TEST to the integration file stem, CASE
to a specific test and FILTER to the owning module or case. Confirm at least one intended case ran.
Keep name filters for regressions as well. Run only cases affected by the slice. Broader release checks remain in 16.

```sh
cargo gc test -p memory_mcp --locked --lib "$FILTER"
cargo gc test -p memory_mcp --locked --features fs-watch,mcp-apps,streamable-http,test-fixtures --test "$TEST" "$CASE"
```

For feature-specific units use the matching feature set. Keep controlled unit cases in the owning
module. Run default stdio and production HTTP composition separately without test fixtures. Never
widen visibility for a test. Use controlled barriers and bounded waits for races. Avoid assertions
on document contents or private helpers. Use real stores, processes and clock boundaries in
integration targets. For every run retain revision, feature set, profile, fixture hashes and outcome
outside the source tree. No production configuration in fixtures.

The activation rule is per artifact. Old release guidance, binaries and
assertions stay paired. Candidate guidance and replacement assertions live
with the candidate build. Packaging must never mix the two.

### 00. Reconcile documentation and pin the incumbent

- [x] Inventory with `git ls-files '*.md'` plus new documents. Record disposition by path or
  exhaustive path group in a disposition ledger below. Reconcile README, CONTEXT, GLOSSARY, AGENTS,
  hooks, skills, docs/{adr,compatibility,operations,performance,testing,superpowers,evals}, crate
  docs, release examples, work and evals. Preserve vendor, measurements, old plans and changelogs as
  historical material. Check references from CI, packaging and embedded help.
- [x] Resolve the eight-name freeze against ADR-0016 and 0087, namespace wording against 0038/0053,
  temporal and citation guarantees against 0083/0084, trust against 0075. Record superseded clauses
  with activation version. Keep the deployed documentation bundle paired with the old release
  through 16. Require zero unclassified paths and no live example advertising an unavailable tool.
- [x] Archive reproducible incumbent build instructions, assets and fingerprints. Pin both transport
  builds, debug versus release, dependency lock, model versions and corpus hashes. Confirm the
  lifecycle surface test and stdio_source_authority pass before changing handlers.

#### Initial disposition ledger

The baseline contains 494 tracked Markdown files at c67953d5 (502 at 6fee1ec8 plus
`AGENT_MEMORY_INCUMBENT_2026-12-13.md` = 503). This ledger assigns owners and actions with zero
unclassified paths. Content reconciliation continues per owning task until checked against delivered behavior.

| Exhaustive path group | Count | Disposition |
|---|---:|---|
| Root README, CONTEXT, AGENTS, GLOSSARY | 4 | 00 separates deployed `v2.1.5` and target `v3.0.0`, 13 and 16 switch examples and policy |
| CHANGELOG | 1 | Preserve prior releases, append breaking-change notes in 16 |
| docs/adr | 85 | 00 record `v3.0.0` activation links in 0016/0038/0053/0075/0083/0084 and add 0085–0088, 04 document persistence, preserve historical rationale |
| docs/superpowers | 55 | 00 link active predecessors and add target spec + plans, retain previous plans as dated evidence |
| docs/compatibility | 2 | 09 temporal replay and 12 namespace contract |
| docs/operations | 13 | 11–16 update protocol, credentials, limits, logging, upgrade and restore |
| docs/evals, docs/performance, docs/testing | 44 | Keep historical evidence, add `AGENT_MEMORY_RESEARCH_2026-12-13.md` and `AGENT_MEMORY_INCUMBENT_2026-12-13.md`, update live indices and commands under 01 and 14 |
| crates fixtures, vendor, work | 6 | Preserve test inputs, third-party material and dated analyses |
| evals | 278 | Preserve pinned corpora and historical results, version new instructions and profiles in 01–02 |
| hooks, skills, observability | 14 | 13 refresh shipped guidance, 14 verify dashboards and events |

New ADRs 0085–0088, the review, target spec, incumbent archive and both plans belong to the
target set (503 total `.md` files). Repeat the inventory against release HEAD to include additions.

### 01. Establish the observable baseline

- [ ] Run `python3 scripts/test_measure_memory_catalog.py` and `python3 scripts/measure_memory_catalog.py target/debug/memory_mcp`. Compare the
  [diagnostic](../../evals/AGENT_MEMORY_CATALOG_2026-12-13.json) only for the same binary hash.
  Capture authenticated HTTP and modern protocol catalogs separately with the existing transport
  fixtures. Count actual model input tokens using the evaluated host. Catalog bytes alone cannot
  measure context cost.
- [ ] In E/paired_agent/{managed,public_trace,tool_results,independent}.rs add negative controls for
  successful RPC with missing evidence, accepted but unfinished work, correct alternate evidence and
  unauthorized transient reads. Run paired tests. Preserve both inline extract and episode-based
  workflows. Do not have the adapter supply missing steps.
- [ ] Add evals/paired/agent-interface-v1/ with development histories, oracle, provider profiles and
  plan. Separate hidden holdout from repository examples. Include current reads without a cutoff,
  update, conflict, bilingual aliases, historical correction, justified abstention, interrupted
  batches, procedures, unsupported inference and contaminated sources. Bind each to acceptable
  source sets, prohibited effects, time bounds and independent state probes. Derive cases from the
  [walkthrough](../../evals/AGENT_MEMORY_RESEARCH_2026-12-13.md#contract-walkthrough).
- [ ] Run incumbent pilot on synthetic isolated stores. Record task success, sufficient evidence,
  citation precision, abstention, repeat reliability, failures, retries, calls, tokens, p50/p95
  latency, time to searchability, cost and schema size. Freeze resource ceilings and capture
  conditions before holdout. Missing live-provider evidence remains pending.

### 02. Make the comparison capable of failing

- [ ] In E/{cli,paired,paired_power,paired_reliability,gate}.rs and E/paired_agent.rs verify a
  fabricated equal pair, missing trial, single critical failure and deliberately improved pair. A
  missing run is invalid, an unresolved interval inconclusive, a critical failure blocking. A
  genuinely improved complete pair must be capable of passing.
- [ ] Pin A deployed, B original catalog on the candidate engine, C three tools on that same engine.
  Use separate A/C and B/C plans with matching history IDs and independently reset stores. Preserve
  the actual legacy guarantees in A. In B retain legacy wire shapes and adapt shared operations
  internally. Keep new capabilities outside shared denominators. If equivalence of B and C backends
  cannot be demonstrated, withhold causal attribution.
- [ ] Use `cargo gc run -p eval-harness --locked --bin memory-eval -- --help` and each subcommand's
  help. Reuse hash-agent-managed-tasks, export-paired-inputs, score-paired-observations,
  compare-agent-managed, summarize-paired-reliability and qualify-agent-workflow. Extend typed
  artifacts for arm identity, transport, evidence sets and interaction costs. Preserve legacy
  artifact readers. Record fixed replay separately from genuine agent-managed histories.
- [ ] Implement the [decision rule](2026-12-13-agent-memory-interface.md#decision-rule-before-the-sealed-run). Use one
  independent history as the cluster. For bounded history-level paired differences in [-1,1], a
  conservative fallback lower bound is mean minus sqrt(2 ln(K/0.05)/n) for K frozen one-sided
  comparisons and n independent histories per comparison. Normalize bounded repair-turn gains by the
  fixed turn budget. Require independent sampling for population claims. Keep curated scenarios as
  exact regression tests. Simulate power for the joint gate from disjoint pilot clusters. Existing
  plan-paired-power addresses binary pairs only. Do not count repetitions as additional histories.
  Freeze K, exclusions and independent sampling assumptions before seeing holdout results. Report
  fixed-suite pass rates separately. If no gain is plausible on an already perfect stratum, flag the
  infeasible population claim at pilot time. Never use a zero-width bootstrap interval on ties as
  evidence of equivalence.
- [ ] Stop before the sealed run if no feasible sample exists. Zero margin with genuinely equal
  performance is unlikely to clear a positive-precision bound. Record infeasibility and retain A.
  Never relax the margin after inspecting results.

### 03. Start with one admitted observation

- [x] At the Memory API test admission of a single content-only observation with a controlled
  writer. Whitespace-only content is rejected without a write. Valid input preserves the exact
  original bytes and returns the assigned source ID at index zero. Start with the existing ingestion
  seam and add the minimum needed for the receipt.
- [x] Grow remember in S/memory/api.rs with validated observation types. Add recall first for the
  immediate source read in 05, then extend it in 06 and 08–10. Add retract in 07. Each takes
  authenticated context, a typed command and its own narrow dependencies, returning a typed result
  or MemoryError. Keep DTOs in S/tools/params.rs. Use S/memory/capabilities/deps.rs and
  S/service/capability_deps.rs only for required composition.
- [x] As each operation lands, exercise its [wire examples](../specs/2026-12-13-agent-memory-interface-design.md#wire-examples) through
  M/tests/agent_contract.rs at the public adapter boundary in 11. Include unknown fields, empty
  arrays, invalid dates, unsupported origins, malformed identity, selector conflicts and mixed
  outcomes. Keep semantic validation per item after envelope acceptance. Compare schema acceptance
  with actual decoding. Document constraints checked only at runtime.
- [ ] Derive limits for item count, bytes, IDs, nesting, quotes, pages, task admission and token
  lifetime from 01 and transport ceilings. Freeze values before 11. At each owning boundary test
  limit−1, limit and limit+1 including escaped Unicode. Bound the largest possible receipt before
  admission so an acknowledged batch can always return all positions.


**Initial admission slice.** The Memory API now validates a single nonblank observation,
forwards its original text to an injected writer and returns its assigned source identity
at index zero. A writer error is not acknowledged. The writer
now has a durable adapter through the existing ingestion service and episode transaction, with
server-generated independent internal and public identifiers. Isolated integration tests show that
a returned identity resolves to the original text and that equal independent observations remain
distinct. The original controlled `observation_admission_tests` passed three cases. **03.2 follow-up.** The candidate now uses the typed batch, recall selection
and withdrawal operations through the same memory capabilities. The transport derives
the actor and visibility from its startup or authenticated request binding. The common
input contracts live in tools/params.rs. Candidate wire evidence and outstanding cases
are recorded in the [execution ledger](2026-12-13-agent-memory-execution-ledger.md).
03.3 verified by agent_contract and independent JSON Schema probes. 03.4 remains open for boundary cases and measured limits.

### 04. Prove persistence and identity before accepting writes

**Initial storage inspection.** See the proposed [storage decision](../../adr/0089-agent-observation-storage.md). `episode` requires `source_type`, `source_id`, `content`,
`t_ref` and `t_ingested`. Its legacy source index is not unique, and the current ingestion
path derives an episode ID from source type, source ID and `t_ref`. Migration 056 adds an
optional `known_revision` and a database-local revision ledger. `EpisodeStoreClient::create`
uses the revision transaction; HTTP also has a transaction with an outbox event. These
mechanisms do not by themselves establish opaque public identities, batch retry, source/job
atomicity or unknown observation-time semantics. Do not equate transaction time with an
unknown observation time. Resolve these invariants and test them on isolated stores before
wiring `remember` to either transport. Existing `knowledge_revisions` integration tests
cover ordered concurrent commits and rejection without clock advancement; they do not prove
the new admission contract. The full `knowledge_revisions` integration target passed 12 tests
on the existing schema, including the SurrealKV restart and concurrent-writer cases.
A first storage slice now commits an episode, its public identity mapping and revision in
one transaction, with the HTTP outbox event in the same commit. Isolated tests cover conflicting
IDs, concurrent sources, namespace isolation, schema index readiness, indexed lookup, HTTP
replay and a pre-upgrade fixture with an unknown revision. This is not yet a complete
`remember`: production reconciliation, authorization, crash recovery and transport wiring remain
open; the internal admission slice now generates IDs and stores unknown observation time.
Migration 058 creates an empty mapping for existing stores. The offline mapping pass
now attaches IDs on isolated copies. Release still requires stage 15 reconciliation.
See the [execution ledger](2026-12-13-agent-memory-execution-ledger.md) for the item 2
continuity boundary and item 3 atomicity and control migration evidence.
Migration 059 now permits a missing observation time and retains existing timestamps in
the upgrade fixture. Episode parsing preserves the unknown value and bounded legacy windows
do not report it as a match. Legacy extraction currently refuses it before writing derived
data. The new interface must not be exposed until current retrieval, enrichment, temporal
filtering and uncertainty reporting handle unknown times end to end.
The namespace-bound storage adapter now resolves a public source ID to its episode,
including an undated source, and reports a broken mapping as an integrity error. This
internal read is not an authorized `recall`: policy checks, non-disclosing outcomes,
withdrawal, temporal boundaries and lexical retrieval remain to be wired and tested.
An internal addressed-read use case now calls a supplied visibility decision and makes
missing and restricted sources indistinguishable. Its tag-policy adapter requires an
explicit trusted allowed-tag set, rather than treating omitted metadata as authorization.
It has no transport binding yet; durable withdrawal, operation grants and race-safe
authorization must be implemented before it is exposed.

- [x] Add M/tests/agent_storage.rs with concurrent creates and legacy unknown revision. Extend the
  target in 05 with an injected abort between source and job, duplicate key and distinct same-text
  observations. Inspect M/migrations/055*, 056*, 057*, S/storage/migrations.rs,
  S/knowledge/{claims,revisions}.rs and S/memory/episode_store.rs. Record existing fields and
  missing invariants in a storage ADR before authoring the next approved tenant migration.
- [x] Reuse episode as immutable source and existing knowledge revision order. Map opaque public IDs
  to durable source or assertion identities. Preserve projection lineage across rebuilt claims. Use
  unique public ID and unique (kind, stable identity) within a binding. Never expose record keys.
  Keep versioned mapping for old IDs.
- [x] For each following slice persist only the missing state it demonstrates. In 04 implement the
  first source commit and atomicity proof using an abort before the durable event or receipt. Defer
  key, job and reference failures to 05, alias failures to 06 and withdrawal failures to 07. Design
  the control migration here and exercise its credential backfill with 12. For keyed requests
  require a request record unique by binding, authenticated owner, operation and retry key with
  payload digest, ordered item outcomes unique by request and index, source metadata and
  dependencies indexed both ways, scoped alias assertions, durable withdrawal by stable target and
  covering revision, and recoverable enrichment work unique by source and processing version. Keep
  provenance separate from trust. Reuse existing jobs only if atomic enqueue and restart are proven.
- [x] Extend the existing S/memory/episode_store.rs create and HTTP-only create_with_event paths
  around the same prepared episode mutation. Keep the revision in both and the durable HTTP outbox
  event in the HTTP commit only. Test default stdio without an outbox and HTTP event publication
  after commit, never after abort. In 11 verify subscription invalidation through the real
  transport. Replay must not emit another creation event. S/platform/persistence/transactions.rs
  supplies retry mechanics only. Keep the existing Knowledge-owned revision builder in
  S/knowledge/revisions.rs. Compose owner-prepared mutations under one narrow atomic write operation
  when an item involves both contexts. No second episode writer or separately committed
  alias/correction. Prove abort leaves no source, event, revision, job or success receipt. Retry
  only after resolving ambiguous commit via stable identity. Verify catalog registration and
  checksums for embedded and HTTP tenant migrations separately. In 12 add a separate append-only
  control migration for API-key grants per
  [ADR-0087](../../adr/0087-minimal-agent-memory-interface.md#credential-upgrade). Persist the grant
  set on the control registry key, never in tenant data. Backfill eligible legacy keys from a
  verified old schema only. Preserve revocation, expiry, ownership, verifier and key ID. Test
  pre-upgrade, interrupted backfill, missing grants in the new schema, duplicate replay and no-op
  rerun. Keep this control upgrade independent of the optional tenant conversion. Rehearse on
  pre-change fixtures now. The registry migration runner executes migration SQL and marks its
  ledger complete in separate operations: a retry must not infer that every missing grant belongs
  to a legacy key after the backfill has committed. Design an atomic, durable backfill marker and
  prevent new issuance until the verified transition completes. SurrealDB's
  [field documentation](https://surrealdb.com/docs/reference/query-language/statements/define/field)
  states that `DEFAULT` does not backfill existing records and that adding a required field to a
  populated SCHEMAFULL table at compatibility level 4 requires an explicit migration. Verify the
  selected syntax against the project's pinned engine in real-store integration tests.

### 05. Commit observations and recover safely

- [x] M/tests/agent_remember.rs — kill after item 0 commits, replay in a new session, change one
  byte under the same key, retry concurrently, omit key, force quota denial, crash enrichment.
  Verify one charge per accepted operation under the chosen quota policy. The existing ingestion
  port already charges.
- [x] In S/memory/{api,ingestion}.rs and new S/memory/capabilities/remember.rs reserve keyed
  envelope once. Bind the canonical parsed payload digest to ordered items and the wire version.
  Keep keys isolated by binding and stable authenticated owner. No-key requests always get fresh
  operation identities. Reject changed digest. Never reinterpret an expired receipt as a fresh
  retry. Keep replay identity durable independently of worker retention. Reauthorize before
  revealing stored outcomes. Verify task and synchronous submission under the same key converge.
  Commit each item through the 04 transaction with its lexical representation, references,
  recoverable work and receipt. Persist terminal item rejections. Fence concurrent owners and resume
  unfinished positions. Transient failures leave resumable work. Return stored only after commit.
  Never deduplicate independent equal text by content hash.
- [x] Exercise the [item rules](../specs/2026-12-13-agent-memory-interface-design.md#remember) with
  a source saying “planned”, an interpretation claiming “deployed”, a contradicted value, an
  invented dependency and one unavailable reference. Repeat with all providers off. Verify source
  preservation, no inferred authority and no partial writes on reference failure.
- [x] First deliver minimal authorized ID and lexical reads in S/memory/api.rs and
  S/memory/retrieval/lexical.rs, then extend S/memory/capabilities/extract.rs and
  S/memory/lifecycle_workers.rs for idempotent restart and bounded retries. Prove addressed and
  lexical reads from a second session with extraction paused, failed and complete. Recheck
  visibility before publishing delayed output. Track pending, failed and complete separately from
  source durability.

### 06. Resolve identities without forced merges

- [x] M/tests/agent_identity.rs — reproduce embedded_resolve_alias and equivalent_alias_reads
  through remember and recall with zero extracted facts. Observer 47 finds Mara's solar observation,
  never Nora's battery attribute. Repeat lowercase, same alias across projects and competing
  assertions. Add withdrawn bindings in 07 and the live two-tenant case in 12.
- [x] Extend S/memory/episode_store.rs (source attribution belongs to the episode, not a global entity merge, per ADR-0089) and
  S/memory/retrieval/alias_expansion.rs. Persist attributed bindings with the observation, index
  normalized lookup keys, retain original spellings and cite the binding. Resolve only authorized
  applicable candidates. Ambiguous names cannot transfer attributes. Manual merges remain separately
  authorized.

### 07. Separate correction, supersession and withdrawal

- [x] M/tests/agent_retract.rs — correct a false value, schedule a later change, retract one budget
  claim, retract a whole source, replay overlapping IDs, withdraw during extraction and rebuild.
  Verify location survives, an independent witness remains valid and original reasons survive
  retries.
- [x] In S/knowledge/{api,claims,close_store,revisions}.rs and new S/memory/capabilities/retract.rs
  validate authority and target applicability. Ordinary correction must not grant withdrawal,
  arbitrary historical rewrite or cross-source suppression. Reject unauthorized or ambiguous
  targeted corrections without a partial mutation. Apply
  [ADR-0015](../../adr/0015-distinguish-correction-from-supersession.md) through Knowledge. Require
  explicit corrective evidence plus verified continuity or scoped authority for the same slot and
  time. Close the prior knowledge projection for a correction and the prior real-world interval for
  succession. Assert the answers before and after each boundary. Unresolved ordinary evidence stays
  contested.
- [x] Serialize withdrawal with projection publication. Commit target, reason, revision and durable
  suppression together. Mark affected derivations ineligible until rechecked. Never require an
  unbounded dependency traversal inside a transaction. Test concurrent retractions, replay with a
  different reason, a foreign ID alongside valid targets and interrupted batches. Consult durable
  suppression before every active rendering, including raw excerpts, caches, UI and hooks. Withhold
  ambiguous rematches and unsafe spans. Preserve authorized historical audit. Existing fact-wide
  invalidation cannot implement selective retraction.

### 08. Produce evidence and support under current rights

- [x] M/tests/agent_evidence.rs — run the spec support table, circular summaries, 20 copies,
  independent identical probes, hidden versus absent witness, revoked base and procedures with
  opposite outcomes. Require equal observable responses for hidden and absent evidence after
  normalizing independent random handles.
- [x] Apply the [adequacy and independence rules](../specs/2026-12-13-agent-memory-interface-design.md#support-at-read-time) through
  S/knowledge/api.rs. Test unknown acquisition history, shared upstream measurements, verified
  preferences, incompatible units and plan versus actual deployment. In S/knowledge/support.rs group
  applicable evidence by verified ancestry after access, time and withdrawal checks. Unknown
  ancestry never raises support. Evaluate disputed before corroborated, supported and unverified.
  Keep evidence for both sides. Bound dependency traversal, disclose safe incompleteness, never
  upgrade trust from a declaration.
- [x] Integrate S/memory/{explanation,procedure_store}.rs and
  S/memory/retrieval/{pipeline,views,budget}.rs. Rank authorized primary evidence, preserve quotes,
  references, failures and material conflicts at every detail level. Keep labels disabled until 14.
  Separate raw observations and agent interpretation. No execution from recalled text.

### 09. Implement temporal recall

- [x] M/tests/agent_recall.rs — November event, December observation, January recording, February
  effect. Test tied commit clocks, offset conversion, exact exclusive edge, partial dates, current
  default, explicit historical audit and agent time override. Exercise ID and query paths. Include
  one source with separate March and July effective dates and a hint for only one claim. Verify
  unrelated history is unchanged. For an ambiguous hint assert warning and no propagated date.
  Include known_at alone, valid_at alone, times before the first revision and legacy records with
  unknown provenance.
- [x] Extend S/memory/api.rs, S/memory/retrieval/{temporal,filtering,lexical,pipeline}.rs and
  S/memory/episode_context_store.rs. Resolve valid and knowledge limits once per read, bound by
  committed revision. Use half-open windows and deterministic axis inference only. Return effective
  inferred filters. Ambiguity leaves the range unapplied with partial coverage. Include eligible raw
  sources with no claims. Apply the same restrictions to alias expansion and graph neighbors. Follow
  [ADR-0083](../../adr/0083-revision-bounded-temporal-context.md). Insert a future alias, conflict
  and high-frequency distractors. Require identical authorized strict-history ordering and support
  after insertion. Omit mutable or unversioned paths with partial coverage. Keep later standing
  separate from the strict result.

### 10. Bound continuation and replay

- [x] M/tests/agent_pages.rs — walk long Unicode text with concurrent inserts and delayed
  enrichment. Reconstruct authorized content exactly once. Change rights or retract during paging,
  expire a handle, evict a tenant and swap caller. Check safe errors, no page on invalidation and no
  hidden counts.
- [x] Prefer existing session and cache machinery. Add S/memory/continuation.rs only for the handle
  policy. Store bounded ordered references, offsets and pinned revisions under opaque unpredictable
  handles. Bind both handle types to actor and storage binding generation. Only a cursor also pins
  the original selection and detail. Reauthorize each page. Cap retained state per principal and
  tenant, with expiry and explicit invalidation on eviction. Snapshot refinement reuses cutoffs.
  Cursor replay reuses stable order. For HTTP use tenant-bound storage for shared handle state only
  when deterministic reconstruction from pinned versions cannot meet the contract. For stdio use
  bounded process-local state. Exercise cross-replica continuation and expiry. No materialized raw
  source in tokens.
- [x] Exercise S/memory/context_cache.rs and S/mcp/response.rs for stale reads, final serialized
  limits, omissions and continuation. A current handle cannot become historical authorization. Pin
  immutable source versions and evidence membership for paging. Stable offsets must refer to the
  same permitted text. Test conflicting selector combinations, snapshot refinement versus
  continuation, byte expansion by escaping and an item that would otherwise yield endless empty
  pages. Refuse unusable handles uniformly.

### 11. Expose candidate MCP and settle asynchronous work

- [x] M/tests/agent_wire.rs — initialize and list in both protocol paths and both transports. Assert
  exactly remember, recall and retract in candidate, legacy eight in A/B. Test malformed arguments,
  response schemas, text fallback, guidance, no mandatory polling and interrupted task replay. Check
  advertised and actual error code, field and retryability for invalid envelope, per-item refusal,
  retry-key conflict, unavailable target and unusable handles. Include full protocol framing when
  measuring transport size. Apply the citation budget to serialized tool payloads before transport
  framing per ADR-0084.
- [x] In S/mcp/{handlers,params,parsers,response,resources,skills}.rs,
  S/mcp/handlers/request_execution.rs and S/tools add thin adapters. Select catalog at composition
  time in evaluation builds. Bind recall to read-only behavior. Ensure generic discovery, resource
  subscriptions and tool descriptions cannot expose legacy names in C.
- [x] Separate durable internal enrichment from MCP Tasks. Keep bounded remember synchronous through
  source commit. For negotiated task execution apply existing task admission to remember in
  S/http/tasks/{state,worker,scheduler}.rs and local task dispatch. In
  S/bootstrap/integration/durable_tasks.rs replace extract-only enqueue and filtering with explicit
  kind dispatch. Add TASK_KIND_REMEMBER, keep missing kind mapped to extract per
  045_tenant_task_kind.surql and keep operator reembed private. Update worker fingerprint and
  terminal retention queries, scheduler dispatch and artifact recovery. Preserve the durable task
  lease generation check inside each item commit. Derive recovery state from the ordered item
  ledger. A single extract artifact cannot prove a whole batch committed. Verify stale workers
  cannot publish after another worker claims a task. Use a server-generated operation ID for retries
  within a single task even without a client key. Never reuse the extract content fingerprint to
  coalesce two independent unkeyed submissions. Reuse the same keyed operation and receipts. Check
  full envelope bytes before acceptance. Reject unsupported oversize requests before writes.
  Cancellation fences unstarted items. Retain committed receipts and disclose unfinished positions
  to the authorized caller. Recheck grants before each mutation and result read. Keep internal
  enrichment of already accepted sources independent of client task cancellation. Test owner checks,
  disconnect, retries, terminal result and restart. Rehearse draining legacy extract tasks with the
  old worker on fixtures. Keep existing task results available under their retention and access
  rules.

### 12. Enforce rights and namespace binding

**Isolated verification:** OIDC scope routing recognizes the candidate `recall`, `remember` and
`retract` names, protected-resource metadata advertises the same scope constants, and OAuth
rejects unknown operations. Initialization and tool listing accept any explicitly granted memory
scope without granting read access. API-key grants are now persisted, read afresh on cache hits,
and checked by HTTP middleware. The control migration backfills eligible legacy keys with read and
write only and uses a transactional marker to prevent replay from granting later malformed keys.
Long-lived API-key principals also retain a redacted verifier binding, so a credential rotation
invalidates an existing principal even when its grants do not change. Both HTTP key-issuance
paths now update a shared per-account authority record in their issuance transaction. A real
embedded SurrealDB test confirms that a stale transaction modifying the same record conflicts;
a different account remains independent. Migration 063 and agent_authority now verify explicit
withdrawal policy, transactional revocation, downgrade conflicts and competing key issuance.
The issuing transaction rechecks the current tenant plan and account state.
Existing `invalidate` and app decay/archive actions require retract. OIDC account requests can select read and/or write. Omission
preserves the read/write default. Candidate withdrawal requires a recent owner session
and explicit account policy. Candidate remember task reauthorization, cancellation recovery and retention are
verified in isolated tests. The 12.1 credential matrix passed. Action-path checks passed in 12.6.

- [x] M/tests/agent_authority.rs — matrix of read, write, retract and combinations for OIDC, each
  other supported credential and local policy. Test discovery and initialization separately from
  tool execution. Attempt direct call, task submission/result/cancel, alias injection, foreign
  references and retry after revocation. Include HTTP runtime eviction and identical IDs in distinct
  namespaces.
- [x] Fix S/http/middleware/auth.rs and S/http/oauth.rs together. Existing OIDC routing defaults
  other tools to write. Explicitly map recall, remember and retract to memory:read, memory:write and
  memory:retract respectively. Derive discovery metadata and denial challenges from the same
  operation mapping. Reject unknown operations. Test task reads and cancellation by owner and
  originating operation, including write-only credentials. A generic read grant cannot authorize
  another caller’s task. No implicit grant on upgrade. Preserve necessary protocol bootstrap access.
  Use the [upgrade policy](../../adr/0087-minimal-agent-memory-interface.md#credential-upgrade) and
  control migration designed in 04. For API keys update S/control/account_api.rs,
  S/provisioning/api.rs (CreateApiKeyCommand and create_api_key), S/models/registry.rs,
  S/http/registry/{storage,surreal_store}.rs and S/http/principal/{auth,cache}.rs together. Persist
  grants in the control catalog, propagate through the cached principal and invalidate on
  revocation. Preserve existing read/write entitlement on upgrade. Only an authorized account owner
  acting through the authenticated control plane with recent authentication can explicitly issue a
  key with withdrawal power within account policy. Never derive data-plane grants from a browser
  session. Require explicit retraction grants and fail closed on missing policy. Test revoke across
  replicas, role downgrade, expired credentials and replay under a different key. For stdio the
  process owner defines the allowed operations at startup and the host can approve each separately.
- [x] Fence policy changes and every key-issuance path on the same per-account durable record,
  including the local-admin path. The current OIDC issuance counts keys then creates a different
  row; SurrealDB's default [snapshot isolation](https://surrealdb.com/docs/reference/query-language/statements/begin#isolation-level)
  does not prevent concurrent write skew. Checking a mutable policy before a separate insert also
  allows a downgrade race. Make the policy check, issuance limit and write one transaction with a
  shared write fence supported by the deployed engine, and test competing issuance and policy
  downgrade on the real adapter. Do not rely on SERIALIZABLE, which SurrealKV does not support.
- [x] Before enabling owner-authorized withdrawal issuance, prove the OIDC recent-auth boundary:
  the implementation now requests `max_age`, validates the signed ID token's `auth_time` per
  [OpenID Connect Core](https://openid.net/specs/openid-connect-core-1_0.html#AuthRequest), and
  stores the provider time in normal and invitation sessions. Migration `061` makes existing
  unverified sessions stale without deleting them. Verify the upgraded production-equivalent
  registry and a real supported provider during the cutover rehearsal. Repeat with the deployed
  issuer before production rollout.
- [x] In S/http/{principal,runtime/pool,runtime/storage}.rs and composition roots derive the binding
  only from trusted state. Check task and resource ownership at use time. Test two HTTP tenants and
  two local processes using different namespaces on the same permitted engine as well as separate
  local stores. Project hints affect ranking only. Repeat isolation through caches, derived jobs and
  subscriptions.

- [x] Run existing http_isolation, http_durable_tasks, http_crash_recovery, http_proto_conformance,
  auth_upgrade, http_registry_storage and http_subscription_replica cases with the new integration
  targets. Assert that an actor with write only cannot withdraw through any path including
  correction, app actions or stale task receipts.

### 13. Migrate callers and retain operator workflows

- [x] M/tests/agent_cli.rs — exercise CLI JSON, stdin, batch partial failure, nonzero exit, hook
  capture/recall, filesystem ingestion, imports and remote operator workflows. Test offline profiles
  without embeddings and NER. Verify no second extraction from a hook.
- [x] In S/cli.rs, S/cli/{args,commands}.rs, S/runner.rs and S/cli/commands/ add remember, recall
  and retract using the same JSON envelopes via stdin or file, same result on stdout, no secret
  diagnostics. Retain operator-only import, resolve, rebuild, maintenance and audit. Preserve hidden
  lifecycle commands in S/service/cli/ and S/memory/agent_memory/. Route S/service/fs_watch/ and
  hooks/ through shared semantics and trusted source identity. Do not silently reinterpret legacy
  invalidate as claim withdrawal.
- [x] Move open_app and app_command behind a separate explicitly configured operator catalog using
  S/mcp/handlers/apps.rs and S/http/app_sessions/. Preserve authorized remote inspection and manual
  resolution without adding tools to the agent catalog. Expose manual resolution in that operator
  catalog through S/memory/api.rs resolve_entity with a separate operator check. Existing app
  commands alone do not guarantee this workflow. Prove app session isolation and operator access
  before retiring old routing. Document connection configuration and required grants.
- [ ] Regenerate client guidance from passing examples. Update
  skills/memory-{apps,capture,cli,identity,maintenance,mcp,recall}, S/mcp/skills.rs,
  hooks/README.md, README, AGENTS, CONTEXT and packaging. Verify installed prompts, resources and
  actual CLI help. Pin identical legacy guidance for A and B. Use common task instructions and
  equivalent context budgets for the catalog comparison. Run shipped skill bundles separately as an
  end-to-end product comparison. Do not assign a skill-induced gain to catalog size.

### 14. Qualify, simplify and decide

- [ ] Ablate optional classifiers, evidence grouping versus visible labels and temporal inference
  one at a time on development histories. Select a provisional C using only development data.
  Pre-register evidence alone, grouped evidence and grouped evidence with labels. Use identical
  input histories and identical visible evidence in the latter pair. Compare labels against grouping
  alone on a separate untouched sample with independent histories, including agent-managed trials.
  Require a positive simultaneous lower bound on reduced unsupported definitive answers, the same
  no-loss gates for evidence, final action, appropriate abstention and reliability, and resource
  ceilings. Count failures as failures. Keep labels off on inconclusive results. Never attribute a
  combined A/C gain to labels. Keep the simplest qualifying variant. Separate development, label
  confirmation and final holdout histories. Never select the variant on the final holdout.
  Investigate an extra inspection tool only under the strategic decision rule. No safety ablation.
- [ ] After optional gates and before sealed qualification freeze C and build the final candidate
  without legacy agent dispatch or B-only code. Use the upgrade path developed in 15. Repeat 15
  against the exact release binaries and production feature set before opening the holdout. Update
  M/tests/agent_memory_lifecycle_release_gate.rs to freeze the new list only in the candidate
  revision. Reconcile CLI, HTTP and observability names, test fixtures, compatibility policy and
  release notes. Keep the old binary for rollback.
- [ ] Run the 02 design, including both real transports, forced provider failures and normal
  profiles. Record independent state before and after each history and transient denied effects.
  Report every protected stratum and all negative results. Never pool replay with agent-managed
  capture. Any subsequent behavior change requires fresh held-out qualification and renewed
  migration rehearsal where affected. Do not tune against the prior holdout. Record hashes for the
  exact artifact to deploy.

### 15. Automate offline conversion and prove recovery

- [x] M/tests/agent_upgrade.rs — test old embedded and remote fixtures, empty and swapped stores,
  cold/suspended tenants, pending jobs, unknown versions, disk failure, interrupted conversion,
  rerun, restore and acknowledged writes after reopening. Extend claim_migration_upgrade and
  surrealdb4_maintenance_contract where applicable.
- [x] In S/operations/api.rs, new S/operations/agent_upgrade.rs,
  S/http/{storage_inventory,leases/migration}.rs and S/storage/migrations.rs separate read-only
  detection from mutation. Block incompatible startup before normal migrations or writer
  initialization. Use S/storage/v4_maintenance.rs as a maintenance precedent. Never auto-create an
  absent legacy store. Prove no conversion is needed if formats match.
- [x] Provide operator-only maintenance commands for prepare, inspect, rehearse, convert, verify and resume
  against explicit isolated destinations. Journal source fingerprint, binding, schema versions,
  phase, last committed range and digest. Automate offline preparation through verified readiness.
  Emit safe per-run diagnostics, phase timings and committed progress. Refuse source/destination aliasing or resume on changed
  input. Commit checkpoint with each idempotent range. Refuse unsupported formats. Keep user
  contents and credentials out of reports.
- [x] Apply the [offline procedure](2026-12-13-agent-memory-interface.md#offline-conversion-and-acceptance) and [binding inventory](2026-12-13-agent-memory-interface.md#storage-inventory-and-release-decision). Compare
  canonical per-object hashes, link endpoints, history and original access through explicit mapping.
  Reject orphaned projections, missing audit entries, resurrected claims or authorization changes.
  Rebuild derived indexes separately. Exercise both rollback before reopening and forward recovery
  after a new write. Update docs/operations/{RESTORE_DRILL,FACT_ACCESS_UPGRADE}.md. No release
  without demonstrated restore.

- [x] Include registry grants, actor-bound idempotency records, unfinished tasks, ledger and clock,
  outbox position and pending enrichment in the reconciliation manifest. Invalidate ephemeral
  handles on switch. Prove a client retry across the maintenance window cannot create another
  source. Keep a versioned allowlist for intentional grant changes, including withdrawal now
  requiring explicit issuance. No privilege expansion or unexplained loss. Preserve post-backup
  writes through a verified recovery point before reopening.

### 16. Release in the owner's maintenance window

- [ ] Run targeted regressions, default and HTTP builds, cargo gc fmt --all --check, cargo gc test
  -p memory_mcp --locked, cargo gc test -p eval-harness --locked and the repository lint below.
  Verify installed release assets and migration binary hashes against 14–15. Require 14 and 15
  reports for the same binary hashes, zero unresolved integrity failures and the owner’s scheduled
  production window. Confirm maintenance authorization. Close ingress and producers. Drain old
  extract tasks under the old worker while suppressing new submissions, then stop every writer and
  automatic restart. Abort before conversion if queues cannot be drained or safely accounted for.
- [ ] Take the final consistent backup and restore separately. Apply only required control and
  tenant upgrades to the copy, verify all bindings, repeat for no-op, switch the registry and tenant
  stores together under the fence. Smoke-test authorized read-only probes before enabling writes. On
  pre-open failure restore the original binding and compatible binaries before reopening. Verify the
  untouched store first. After reopening fence again on failure and recover all new writes. Retain
  original, backup, compatible binaries and sanitized reconciliation report under the operator's
  retention policy.
- [ ] Confirm deployed catalogs, grants, worker queues, retrieval and error rates. Publish the
  release decision with measured scopes and residual risks. Do not mark the transition complete on
  the strength of a local diagnostic.

```sh
cargo gc clippy --workspace --all-targets --features fs-watch,mcp-apps,streamable-http,test-fixtures --locked -- -D warnings
```
