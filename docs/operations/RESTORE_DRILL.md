# SurrealDB Restore Drill

This document covers the procedure for restoring from a SurrealDB
backup into a fresh deployment.

## Procedure

1. **Snapshot** the chosen remote SurrealDB deployment using its standard mechanism.

2. **Restore** into a fresh namespace pair (`control_restore`, `tenant_restore`).

3. **Boot** `memory_mcp_http` against the restored pair. The HTTP profile
   requires separate control and tenant bindings; use remote `ws://`/`wss://`
   targets or the documented non-production `surrealkv://` profile. The legacy
   `rocksdb://` alias is accepted but opens SurrealKV:
   ```bash
   SURREALDB_CONTROL_URL=wss://.../rpc \
   SURREALDB_CONTROL_USERNAME=... \
   SURREALDB_CONTROL_PASSWORD=... \
   SURREALDB_CONTROL_NAMESPACE=control_restore \
   SURREALDB_CONTROL_DB=registry_restore \
   SURREALDB_TENANT_URL=wss://.../rpc \
   SURREALDB_TENANT_USERNAME=... \
   SURREALDB_TENANT_PASSWORD=... \
   SURREALDB_TENANT_NAMESPACE=tenant_restore \
   SURREALDB_TENANT_DB=tenant_restore \
   MEMORY_MCP_HTTP_PUBLIC_BASE_URL=https://mcp.example.com \
   ALLOWED_HOSTS=mcp.example.com \
   ALLOWED_ORIGINS=https://mcp.example.com \
   MEMORY_MCP_API_KEY_PEPPER=... \
   MEMORY_MCP_HTTP_IDENTITY_INDEX_KEY=... \
   MEMORY_MCP_HTTP_SESSION_KEY=... \
   MEMORY_MCP_HTTP_OIDC_STATE_KEY=... \
   MEMORY_MCP_HTTP_OIDC_NONCE_KEY=... \
   MEMORY_MCP_HTTP_CSRF_KEY=... \
   MEMORY_MCP_HTTP_SIGNUP_MODE=invite_only \
   cargo run --locked --features streamable-http,control-plane --bin memory_mcp_http
   ```

4. **Provisioning workers** detect missing tenants; no resurrection of "deleted" Tenants is auto-attempted.

5. **Before opening ingress**, rotate:
   - API-key pepper (`MEMORY_MCP_API_KEY_PEPPER`; must be ≥ 32 bytes of secret material)
   - Root secret (`MEMORY_MCP_HTTP_SECRET_KEY`) when the deployment derives its secret slots from it: rotating it rotates every derived slot listed here at once
   - OIDC identity-index key (`MEMORY_MCP_HTTP_IDENTITY_INDEX_KEY`); require users to relink restored OIDC identities
   - Control Plane Session cookie/verifier key (`MEMORY_MCP_HTTP_SESSION_KEY`)
   - OIDC state and nonce keys (`MEMORY_MCP_HTTP_OIDC_STATE_KEY`, `MEMORY_MCP_HTTP_OIDC_NONCE_KEY`)
   - CSRF keys (`MEMORY_MCP_HTTP_CSRF_KEY`)

6. **Limitation**: Historical backups are immutable, so restored data may include data marked deleted before the snapshot. State this explicitly when communicating to stakeholders.

## Verification

After restore and rotation:
- Run the conformance suite: `cargo test -p memory_mcp --features streamable-http,control-plane,test-fixtures --test http_proto_conformance`
- Verify tenant isolation: `cargo test -p memory_mcp --features streamable-http,control-plane,test-fixtures --test http_isolation`
- Check that old API keys are rejected (pepper rotated)
- Confirm OIDC login requires re-linking

