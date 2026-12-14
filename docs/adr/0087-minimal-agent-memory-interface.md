# ADR-0087. Separate capture, recall and withdrawal in the agent interface

Accepted on 2026-12-13 for the target design. This settles the agent tool
boundary left open by [ADR-0085](0085-agent-memory-responsibilities.md) and
[ADR-0086](0086-agent-memory-write-and-read-semantics.md). See [ADR-0090](0090-v3-release-boundary.md) for the v3 default and separate production decision.

## Three tools

- `remember` (`memory:write`) accepts an array of observations. Only
  `content` is required per item. Optional context includes `interpretation`,
  `observed_at`, `valid_from`, `source_ref`, `corrects`, `origin`, `based_on` and `identity`.
  The server owns ontology, ranking and trust. Distinguish user statements,
  external sources, tool observations and agent inferences. Repetition of
  an inference supplies no independent corroboration.
- `recall` (`memory:read`) accepts a query, explicit IDs or a continuation cursor. The server
  selects retrieval strategies. Detail levels are `brief`, `standard`
  (default) and `full` with continuation. Every level reports coverage and
  preserves material conflicts, attribution and safe limitations. Complete
  coverage describes execution of the authorized search within its stated
  bounds. Empty results cannot prove absence.
- `retract` (`memory:retract`) requires explicit IDs and a reason. Keeping
  withdrawal separate lets clients independently approve it and prevents
  mixed capture and withdrawal batches. The name distinguishes withdrawal
  from supersession. Changes in circumstances and corrections enter through
  `remember`.

## Scope and consequences

