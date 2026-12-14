# ADR-0089. Preserve source identity and unknown time in agent-memory storage

Proposed on 2026-12-13 for the target in [ADR-0086](0086-agent-memory-write-and-read-semantics.md).
The implementation and migration must demonstrate these guarantees before this decision can
be marked accepted. The deployed format and its writers remain in service until cutover.

## Existing behavior

An `episode` stores source text with a required `source_type`, `source_id`, `t_ref` and
`t_ingested`. The legacy source index is not unique. The ingestion service derives the
record ID from the source type, source ID and reference time. Migration 056 adds optional
`known_revision` and a database-local revision ledger without assigning revisions to old
records. The episode store commits a new record and revision together. The HTTP path can
also include an outbox event in the tenant transaction.

Migration 055 adds optional source grouping and position, with a non-unique context index;
these fields do not establish durable public identity or dependency lineage. Migration 057
keeps mutable fact-access counters in a separate table and records a backfill cursor; access
activity is not evidence of source provenance or claim identity.

The `knowledge_revisions` integration target passed on the current checkout, including
concurrent writes, rejection without clock advancement and a SurrealKV restart. These tests
characterize the existing writer; they do not prove the new observation contract. The
`legacy_episode_remains_current_but_is_unknown_to_exact_history` wire test also passed,
confirming that its legacy fixture is available to current retrieval while excluded from
the exact historical view.

## Required target properties

- A source has a server-assigned opaque public identity mapped durably to its original
  record. Identical text alone neither proves identity nor authorizes deduplication.
- Source creation, its public identity mapping and the revision needed to acknowledge the
  source commit atomically within the authenticated tenant's SurrealDB namespace. No caller
  chooses a namespace. A failed or interrupted commit must not leave an acknowledged source
  without its mapping or revision. Background work and retry records need their own tested
  transaction boundaries as the corresponding features are introduced.
- Preserve source bytes and existing record identities. A known observation or validity
  time remains separate from server transaction time. An omitted observation time stays
  unknown. Never infer historical provenance from migration or ingestion time.
- Existing rows with unknown revision remain unknown. Compatibility reads must preserve
  their documented partial coverage rather than synthesizing a revision. Rebuilding derived
  indexes must not change source identity, withdrawal or access boundaries.
- Claim projection IDs are not durable assertion identities: they include the extractor
  fingerprint. Continuity across extractor versions can be established when the persisted
  source fact and the complete relevant assertion attributes match; a changed or unavailable
  basis is not evidence that two assertions are the same. Preserve old projection links and
  do not publish an ambiguous rebuild in a way that bypasses an earlier withdrawal. The
  identity mapping and withdrawal enforcement remain implementation and release gates.
- A conversion, if needed, is append-only with respect to migration history. Rehearse on an
  isolated restored copy and reconcile old and new identity, content and relationships
  before any cutover. Do not run a conversion against the production store during development.

## Storage decisions and remaining work

Memory issues an opaque `src_v1_` identifier with an independent random UUID for
both first admission and historical episodes lacking a mapping. The version identifies
the original one-to-one episode mapping. Existing opaque IDs remain unchanged and are
resolved by exact lookup. Never reconstruct record keys from public IDs. A malformed
mapping fails conversion. Addressed reads verify the stored episode ID and lexical
search checks both the record key and the shape of the public ID before disclosure.

Migration 067 adds an internal, versioned assertion-key mapping and one-to-many projection
links. The existing claim writer commits a new projection, its revision, its opaque public
identity and the projection link in one tenant transaction. The first key version uses the
source fact and episode together with the persisted assertion's scope, policy, content,
time and provenance, while excluding the extractor fingerprint and ingestion time. A replay
of an existing projection checks the stored assertion before attaching its mapping; an ID
collision with different assertion data is refused. Existing claims are not rewritten or
assigned identities by this migration; a matching replay can attach one without a new revision.
The `v1:` key uses SHA-256 over recursively key-sorted JSON; its fixture pins the encoding.
Changing the basis or encoding requires a new key version and an explicit continuity migration.