This drill applies only when a remote SurrealDB deployment is actually used.
For the one-time embedded v3-to-v4 conversion and rollback procedure, follow
[Upgrade to v1.40.0](../../README.md#upgrade-to-v1400). After restore, run the
conformance and isolation commands in the Verification section and record the
deployment, commit, and key-rotation result manually.

## Offline conversion and acceptance

The owner permits downtime in a scheduled maintenance window. No live dual
write or replication bridge is required. Quiesce every writer and prevent
automatic restart before taking the final backup. Verify locks and store
identity. Restore a separate copy and migrate it while keeping the original
and verified backup intact. Keep ingress closed through verification.

Preserve original sources, facts, claims, procedures, known dependencies,
aliases, edges, citations, revision history and withdrawals. Carry legacy
unknowns explicitly. Never infer old authority, independence or dates from
migration time. Keep legacy evidence searchable under existing access
rules. Rebuild derived indexes and caches separately. Re-extraction is a
separate comparative operation and cannot replace the original record.

Automate reconciliation of every original durable object and relationship
through its identity mapping. Require complete mapping, matching source
content hashes, zero unexplained changes, zero missing records or links,
zero reactivated withdrawals and zero access regressions against the
[approved credential mapping](../adr/0087-minimal-agent-memory-interface.md#credential-upgrade).
Explicitly report keys that need reissuance for withdrawal. Never silently
restore legacy invalidation authority.
Verify history, representative answers, interrupted recovery and a second no-op run.
Retain a verification report without raw memory content.

On failure before reopening, keep the converted copy for diagnosis and
return to the untouched original with its compatible binary. After reopening,
a stale backup alone cannot preserve newly acknowledged writes. Fence
writers again and require recovery of those writes before any rollback.

### Storage inventory and release decision

For stdio record the configured store, Active Namespace and database for
each installation. For HTTP reconcile the control registry with the storage
inventory in both directions. Preserve every tenant's SurrealDB namespace
and database binding, lifecycle state and access policy. Include cold and
suspended tenants. Resolve any in-flight provisioning or deletion under
its existing lifecycle rules before conversion. Never reactivate a deleted
tenant. Block on unknown, duplicate, missing or mismatched bindings. Check
the control catalog separately from each tenant catalog under
[ADR-0053](../adr/0053-explicit-http-storage-and-migration-composition.md).
Run maintenance outside request processing.

Reconcile each binding independently, including legitimately empty stores.
An aggregate count cannot detect swapped tenants. Verify secret-free
per-binding manifests against the restored copy before conversion and the
mapped copy after conversion. Exercise identical identifiers in different
namespaces, binding changes and interrupted conversion on fixtures. Drain
or durably account for queued jobs before switching binaries. Reopen only
after registry and data stores agree, old writers are fenced and the
post-reopen recovery path has passed rehearsal. If lossless downgrade is
unavailable, preserve the new store and recover forward after the first
new write. Never silently fall back to the old store.

### Historical rehearsal

On 2026-12-14 the candidate at `f66a85ce` passed an isolated rehearsal on a
2026-11-29 backup using SurrealDB 4.1.0. All 45 files matched the cold copy
by SHA-256. A separate verification returned `full_restore` and a repeat
conversion produced the same manifest. Automatic recall sampled 16 sources
in one binding. Three legacy keys needed explicit issuance for withdrawal.
Repeat the drill on the final release artifact and a fresh consistent backup.

## Automatic offline preparation

Use `agent-upgrade prepare` for the v3 application format. This is a
planned maintenance operation. The disaster recovery and credential rotation
policy above applies to a separate incident recovery. The [manual commands](#offline-primary-inspection-for-the-agent-memory-candidate)
below remain useful for diagnosis, independent verification and recovery.

1. Schedule downtime. Disable automatic restarts, stop all application writers,
   workers, hooks and imports. For standalone SurrealKV, stop SurrealDB cleanly.
   Keep the compatible binary, an independent consistent backup and any trusted
   pre-window inventory. Compare that inventory against the restored input.
2. Select the exact namespace and database. For HTTP load the normal service
   configuration and set `SURREALDB_CONTROL_URL` and `SURREALDB_TENANT_URL`
   to `surrealkv://` paths of the stopped stores. Use the same path for a
   shared engine. Preserve both namespace/database bindings. No remote URL
   or in-memory target can be a preparation input. Disable v3 engine upgrades.
3. Choose a new directory outside all stores, with an existing private parent.
   Budget for four full copies plus one more if HTTP grants need upgrading,
   with headroom for indexes and the engine log. Keep all reports private.
   Place logs outside the input and destination. Use one profile per run.

```sh
umask 077
export MEMORY_LOG_FORMAT=json RUST_LOG=info
# Primary
MEMORY_LOG_FILE=/drill/primary.ndjson memory_mcp agent-upgrade prepare \
  --source /drill/primary --namespace main --database memory \
  --destination /drill/primary-run

# HTTP
MEMORY_LOG_FILE=/drill/http.ndjson memory_mcp_http agent-upgrade prepare \
  --destination /drill/http-run
```

The process locks the inputs, creates and hashes `backup/`, restores it into
`restored/` and verifies `before.json`. HTTP applies only the authorized
060–063 transition when needed, verifies `prepared/` and saves `prepared.json`.
The original store and `backup/` stay closed to the database engine.
Rehearsal and conversion each use a fresh copy. Each pass checks idempotence,
reconciles protected rows and mappings, closes the engine and verifies the
reopened inventory. Independent copies can generate different new public IDs.
Compare each copy to its own report.

Preparation also runs bounded addressed reads through `RecallPages` in
each binding without network calls, background jobs or persistent handles.
It checks visible text prefixes and IDs, denial for restricted records and
explicit time boundaries for versioned and unversioned evidence. The sample
covers up to eight records per tag group per binding. `recall_checked` counts
sampled sources, including expected denials. Zero indicates no eligible
sample, for example in an empty store. Inspect unexpected zero counts.
The full object reconciliation runs independently of this sample.

| Outcome | Action |
| --- | --- |
| `READY` | Require exit zero, a `ready.json` matching stdout and a verified `converted.json` manifest. Check the binding count and `withdrawal_reissue_count`. For HTTP, the protected `before.json` lists key fingerprints. Never grant withdrawal implicitly. |
| `RESUMABLE` | A mapping transaction failed during conversion or resume. Preserve the journal and fix the fault. The explicit `resume` command validates the original inputs again. |
| `BLOCKED` or missing terminal event | Keep traffic closed. Inspect the [last phase and reason](LOGGING.md#offline-upgrade-events). Preserve this run and use a new directory for another full preparation. A failed rehearsal never qualifies its copy. |

For primary recovery use `--source /drill/primary-run/backup`,
`--manifest /drill/primary-run/before.json` and `--destination /drill/primary-run/converted`
with the same namespace and database. For HTTP point both storage URLs at
`prepared/` with `prepared.json` when that grant step succeeded, otherwise
use `restored/` with `before.json`. For split engines use the `control/`
and `tenants/` children of the selected directory. Run `agent-upgrade resume`
against `converted/`, save its stdout separately and verify that result.
A successful manual resume completes conversion only. Repeat preparation
in a new directory for a fresh automatic readiness decision.

Only `converted/` is a deployment candidate. Before switching, recheck the
protected manifest, derived indexes, representative answers, effective grants
and the actual deployment transport. Keep the original and backup isolated.
Preparation never changes service configuration or starts or stops services.
See [WebSocket reopening](#reopen-a-websocket-deployment-backed-by-standalone-surrealkv)
and [forward recovery after writes](#recover-after-opening-the-websocket-target-for-writes).

## Offline primary inspection for the agent memory candidate

Use a stopped, disposable SurrealKV 4 primary fixture. Keep the original and a
verified backup separately. Stop writers and disable automatic restart. Use a
private destination parent outside the source, with space for a full copy.
The destination itself must be absent. Pass the original namespace and database.
The operator command uses the existing embedded root credentials from
`SURREALDB_USERNAME` and `SURREALDB_PASSWORD`. Never pass secrets as arguments.

```sh
memory_mcp agent-upgrade inspect \
  --source /drill/primary --destination /drill/inspection \
  --namespace main --database memory
```

The command acquires the existing source lock, copies the directory and
compares physical SHA-256 fingerprints before opening only the copy.
Links and special files are unsupported. The working directory contains
private data, even on failure. Preserve failed copies for diagnosis with
the same access restrictions as the source. Use a fresh destination on retry.

The JSON report identifies the binding and source fingerprint and counts
applied, unfinished and missing migration scripts. A zero missing count
alone cannot certify a compatible schema, successful data reconciliation
or a safe cutover. This command does not run migrations, reconcile a remote
deployment or open ingress. Follow the [offline acceptance criteria](#offline-conversion-and-acceptance)
before considering release.

### Verify the inspected copy before conversion

Save the inspection JSON as a trusted, access-restricted file outside both
stores. Keep writers stopped. Use the same binary and the same binding.

```sh
memory_mcp agent-upgrade verify \
  --source /drill/primary --destination /drill/inspection \
  --namespace main --database memory --manifest /drill/inspection.json
```

Verification rechecks the physical source fingerprint under the store lock.
It scans the selected database on the copy in bounded native record ranges,
including empty tables. Each record contributes its complete typed CBOR v2
value, including its ID, link endpoints and any policy fields, to a SHA-256
digest. The manifest contains the aggregate digest, not individual records.
See the [SurrealDB SELECT range documentation](https://surrealdb.com/docs/reference/query-language/statements/select).

Exit zero means the binding, original fingerprint, migration counts and
logical inventory agree with the trusted report. A changed input requires
a new inspection. A mismatched copy must stay offline. This compares current
records before transformation. It does not check historical engine versions,
schema definitions, external registry grants or the correctness of a later
identity mapping.

### Rehearse an embedded primary upgrade

Use another new directory, with all writers still stopped.

```sh
memory_mcp agent-upgrade rehearse \
  --source /drill/primary --destination /drill/rehearsal \
  --namespace main --database memory
```

The same copy checks apply. The rehearsal rejects an absent or unfinished
memory ledger. It runs required v4 maintenance on the copy, checks startup
readiness, and assigns missing public IDs to historical episodes and claims.
Before finalization the primary and every HTTP tenant use the same
[SurrealQL selection checks](https://surrealdb.com/docs/reference/query-language/statements/select).
Each claim must match one fact on the same episode. Both ends of each claim
relation and source dependency must resolve. Each item must have a request
and exactly one outcome. Every stored receipt and any retained pre-cutover enrichment job
must resolve to an existing source. A broken link stops conversion even
when all original row hashes match. Keep the original offline and investigate
the discrepancy before another attempt. Never delete the affected records
to force the check through.

Existing mappings must survive unchanged. Partly populated tables may gain
journaled identities as described [below](#separate-derived-data-from-identity-reconciliation).

A second pass must produce the same complete inventory. The command closes
and reopens the copy and compares it again. Keep its JSON report separate
from the inspection report. Use the rehearsal report to verify the rehearsed
copy. The original source must still match its physical fingerprint.
This isolated rehearsal does not authorize replacing a live store.

### Convert and resume an isolated embedded primary

Keep the original offline and the **inspect** report protected outside both stores.
After a successful rehearsal, choose a fresh target. Never point clients at that target
until the remaining reconciliation, restore and release gates pass.

```sh
memory_mcp agent-upgrade convert --source /drill/primary --destination /drill/converted \
  --namespace main --database memory --manifest /drill/inspect.json > /drill/converted.json
```

If mapping was interrupted, use the same arguments with `resume` in place of
`convert`. Keep the original inspect report. The temporary database journal
pins the binding, original inventory, source fingerprint and schema versions.
Both primary and HTTP journals pin the ordered migration names, SQL bytes
and migration embedding dimension. Rehearse again on a fresh isolated copy
if any of them change. Each 128-row page commits its mappings, last key and ordered public-ID digest
together. Resume scans from the start to validate earlier digests before
extending the mapping. Normal startup refuses an unfinished journal.
A failed physical copy, ambiguous DDL, mismatched digest, or missing journal
requires a fresh isolated copy after investigating the failure. Do not edit
the journal or bypass the startup check.

After both mapping passes agree the converter removes its temporary journal
and checks the reopened inventory. Require a successful exit before using its
report. Verify the destination with `--manifest /drill/converted.json`.
These commands cover one embedded binding. They do not switch live services
or reconcile a remote tenant fleet.

### Embedded recovery boundary

Both rehearsal and conversion clear ephemeral recall handles on the isolated
copy after reconciliation. Reopening must match the expected inventory
minus those handles and the temporary journal. Keep receipt and quota state.
Clients should restart expired reads and retry uncertain writes with the
original idempotency key and unchanged input.

* Before reopening, quarantine a failed target. Verify the untouched original
  against its protected inspection and backup. Restore its original binding
  and compatible binary while writers remain fenced.
* After the first acknowledged write, fence again. Preserve the current
  store and create a fresh inspection and verified isolated recovery copy
  from that stopped store. Validate pre-switch and newly acknowledged IDs
  under their original policies. An old backup cannot prove this. If the
  current store is unreadable or any receipt is missing, keep ingress closed
  until another recovery source covers the gap.

### Inspect restored HTTP bindings

Point the HTTP control and tenant configuration at a **dedicated, isolated
restore**, with provisioning, deletion, workers and user traffic stopped.
Use privileged access to the restored catalogs. Do not enable automatic v3
engine upgrades. Run `memory_mcp_http agent-upgrade inspect` and protect its
JSON output. Repeat on the separately restored backup and compare both the
registry and individual binding fingerprints before changing schemas.

The command does not start listeners, migrate schemas or acquire tenant
leases. It checks catalog membership before selecting each database.
Ready and suspended tenants must each own one namespace and one database
and have a registry schema version in the binary’s supported replica range.
Purged tenants must be absent. Unresolved lifecycle states, duplicate or
unregistered bindings and unfinished ledgers block the drill. The empty
SurrealDB default main/main and configured startup probe are allowed only
without tables. Tenant IDs and database names are hashed together. Record
hashes cover the entire bound database, including grants in the control
registry. A matching inventory does not establish that a grant transition
is authorized or that recovery after opening for writes has passed.

Use the protected baseline from the stopped source on the isolated HTTP restore.

```sh
memory_mcp_http agent-upgrade verify --manifest /drill/http-before.json
```

Require `verified=full_restore`. If `grant_upgrade.current_catalog` is false
and only control migrations 060–063 are outstanding, prepare a new embedded
copy with the original restore still selected. Keep the two JSON files
outside every store.

```sh
memory_mcp_http agent-upgrade upgrade-grants --manifest /drill/http-before.json \
  --destination /drill/prepared > /drill/prepared.json
# Select /drill/prepared in the HTTP storage configuration before verifying.
# For split stores select its control and tenants subdirectories respectively.
memory_mcp_http agent-upgrade verify-grants --manifest /drill/http-before.json
memory_mcp_http agent-upgrade verify --manifest /drill/prepared.json
```

The command checks the copied baseline before applying registry migrations.
It reopens the copy and verifies the authorized transition before emitting
the next manifest. No HTTP listeners, issuers or tenant workers start.
After a failure retain the failed copy for investigation and repeat from
the verified original into a fresh destination. If the registry is already
current, skip preparation and keep the original restore and manifest.

Require `verified=api_key_grants` and `verified=full_restore` on the prepared
copy. Use this copy and **prepared.json** in place of **http-before.json**
for all tenant rehearsal, conversion and resume commands below. Retain the
original backup and both manifests for pre-write rollback. The credential
check follows [ADR-0087](../adr/0087-minimal-agent-memory-interface.md#credential-upgrade).

Policy `060-063-credentials-v2` permits adding read and write to active, unexpired
pre-060 keys only. It pins the other credential fields, including owner,
verifier, version, status and expiry. A registry already past 060 permits
no credential changes. An expiry crossing the inspection window may cause
a mismatch. Investigate and repeat from a fresh baseline with writers stopped.

The target must have the complete current registry ledger. If migration
061 was pending, the only allowed session change is its exact reset of
`auth_time` to the Unix epoch. Already migrated sessions must be unchanged.
Migration 062 may add an empty authority table. Migration 063 grants no
account permission. Tenant reports and other protected registry records
must match. Reinspect the original if the baseline predates this policy.

For clients that need withdrawal, compare SHA-256 of the opaque key ID
(UTF-8 without a newline) with `grant_upgrade.withdrawal_reissue` in the
pre-060 inspection. Never use the secret for this lookup. The fingerprints
identify eligible legacy clients requiring explicit reissuance to withdraw.
The command neither issues credentials nor authorizes withdrawal. Complete
the separate checks for account policy, OIDC, tenant data and queued work.

### Rehearse embedded HTTP stores

For a stopped installation with the registry and tenant namespaces on a shared or split
SurrealKV engine, first inspect the isolated restore as above. With the same
configuration and the current control schema, run

```sh
memory_mcp_http agent-upgrade rehearse --manifest /drill/http-before.json \
  --destination /drill/http-rehearsal > /drill/http-after.json
```

Choose a new directory outside both original stores. For shared storage,
the destination is the converted database. For split storage, configure
the registry at `<destination>/control` and tenants at `<destination>/tenants`.
Keep these directories together for verification, resume and rollback.
The command locks each source and opens only the private copies. It compares all bindings,
checks every eligible namespace before tenant DDL, applies HTTP migrations,
maps public identities twice and retires handles. It rejects registry changes,
including lifecycle changes, and checks each tenant digest after reopening.
A failed rehearsal requires another fresh copy. The command refuses remote
engines. It does not update the control schema or switch traffic.

For the final **isolated** conversion choose a different, new destination
and use `agent-upgrade convert` with the same inspection manifest.
Rehearsal and conversion share the same implementation. The registry journal
blocks normal HTTP startup until every tenant is reconciled. Tenant mapping
pages commit with their own checkpoints. The registry records expected final
digests before any tenant drops its journal, allowing recovery between tenants.

After interruption during mapping or finalization, leave all writers stopped
and run `agent-upgrade resume` with the identical source configuration,
manifest and destination. Changed input, a mismatched catalog or an
incomplete schema operation without a mapping checkpoint requires investigation
and a fresh isolated copy. Never remove the fence manually. Keep the report
from a successful run and run `agent-upgrade verify` against the converted
configuration with that report before considering a switch.

### Check access to restored observations

After verification, clone the converted store again for the runtime check.
Opening a tenant may advance its registry version and recall persists handles.
Keep the verified baseline offline. Use the same namespace binding, disable
external providers and exercise current addressed recall with a known policy.
Check visible IDs and text against the source in memory. Confirm that restricted
IDs stay hidden, including when a source has many conflicts. For sources without
a creation revision, check that current recall reports incomplete history and
does not invent a recording time. Check historical reads separately against
known revision boundaries. Record only aggregate results. A matching manifest
alone cannot show that the application can retrieve the restored sources.

### Reopen a WebSocket deployment backed by standalone SurrealKV

The tested path uses the [SurrealKV disk engine](https://surrealdb.com/docs/reference/cli/db/commands/start)
on SurrealDB 4.1.0. Obtain a protected inspection over WebSocket with
application writers fenced. Stop the database cleanly, retain the original
offline and restore the consistent backup into a separate directory.
Set both HTTP storage URLs to the corresponding restored `surrealkv://`
paths with unchanged namespace and database names. Run the embedded
conversion above against the protected report. A WebSocket URL is never
a writable conversion destination.

Start an isolated server of the same version on the converted directory.
With application traffic still blocked, run HTTP `agent-upgrade verify`
over WebSocket against the converted report. To rehearse rollback before
any new writes, stop the isolated server, reopen the original with its
compatible server and verify against the pre-conversion report. The focused
Docker test `remote_surrealkv_restore_reopens_converted_and_original_stores`
exercises this boundary on disposable data. It does not qualify a backup
provider, distributed storage, hosted services or post-write rollback.

During conversion the revision clock must match the unique, contiguous
knowledge ledger from revision 1 through its latest revision, including
the final timestamp. A zero clock with no revision rows is valid for an
older store. A gap requires investigation against the backup. Never
renumber records or synthesize missing history.

### Recover after opening the WebSocket target for writes

Fence every writer again. Take and retain a **new** inspection and backup
of the current store including the acknowledged writes. Stop the standalone
server, recover forward into a third isolated directory using that current
baseline and verify over WebSocket before any retry. Replay uncertain
requests with the same actor, keys and input. Compare both pre-window and
post-window public IDs and source contents. If either is missing, keep
traffic stopped. Never select the pre-window backup alone.

The Docker scenario `remote_forward_recovery_keeps_both_keyed_receipts`
uses the memory write use case with a controlled actor on a ready tenant
over WebSocket. It checks both IDs and precisely two source rows after
recovery. HTTP authentication and real backup media require separate drills.

### Separate derived data from identity reconciliation

On the isolated restore, let [catalog maintenance](REEMBED_COORDINATION.md)
finish the required SurrealDB index rebuilds and verify their definitions and
build status. The primary and HTTP tenant paths share the managed memory
index list. Resolve an ambiguous build before mapping. Never start a second
rebuild just because the first submitter disconnected.

Conversion hashes typed records in record-key order, including link endpoints
and access fields. It verifies source and claim identities, including the
episode, subject and comparison key of each withdrawn assertion.
For a mixed store with some public IDs already present,
the same page transaction records the keys of newly created identities.
Reconciliation excludes only these additions when recomputing the original
mapping digest. It compares all mappings on the second pass and reopen.
A changed original ID, withdrawal or projection blocks promotion.
Never truncate a mapping table.

After verification, exercise representative source lookups, history, tag
restrictions and withdrawn IDs before opening traffic. Run any required
provider-specific reembedding separately under its own recovery procedure.
Neither re-extraction nor regenerated vectors are evidence of original facts.

### Observation metadata cutover

For [ADR-0091](../adr/0091-observation-mentions.md), use a disposable
embedded store and two CLI binaries with the same namespace and database.
Keep the cursor key and store identity intact. Stop each process before
opening the store with the next binary.

1. With the old binary, store a long Unicode observation with an idempotency
   key. Read by ID and save the first cursor, snapshot and receipt privately.
   Copy the closed store. Resume once to obtain a reference page.
2. With the new binary, resume the original cursor. Compare items and source
   offset with the reference. Reopen the original snapshot and compare text.
   Replay the original write and compare the public ID. Store a second source.
3. Reopen with the old binary. Confirm the second source is readable with
   `unversioned_processing`. Separately open the closed backup with the old
   binary and compare the first source. This only tests embedded storage.
   Keep the tenant restore and write reconciliation checks above.

This drill passed locally on 2026-12-14 with builds from `2bb8a012`
and `e66e86e8` using SurrealKV, regex NER and embeddings disabled.