[MemContract (NeurIPS, conference abstract)](https://neurips.cc/virtual/2026/loc/sydney/poster/154728)
reports greater separation on revision and provenance tasks than on simple
storage and retrieval. [Tool-REX (ICLR)](https://proceedings.iclr.cc/paper_files/paper/2026/hash/e54a9889f1048526365ed8fb56c8c8cd-Abstract-Conference.html)
shows the value of informative descriptions in large catalogs. Preserve
selection cues and test each intent separately. Three tools reflect our
permission boundaries. Their comparative utility requires a local trial.

Agents address [sources and claims](../../GLOSSARY.md#memory-domain). A
source identifies the entire contribution. A claim identifies one attributed
assertion. External references and public source IDs serve different purposes.
Internal fact, graph and reconciliation identifiers stay private.

Individual withdrawal extends the scope described in
[ADR-0015](0015-distinguish-correction-from-supersession.md). Preserve unrelated
claims, independent support and audit history. Reassess known dependencies and
exclude conclusions that have lost their only support from confirmed results.
The existing fact-wide close operation cannot implement selective withdrawal
by itself. The storage design remains open.

## Server-derived values and compact responses

Accepted on 2026-12-13 (Q51–Q58). The [tool contract](../superpowers/specs/2026-12-13-agent-memory-interface-design.md#tool-contract)
keeps deterministic derivations on the server. An ordinary call needs only
source content, a read selector, or withdrawal targets and a reason.
Clients may supply optional constraints when they know more than the server.
The server validates explicit inputs and preserves uncertainty where evidence
is missing. Authority, transaction time and revision remain server-owned.

Use compact tool-specific results inside standard MCP framing. Return guidance
only when it helps the agent act. The [December diagnostic](../evals/CODEX_NATIVE_WORKFLOW_2026-12-09.md)
found invalid source-window argument combinations. Opaque continuations
remove that calculation from the caller. [MemR³ (NeurIPS)](https://neurips.cc/media/neurips-2026/Slides/149691.pdf)
motivates targeted follow-up when evidence is missing. It does not validate
a particular guidance field or cursor design. Test both locally.

Enforce bounded outputs and disclose omissions as in [ADR-0084](0084-bounded-public-explain-citations.md).
Measure limits for the new contract before release. Never silently shorten
accepted source content. Stable retry semantics and non-disclosing errors
are product integrity requirements.

## Capture and recall contract

An agent declares origin optionally. Missing origin defaults to `unknown`
unless a trusted integration supplies evidence. Keep declarations distinct
from verified provenance. The server assigns trust, transaction time and
revision. Preserve uncertainty when dates are absent. An observation can
precede the start of validity. Apply an explicit start only to claims it
governs, never indiscriminately to a multi-date document.

Reject an invalid request envelope or request-wide authorization failure
before processing any item. Within an admitted batch, each observation
commits atomically and independently. Return a compact receipt per input
with its position, source ID on success, status and actionable warnings
or errors. A stored receipt confirms persistence and search eligibility.
Read derived claims through recall when the task requires verification.

For the trial catalog, budget for both structured JSON and the MCP text
copy. At 64 positions, the HTTP task fixture fits 64 KiB with correction
refusals because the server returns bounded errors and omits submitted text.
Withdrawal echoes each ID. A control byte can take six bytes in structured
JSON and seven in the escaped text copy. At 64 × 128 bytes this costs up to
106,496 bytes for ID payloads alone. The HTTP withdrawal fixture therefore
reads up to 128 KiB and checks both copies for equality. These are fixture
budgets with short request IDs, not negotiated client limits. Recheck framing
and client limits before freezing admission thresholds.

An optional request-level `idempotency_key` permits safe resumption after
interruption. A replay of the same request returns recorded outcomes in
input order and resumes unfinished work. Reuse with changed input conflicts.
Strict retry protection requires a stable key. A corrected subset is a new
request.

Query and addressed recall use the same result structure. Detail controls
how much supporting material is shown. Distinguish source evidence from
claims, disclose inference, temporal applicability and conflicting evidence,
and keep uncalibrated scores internal. Addressed source reads report
processing as `pending`, `complete` or `failed`. Failed extraction leaves
the source available subject to authorization and withdrawal. No mandatory
polling or separate status tool is required.

## Durable withdrawal

A decision to withdraw support survives re-extraction and reindexing.
Preserve its reason and scope beyond the lifetime of a particular extracted
record. Every current read path, including quotations and source fallback,
must respect that decision. An ambiguous rematch cannot automatically
reinstate withdrawn support. Preserve unrelated claims, new independent
evidence and authorized historical audit.

## Identity, time and isolation

Accepted on 2026-12-13 (Q59–Q64). The
[contract](../superpowers/specs/2026-12-13-agent-memory-interface-design.md#selection-and-isolation)
governs both transports.

- Keep explicit identity evidence in capture. The [alias regression](../evals/ALIAS_BINDING_FOLLOWUP_2026-12-09.md#alias-and-attribute-retrieval-through-the-public-cli)
  needed an explicit binding even with zero extracted facts. Losing that
  signal would make removing resolve unsafe. A scoped, revocable assertion
  allows retrieval without granting an agent an irreversible entity merge.
- Keep a single range with a named time axis. Event, observation and
  recording can fall in different months. A validity interval alone cannot
  answer all three questions. Honor authorized explicit constraints first.
  Disclose derived constraints and preserve ambiguity when evidence runs out.
- Pin continuation order to prevent duplicates under concurrent writes.
  Pay the cost of bounded retained state or equivalent replay. Restart an
  unsafe continuation to protect withdrawals and access changes. Preserve
  [revision-bounded history](0083-revision-bounded-temporal-context.md).
- Capture procedural outcomes, including failures, with ordinary evidence.
  [TrajWiki, Table 8](https://arxiv.org/html/2608.00967v2) motivates testing
  retained trajectories against summaries. It establishes neither a server
  reasoning requirement nor permission to execute a recalled procedure.
- Preserve [local namespace selection](0038-one-active-namespace-per-server.md)
  and [HTTP storage binding](0053-explicit-http-storage-and-migration-composition.md).
  The [runtime pool](../../crates/memory-mcp/src/http/runtime/pool.rs)
  carries the registry binding into [SurrealDB storage](../../crates/memory-mcp/src/http/runtime/storage.rs).
  Project relevance can help distinguish names within one tenant. Treating
  project as a partition would hide legitimate cross-project evidence and
  duplicate the tenant boundary. Isolation is a product invariant.

The [walkthrough](../evals/AGENT_MEMORY_RESEARCH_2026-12-13.md#contract-walkthrough)
specifies local counterexamples. Research motivates the experiments. The
protocol choices remain subject to comparative qualification.

## Credential upgrade

Implementation in progress. The [HTTP principal](../../crates/memory-mcp/src/http/principal.rs)
carries explicit grants for both OIDC and API keys. [Scope middleware](../../crates/memory-mcp/src/http/middleware/auth.rs)
checks these grants, including the current `invalidate` tool and destructive app actions. Only the
candidate allows owner-authorized issuance of withdrawal grants. This
decision derives from the product authorization boundary and the
[issuance workflow](../../crates/memory-mcp/src/provisioning/api.rs).

The local process owner sets `MEMORY_MCP_STDIO_GRANTS` before startup.
An unset value preserves the existing trusted local profile. A configured
subset removes unauthorized routes before discovery and before task admission.
Mixed-permission app sessions require all grants locally. Unknown and empty
grants reject startup before storage initialization. This policy applies to
MCP invocations only. See [local setup](../../README.md).

The candidate HTTP catalog is the subset allowed by the current credential.
Filter only the per-request router clone so a restricted client cannot change
another client's view on a shared tenant runtime. Keep direct authorization
checks for calls made without discovery.

HTTP tasks require the originating operation's grant. Control extraction and
candidate remember tasks both require write, including for the result. The request
binds the durable adapter to a digest of tenant, account, credential kind and
key ID or keyed OIDC identity. Separate keys on one account must never coalesce
submissions, read each other's results or cancel each other's tasks. Credential
rotation with a new key ID requires a fresh submission. Operator tasks stay private.
The existing flexible tenant task parameters hold server-assigned ownership
outside client arguments. Drain tasks before upgrade. Rows without verified
ownership can finish internally but cannot be claimed by an MCP caller.
The candidate permits a retained terminal extraction result only for its
verified owner until expiry. It cannot dispatch new extractions. A single
extraction artifact cannot certify a batch. For remember, recover positions
from the request ledger under current authority. Register the leased task as
a [transaction dependency](https://surrealdb.com/docs/reference/query-language/statements/select#the-for-update-clause)
for each new receipt so a concurrent lease change or cancellation aborts the
write. A key binding covers the verifier and grants by digest. The grant list
itself remains in the control registry. Bind task reuse, retrieval and cancellation
to that digest as well. For OIDC, match the verified identity and the same
read/write permissions across token refreshes. A changed scope requires a
fresh submission. Keep the actor and retry key stable in the item ledger
so the worker rechecks references without duplicating committed observations.
The downgrade regression in `agent_authority` demonstrated that actor identity
alone exposed a stored receipt after the caller lost reference access.

Persist explicit grants per API key in the control registry. Migrate valid
legacy keys to existing read and write access only. Preserve expiry and
revocation. Missing grants after migration fail closed. An authenticated
account owner with recent authentication can explicitly issue withdrawal
rights only within account policy. A control session confers no data-plane
rights by itself. OIDC requires an explicit scope from the trusted issuer.
Revalidate authorization on replay and invalidate cached grants on revocation.
Document the credential change before cutover. Clients relying on legacy
invalidation need a new grant for withdrawal. Existing access to ingestion
cannot confer the new grant.

OIDC browser authentication requests `max_age=600` and requires the signed ID token's `auth_time`
to be present and within that window. The provider's time, not cookie creation time, becomes the
session's authentication time, including on invitation acceptance. Missing, stale, malformed or
future claims are refused. This follows [OpenID Connect Core](https://openid.net/specs/openid-connect-core-1_0.html#AuthRequest).
The provider must support this contract; deployments need synchronized clocks. The [isolated rehearsal](../operations/CREDENTIAL_ROTATION.md#isolated-oidc-rehearsal) exercises Keycloak across the registry upgrade. Repeat it with the deployed issuer before enabling policy.

Control migration `063_api_key_withdrawal_policy` adds optional `allow_retract` to
the per-account issuance fence. Only explicit true permits a withdrawal key.
Changing true to false or removing the decision revokes active withdrawal keys
in a [synchronous event](https://surrealdb.com/docs/reference/query-language/statements/define/event).
Revoking the entire credential avoids silently changing its meaning or reviving
it on later opt-in. Ordinary keys retain their grants. Both issuance paths
write the same record so concurrent policy changes conflict under
[snapshot isolation](https://surrealdb.com/docs/reference/query-language/statements/begin#isolation-level).
The control API rechecks the account and tenant by record ID with
[FOR UPDATE](https://surrealdb.com/docs/reference/query-language/statements/select#the-for-update-clause)
before using the current immutable plan version. A stale preflight cap may restrict
issuance further but cannot increase the current allowance. The migration enables no account by default. See the [runbook](../operations/CREDENTIAL_ROTATION.md#withdrawal-key-policy).

Verify with [the offline acceptance criteria](../operations/RESTORE_DRILL.md#offline-conversion-and-acceptance)
before enabling the candidate. A control upgrade can be required even when
the tenant data format is unchanged.

Control migration `060_api_key_grants` must run during a stop-the-world window: stop every old
server and producer before starting the upgraded control plane. It backfills only active,
unexpired legacy keys with read and write, and commits a marker in the same transaction so a
retry cannot grant a later key whose grants are missing. Missing grants fail closed. Existing
keys no longer authorize `invalidate`; ordinary key issuance excludes withdrawal by default.
The candidate account endpoint derives the owner solely from the authenticated
session, checks recent authentication on an explicit withdrawal request and
delegates the policy check to the fenced registry transaction. Local administrator
issuance cannot grant withdrawal. Deployment remains subject to qualification.

In v3.0.1 an authenticated account owner can replace the grants of an active
key after recent authentication. Sharing the issuance transaction's policy
fence prevents a concurrent opt-out from leaving withdrawal enabled.
A key version precondition prevents an outdated form from restoring removed
permissions. The unchanged verifier lets clients keep their existing secret.
See [account key operations](../operations/CREDENTIAL_ROTATION.md#change-permissions-without-rotating-an-account-key).

Before executing 060, the registry runner checks [the API key field metadata](https://surrealdb.com/docs/reference/query-language/statements/info)
under the migration lease. An existing grants field requires the committed marker,
even when the migration ledger still says applying or failed. Once the marker exists,
replaying 060 can finish the ledger without assigning rights to later keys.
If the field exists and the marker is absent, the runner cannot distinguish a crash
during schema setup from a damaged upgraded registry. Keep ingress closed, retain
the failed conversion destination for diagnosis, and repeat on a new
isolated restore of the verified pre-upgrade backup. Do not remove fields or invent
a marker. This recovery applies only before reopening to writes.

Control migration `061_oidc_auth_time_upgrade` also requires the old servers to be stopped. It
keeps legacy browser sessions but resets their unverified authentication time so sensitive actions
require a new provider login. The reset and one-time marker share a transaction; startup rejects a
missing marker and a replay does not reset sessions created after the upgrade. This follows the
[SurrealDB transaction model](https://surrealdb.com/docs/reference/query-language/statements/begin)
and changes no tenant memory data.

## Continuation lifetime and replica boundaries

A revision fixes knowledge time. It cannot reconstruct an earlier ordering
after a permission change or tell another replica that the issuing runtime
was evicted. The five-minute assembled-context cache also cannot represent
an exact snapshot. Rehydrate ordered references against the pinned revision
and current rights. Reject a changed membership digest before returning any
portion of the next page. Keep stdio state local to the bound runtime.

Each CLI invocation exits after one command. A process-local cursor would
therefore be unusable on the next call. Use the same encrypted handle store
in both CLI builds with the local principal in the selected database and
namespace. CLI exit leaves handles available until expiry or eviction.
An in-memory database cannot survive process exit. Make the existing
`chacha20poly1305` dependency unconditional so local builds can seal state
without enabling the HTTP stack. If random key or nonce generation fails,
return an error before writing the handle.

HTTP tenant schema 47 adds `074_recall_handles.surql` in the tenant namespace
on both provisioning and ready-tenant upgrade. It stores transient encrypted
selection state, an issuer ID and a tenant-scoped actor digest. A fresh random
key per handle remains with the client. The row ID uses its digest. Neither
the token nor stored plaintext contains recalled bodies or a search query.
This does not grant authority. The caller still needs a current read grant.

Use the database clock for [duration and expiry](https://surrealdb.com/docs/reference/query-language/functions/database-functions/duration).
A [transaction](https://surrealdb.com/docs/reference/query-language/statements/begin)
writes a shared admission record so concurrent replicas cannot both claim
the last slot. Enforce 64 entries per principal, 512 per tenant, and an
absolute 15-minute lifetime. Touching a handle affects eviction order only.
These are initial engineering limits pending qualification. Normal pool
eviction revokes the issuing generation outside the pool lock. After a
process crash or failed cleanup, other replicas can still validate unexpired
entries against current access. Expired entries cannot resume and are
collected at the next admission. No knowledge revision or outbox event is
created by these cache writes.

## Operator catalog and session ownership

The candidate keeps manual entity resolution and interactive review on a
separate server instance. Its only tools are `resolve`, `open_app` and
`app_command`. A process setting selects the catalog before MCP traffic.
There is no tool argument, URL or request header for switching catalogs.
The existing resolution adapter calls the Memory use case. App inspection
uses the existing resource views and current visibility checks.

A read/write agent credential alone must never authorize manual merges.
HTTP operator instances accept only explicitly listed API key IDs with
both read and write. Action-specific withdrawal checks still apply.
The browser operator identity list carries no data-plane privileges.
This keeps OIDC sign-in and ordinary key issuance independent of operator
access. Locally the process owner must opt in and retain all three grants.

A two-key regression demonstrated that a second key on the same account
could close the first key's session. Session state now includes the
opening actor digest inside the flexible payload. Check it in the storage
predicate on load, update and close, including the outbox transaction.
The tenant-wide quota remains shared. Unbound control sessions cannot
be claimed by operators. See [connection settings](../../README.md#candidate-operator-connections).