The offline mapping pass operates on one bound, quiescent copy after catalog upgrade.
It scans episodes and persisted claims in record order, comparing the original string
key returned by [record::id](https://surrealdb.com/docs/reference/query-language/functions/database-functions/record)
with the stored domain ID. Unsupported keys or mismatches stop conversion. Each
[FOR loop](https://surrealdb.com/docs/reference/query-language/statements/for) runs
inside one transaction per page of up to 128 records. Repeating the pass scans from
the beginning and preserves committed mappings. The pass neither re-extracts facts
nor assigns historical revisions. Only the identity tables receive writes.
The [offline upgrade](../operations/RESTORE_DRILL.md#automatic-offline-preparation) must supply the store fingerprint, writer fence,
journal, complete relationship reconciliation and readiness decision. A successful
mapping pass alone cannot authorize cutover.

Knowledge verifies that the derivation agrees with the claim on source fact, episode
and extractor before constructing an identity. A rebuilt projection with the same basis
keeps the existing link. A split into different source facts preserves the original
projection and its link and assigns distinct identities to the new facts. This records
the common episode without inferring which child inherits a correction or withdrawal.
Knowledge must withhold ambiguous rematches and serialize publication with withdrawal.
Offline reconciliation must verify historical coverage. Do not expose claim-targeted reads or mutations until those
paths are implemented and checked. Namespace isolation, unique indexes and rollback require
real-store tests, not merely an inference from SurrealDB's documentation on
[transactions](https://surrealdb.com/docs/reference/query-language/statements/begin) and
[indexes](https://surrealdb.com/docs/reference/query-language/statements/define/indexes).

The initial single-observation admission now uses the existing ingestion service and episode
transaction. It assigns independent random internal and public identities, retains the original
text and does not invent an observation time. Isolated stdio-style and HTTP tenant-runtime tests
verify the source mapping and, for HTTP, the outbox event. Grants, request-key replay, batch outcomes and historical-source conversion
require separate transport and upgrade checks. The existing UUID dependency is enabled for local builds as well as HTTP.

Migration 061 adds an internal reservation for a request key scoped by the bound namespace,
authenticated owner and operation. It stores a versioned digest of the parsed payload and a
server-assigned request identity; it does not store observation content in the reservation.
The internal content-only batch path reserves once and processes positions in order.
A fresh submission without a key always allocates a separate request. The caller must
supply an authenticated owner. No transport may expose this path before authorization,
revalidation on replay, request limits and the remaining item rules are implemented.

The existing rate limiter measures caller traffic. Charge once per admitted submission,
including a retry, before touching the reservation. Replays consume database capacity too.
Do not charge per item or debit again at the service or transport boundary. This token
bucket does not measure billable writes or serve as a durable request ledger.

Migration 062 adds a unique receipt position per reserved request. The item transaction commits
the source, public identity, revision and receipt together; HTTP adds its outbox event to that
same transaction. Migration 063 widens the existing source field and adds optional rejection fields.
The same unique position holds either a stored source or a terminal rejection, and both write paths
return the committed outcome on replay. Existing successful receipts are preserved. Rejections
create no source, revision or event. An omitted rejection field uses SurrealDB `NONE`, not JSON
`NULL`, as required by its [optional type](https://surrealdb.com/docs/reference/query-language/language-primitives/data-types/none-and-null).
An isolated SurrealKV test kills the writer after the first commit and resumes the
batch in another process. This tests source recovery, leaving worker restart and
transport-level replay to their own scenarios. The Knowledge transaction checks the stable revision key before
advancing the clock or publishing an event. The item writer resolves an ambiguous result
by reading the committed receipt for that request and position. A missing receipt cannot
produce a success. The post-commit fault fixture verifies this on the HTTP item path.
Verify item semantics and reauthorization separately on both transports.

Migration 064 adds an optional lease-owner token to the existing lifecycle projection job. A
conditional update claims a pending or expired job; completion and failure transitions require
the same unexpired token. The worker renews the lease during extraction and abandons the work
future when renewal loses ownership. This preserves existing jobs and prevents a stale worker from
changing the job state after a replacement takes ownership. SurrealDB documents conditional
[updates](https://surrealdb.com/docs/reference/query-language/statements/update) and transaction
[conflicts](https://surrealdb.com/docs/learn/querying/concepts-and-guides/transactions); real-store
tests are required because documentation does not prove this runtime's concurrency behavior.
The event lease alone cannot fence individual writes made by legacy fact extraction.
Source jobs use the conditional publication described below.

Migration 065 extends that queue to represent source-specific enrichment without inventing a
lifecycle event. The existing episode transaction writes the source, public identity, revision,
item receipt and a versioned job together; HTTP also commits its outbox event in the same
transaction. The unique `(episode_id, processing_version)` index prevents duplicate work for
the same source and version. Legacy lifecycle jobs have no processing version; the pinned engine
upgrade fixture verifies that multiple old jobs for the same episode survive index creation.
HTTP jobs enter `awaiting_policy`. In the candidate, the existing task dispatch
tick also leases at most one v1 source job per ready tenant using that tenant's
maintenance binding. It checks lifecycle status, version, database and namespace
before reading and again before publication. A suspended or rebound tenant
cannot pass a stale registry check. The registry check and the tenant write
are separate operations. The tenant transaction fences source visibility and
lease ownership. The HTTP pass never claims lifecycle events.
Local submissions enter `pending`. Pre-existing held jobs must be classified by binding
during rehearsal before activation. Never infer local authority from an absent event ID.
The index build on existing
data and its recovery still require the offline production-scale migration rehearsal. SurrealDB
documents [optional fields and unique indexes](https://surrealdb.com/docs/reference/query-language/statements/define/indexes)
and [transaction rollback and concurrent conflicts](https://surrealdb.com/docs/reference/query-language/statements/begin);
the fixtures validate behavior on the project's pinned engine, not on production data.

The batch includes supplied source references in the ordered request digest.
With a read grant, one [SurrealQL selection](https://surrealdb.com/docs/reference/query-language/statements/select)
projects accessible IDs for the batch. No read grant means no visible references.
The item transaction repeats the same selection for its own references. A prior
successful receipt stays durable when visibility is lost. The response then reports
the same unavailable-reference refusal as for a missing ID. Restoring access
allows the original receipt to be returned again.

Migration 066 adds source-to-source dependencies with unique forward and reverse lookup indexes.
The internal item transaction resolves each reference inside the bound namespace and applies an
explicitly supplied trusted tag set before creating any source. Missing and tag-restricted
references receive the same refusal; repeated references produce one edge. The dependency,
source, revision, receipt, enrichment job and HTTP event commit or roll back together. The
checks do not establish claim-reference identities, operation grants, withdrawal, reauthorization
or isolation from concurrent policy changes. In particular, SurrealDB transactions use
[snapshot isolation](https://surrealdb.com/docs/reference/query-language/statements/begin): a
read alone does not fence another transaction changing the referenced source's policy. Those
guarantees remain required before exposing this path. No inference of trust or independence
follows from an edge. Existing sources have no new edges inferred by the migration.

Migration 060 adds a native full-text index over episode content using the existing multilingual
analyzer. The internal search use case takes a trusted tag policy, filters inaccessible and
unmapped sources before limiting results, resolves public identities through the existing
unique mapping and rechecks visibility before disclosure. It does not expose a transport operation
or replace operation grants, withdrawal, re-authorization or historical mapping. Adding the index
to a populated store entails an index
build; its duration and recovery must be verified in the offline upgrade rehearsal before release.
See the SurrealDB [full-text index reference](https://surrealdb.com/docs/learn/data-models/full-text-search/search-indexes)
and [correlated subquery reference](https://surrealdb.com/docs/learn/querying/concepts-and-guides/subqueries-and-advanced-patterns).

Migration 059 widens `t_ref` to `option<datetime>` without rewriting existing values. A
real-store test covers a missing time and an upgrade from the prior required type. This is
only a storage encoding. The episode model and parser now retain the optional time;
bounded legacy windows do not claim that undated episodes match. The legacy extraction
path refuses an undated source before producing entities or dated facts because the fact
and edge schemas still require a validity time. This is a temporary conservative boundary,
not the final enrichment design. Authorized lexical retrieval, historical coverage
and the new recall path still require end-to-end verification before the new writer
is reachable from an agent or this change is released. Transaction time must not be
substituted for observation time, and unknown historical values must not be invented.

## Source processing v1

The Memory projection worker runs the configured NER adapter over the unmodified observation.
Retain the first exact occurrence of each detected name as a deduplicated half-open UTF-8
byte range. An empty set is a valid result. This narrow result can be checked against the
source without inventing a date, merging identities or creating a claim. It cannot establish
independent support under [ADR-0088](0088-agent-reasoning-and-evidence-boundaries.md).
Completion means this processing version finished. It says nothing about claim coverage.

Before extraction and again during publication, require the mapped active, unarchived,
untagged source within the bound database. A single conditional
[UPDATE](https://surrealdb.com/docs/reference/query-language/statements/update)
checks unchanged content, identity, version and unexpired ownership, and commits the spans
and terminal status together in the existing schemaless job record. Event completion cannot
bypass this check. Expired leases consume the same attempt budget as explicit failures.
Readers obtain the output only for the current version after source selection. A missing
job is unknown. A failed job leaves the original source searchable. Job retention must
preserve the current output or rebuild it before claiming completion again.

The isolated test kills a worker after source selection, reopens SurrealKV and advances
lease expiry explicitly. Another test restricts the source between selection and publication.
This establishes a recheck at publication. An overlapping withdrawal transaction must
also fence the job. The local predicate alone cannot authorize an HTTP tenant.

## Source annotations

A source saying “planned” must survive an agent annotation saying “deployed”.
The existing episode has one immutable text and one observation time. Neither
field can store the annotation or a proposed validity start. The filesystem
lineage field influences reconciliation and must never carry an agent assertion.

Add optional episode fields for the interpretation, declared origin, external
reference and validity hint in append-only tenant migration 068. Keep them out
of the content index, extraction text and verified origin. Absence preserves
unknowns on historical rows. The hint is not a claim boundary until attribution
is established. The source and annotations share the existing revision and
transaction. See [ADR-0088](0088-agent-reasoning-and-evidence-boundaries.md)
for support assessment and the [SurrealDB field reference](https://surrealdb.com/docs/reference/query-language/statements/define/field)
for optional types. No historical text or time is rewritten.

## Source identity assertions

Migration 069 keeps optional original names, aliases and normalized lookup keys
on the episode. This gives the assertion the same commit, source identity and
visibility as its evidence. Existing episodes gain no invented assertions.
Use Knowledge's NFKC, case and whitespace normalization and keep the supplied
spellings for citation. The [Observer 47 regression](../evals/ALIAS_BINDING_FOLLOWUP_2026-12-09.md#alias-and-attribute-retrieval-through-the-public-cli)
demonstrates why a successful fact extraction must not be a prerequisite.
An exact binding can support a subject lookup without proving the requested
attribute. The attribute still requires a matching observation.

The Memory episode store owns the lookup because it selects source rows under
their tag policy. Knowledge's global entity store remains separate from these
attributed observations. A fuzzy merge would lose the basis needed for
selective withdrawal.
The [SurrealDB 4.x array index](https://surrealdb.com/docs/reference/query-language/statements/define/indexes)
on `identity_keys.*` supports a single `CONTAINSANY` lookup. The integration
fixture checks its plan. Rehearse index creation and rollback against the
offline copy before any cutover.

### Attribution across projects

A name alone cannot link observations from different projects. Preserve an optional
integration-supplied provenance label on all new observations, including attributes
without an identity assertion. The label constrains the use of a binding only.
Unbound searches still operate across the tenant. Neither a grant nor a database
selection may depend on this label. Omission keeps the local unlabelled behavior.
A labelled binding cannot justify expansion to unlabelled evidence or vice versa.
Two accessible origins that assert identical spellings require disambiguation.
Include a supplied origin in the request digest so a retry cannot reattribute
unfinished positions. Keep the existing digest when no label is supplied.

Migration 070 adds [an optional field](https://surrealdb.com/docs/reference/query-language/statements/define/field)
without copying legacy project metadata. [ADR-0038](0038-one-active-namespace-per-server.md)
still applies. Do not accept the label as a tool argument or expose it in the tool result.

Search both the user's spelling and the resolved name in one query. Use distinct
[search score references](https://surrealdb.com/docs/reference/query-language/functions/database-functions/search)
and rank by the stronger match. A source containing both spellings contributes once.
Replacing the alias outright lost observations containing only that alias.

## SurrealDB reference

The workspace pins SurrealDB 4.1.0. The official documentation describes
[atomic multi-statement transactions](https://surrealdb.com/docs/reference/query-language/statements/begin)
and [unique indexes and their concurrent-write behavior](https://surrealdb.com/docs/reference/query-language/statements/define/indexes).
The index documentation also describes the 4.x restrictions on building an index in a
transaction that already changed the indexed table. Migration 058 creates a new, empty
mapping table and its unique indexes before any observation writes. The implementation
must still verify behavior against the pinned engine and actual production storage profile;
documentation alone does not establish retry or crash behavior for this project.
The official [field definition reference](https://surrealdb.com/docs/reference/query-language/statements/define/field)
states that changing a definition does not rewrite records and that widening a field to an
optional type accepts its prior values. The upgrade fixture verifies this on the pinned engine.

## Whole-source withdrawal

Migration 071 adds optional withdrawal metadata to the unique source mapping.
Keep the original episode and mapping for audit. In a single transaction check
the authorized mapping, assign the first reason and server revision, and fence
the versioned job with a [conditional update](https://surrealdb.com/docs/reference/query-language/statements/update).
The job write conflicts with overlapping publication. Both selection and
publication must also require an active mapping. A private attempt ID lets the
adapter distinguish the winning commit from an authorized retry after commit.
Claim withdrawal needs a separate scope because unrelated spans can survive.

## Addressed correction of a projected attribute

For an explicit `corrects` request, resolve the public assertion in the bound
tenant and require a verified integration lineage plus read access. Caller
metadata cannot establish lineage. Start with one untagged, single-valued
attribute projection and one explicit replacement of the same subject and
dimension. Reject unresolved, multiple or changed targets, differing validity
starts and unrelated sources without admitting the item. These conservative
limits keep the operation from broadening the original audience or guessing a
winning interpretation. Omission of the start inherits the target interval.

The built-in CLI, stdio and HTTP principals have no verified connector
lineage. They reject addressed corrections, including queued attempts.
An actor ID proves who submitted a request. It cannot establish that the
actor controls the upstream source. Ordinary clients can submit the new
observation with its basis and leave contradictory evidence visible.
The successful targeted correction tests inject a verified authority.

Migration 072 adds the optional public replacement source ID to the claim.
Use a [conditional update](https://surrealdb.com/docs/reference/query-language/statements/update)
inside the source [transaction](https://surrealdb.com/docs/reference/query-language/statements/begin).
The original knowledge projection closes at the replacement revision. World
time and sibling claims stay intact. The replacement link distinguishes
correction from fact-wide interval closure during historical reads. Preserve
old records unchanged. Multiple projections, additional schemas and scoped
authority without verified continuity still require separate evidence.

At admission and replay check the fact and source as well as the claim.
Use [SELECT FOR UPDATE](https://surrealdb.com/docs/reference/query-language/statements/select#the-for-update-clause)
on their concrete record IDs during the commit. This detects changes to
the selected records, without protecting new matching rows. The revision
clock serializes competing revisioned writes. A failed transaction with
no receipt requires a fresh target lookup. Only loss of eligibility turns
it into a terminal item rejection. Preserve the storage error otherwise.

### Selective withdrawal (073)

Keep one decision per opaque public assertion in the tenant namespace. Match
re-extraction conservatively by episode, subject and comparison key. Fact
splits, changed values and changed policy fingerprints must not undo the
decision. This withholds ambiguous values in that dimension of the same
source, while leaving another dimension and independent witnesses eligible.
A change to the subject or comparison algorithm needs explicit remapping
before publishing rebuilt data. Withhold the entire original excerpt when
safe redaction is unavailable. Retain the source mapping for subsequent
whole-source withdrawal. Never erase historical projections.

Use the revision clock and concrete record checks described above. Apply
suppression before pagination, even for past business-time queries.
The [composite index](https://surrealdb.com/docs/reference/query-language/statements/define/indexes)
starts with the episode for both excerpt and assertion lookups.

### Derived observations and withdrawal

For a raw observation the server cannot prove that a paraphrase excludes a
withdrawn passage. Withhold the complete derivative if any recorded upstream
source is missing, withdrawn, partially withdrawn or outside the current tag
policy. Preserve its receipt and audit edges. Reauthorize a repeated request
before disclosing the receipt. An unrelated source remains eligible.

Use one native [array::fold](https://surrealdb.com/docs/reference/query-language/functions/database-functions/array)
over indexed dependency frontiers. Inspect at most seven hops, fetching at
most 65 edges per level to detect overflow above 64. Deduplicate parent IDs
after counting edges. Reject cycles and overflow by requiring an empty final
frontier. These provisional engineering limits bound database work on the
isolated implementation. Workload qualification must confirm the limits before
release. Apply the same check starting at proposed edges inside admission,
so the write cannot acknowledge an immediately unreadable chain. After a
failed write, only a fresh negative check permits a terminal basis rejection.

For the candidate, the dependency target column carries the public evidence
ID supplied by the caller. Its prefix selects the source or assertion index.
Keep a claim ID intact in the receipt digest and attribution. A conversion
must verify both endpoint kinds. Resolving it permanently to an episode would
lose the claim and fact policy on later reads. During each dependency check,
resolve current claims to their original source within the same namespace,
reject ambiguous or missing support, then continue the bounded traversal.
A raw derived summary cannot safely survive partial withdrawal of its basis
even when an individually quoted sibling still qualifies for addressed reads.
The 64-projection cap is provisional.

The raw-source check does not establish support or independence. Evidence
assessment follows [ADR-0088](0088-agent-reasoning-and-evidence-boundaries.md). Stored projections, cached responses
and alternate presentation paths each need their own verification.

### Raw retrieval and cached responses

Bind the assembled-context cache key to the current namespace revision, even
for a request with an old time cutoff. A withdrawal can commit through a
different adapter or process. The in-process generation alone cannot observe
that write. The extra clock lookup trades some cache reuse for correctness.

Check source IDs in bounded batches with a [parameterized SELECT](https://surrealdb.com/docs/reference/query-language/statements/select).
Apply current suppression before fact selection, episode fallback and raw
source aggregation. Recheck sources on cached responses and supplemental
items. An unmapped legacy episode still participates in selective withdrawal.
An unredacted fact or excerpt from the affected episode is unsafe. Its
independently attributable sibling claim remains available to claim queries.
This is conservative until safe spans can be proven.

### Session resources

Inspector and diff sessions retain a target or time range and export metadata.
Rebuild their views under current source visibility on each read. A session
identifier can outlive a withdrawal. Rechecking only the detail text would
still disclose changes through counts, so filter before comparing snapshots.
This costs another fact scan on diff reads.

Review sessions retain edits. Recheck the draft and its items before returning
them, and check approved sources before the first write. Keep cancellation
available even after withdrawal. The preflight does not close the race with a
concurrent withdrawal.

Graph traversal needs source visibility before visiting a neighbor. Otherwise
a hidden edge can choose the path even when removed from the final list.
Recheck saved paths, expansions, neighbors and selected edges in batches using
[record identifiers](https://surrealdb.com/docs/reference/query-language/functions/database-functions/type)
and a [SELECT projection](https://surrealdb.com/docs/reference/query-language/statements/select).
Refuse stale sessions when an edge is unavailable. Reopening computes a fresh
route. Keep explicit manual edges without an episode eligible. Require the
expected record kind for detail reads so an entity lookup cannot return a
source episode.

For a partially withdrawn episode, only a different slot already recorded
before withdrawal can establish a surviving sibling. Compare committed
revisions in the tenant namespace. A changed subject key alone cannot
prove independence. Keep later projections and projections of unknown
age in the audit store, outside active answers. This can defer legitimate
newly discovered siblings until explicit remapping. The original eligible
siblings and independent episodes remain available.

### Publication while a dependency is withdrawn

A derived job and its upstream job have different record IDs. A visibility
check in a snapshot alone allows both transactions to commit. Use
[SELECT FOR UPDATE](https://surrealdb.com/docs/reference/query-language/statements/select#the-for-update-clause)
on the source episode and, for derived sources, on the concrete namespace
revision clock during the conditional publication. Withdrawal already
advances that clock. A concurrent revision can cause a retry even for an
unrelated change in the same namespace. Keep extraction outside the
transaction and keep the bounded upstream check inside it. The embedded
race fixture commits withdrawal after the worker update but before its commit.

## Assertion-specific validity

An observation can describe several changes. Its observation time and the
ledger's recording time cannot resolve which assertion a supplied start
qualifies. Retain the original hint. Apply it only to an exact projected
assertion from a recognized single record, or to the unique dated record
whose explicit date agrees with the hint. A sibling keeps its own stated
start. Date-only starts in structured evidence mean midnight UTC.

When a hint has no unique target, report `ambiguous_valid_from` on admission
and replay. Keep unresolved starts absent in the existing optional datetime
field and distinguish them by `validity_source = unknown`. This preserves
the historical meaning of legacy open intervals. The distinction follows
[SurrealDB optional field semantics](https://surrealdb.com/docs/reference/query-language/language-primitives/data-types/none-and-null).
An unresolved start establishes neither overlap nor current standing.
A reader may still inspect authorized source evidence.

The [source and snapshot rationale](0086-agent-memory-write-and-read-semantics.md)
supports preserving evidence. The exact matching rule is a local engineering
choice. The integration cases in `agent_recall` exercise separate March and
July assertions, ambiguous replay, and the transition at the effective instant.

For addressed recall after selective withdrawal, Knowledge first validates
the requested sibling against the current slot, revision, validity, ancestry
and tag policy. Memory then requires its entire text to equal a verbatim
standalone line in the original. A mixed quote or an inferred paraphrase
cannot establish an independent span. Suppress source-wide attribution along
with the raw body in this case.

## Current reads after an upgrade from an unversioned store

A restored catalog can have public mappings for every episode and claim
with no committed creation revisions. Applying a strict revision cutoff to
every read then hides the entire history even though verification of all
record digests succeeds. The 2026-11-29 backup reproduced this failure.

For a new recall without an explicit valid or knowledge instant, include
the existing unversioned sources alongside revision-bounded evidence.
Apply the same rule to the underlying fact, assertion and relation reads.
Retain validity, withdrawal, current permissions and provenance checks.
A pinned handle carries the selection rule. Only the initial current read
samples mutable processing status. Explicit time travel and recording-time
windows still require evidence for the requested boundary. Never backfill
a creation revision from an ingestion date. Report partial coverage.
See the [SurrealDB absence semantics](https://surrealdb.com/docs/reference/query-language/language-primitives/data-types/none-and-null)
and the [restore drill](../operations/RESTORE_DRILL.md).

Check readability on a disposable clone after manifest verification.
Opening a ready tenant can advance its registry compatibility version and
a recall issues a durable snapshot. Neither belongs in the verified baseline.

## Offline readiness belongs to the upgrade command

Use `agent-upgrade prepare` for the whole offline workflow. Migrations are
the individual schema and record changes within it. A start-up migration
cannot stop an old writer or guarantee a recoverable baseline. Keep service
shutdown, routing and post-write recovery under explicit operator control.

A matching inventory missed a real regression in current recall on an
unversioned restore. Both composition roots therefore require a rehearsal,
a separately converted copy, reopened inventory reconciliation and bounded
application reads before reporting offline readiness. Run read checks with
ephemeral cursors to avoid mutating the verified application inventory.
Do not compare randomly assigned public IDs across independent conversions.

Raw backend errors can disclose memory and credentials. Retain redaction
and expose safe phase, reason, tenant ordinal and committed page counts
under a fresh run ID. The durable journal remains authoritative for recovery.
See [automatic preparation](../operations/RESTORE_DRILL.md#automatic-offline-preparation)
and [diagnostics](../operations/LOGGING.md#offline-upgrade-events).
