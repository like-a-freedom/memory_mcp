# Local administrator runbook

## 1. Scope and status

Use local sign-in to administer clients and issue API keys without an
identity provider. The same deployment can also accept OIDC. A browser
session manages clients. A client uses its own key at `POST /mcp`.

[Configure](#3-deployment-configuration) · [Create an administrator](#4-first-administrator-create-and-activate) ·
[Recover access](#5-recovery) · [Manage clients](#6-client-and-key-administration) ·
[Restore](#10-backups-restore-and-the-embedded-cli-caveat) · [Evidence](#13-verification-matrix)

## 2. Prerequisites and exact commands

Use the [HTTP deployment guide](../../README.md#remote-deployment) for
Compose, listener settings and storage. Build both binaries with
`streamable-http` for a local rehearsal.

```sh
cargo gc build -p memory_mcp --features streamable-http --locked \
  --bin memory_mcp --bin memory_mcp_http
```

Use the same control registry, browser methods and effective keys for
the CLI and server. An embedded directory can have only one process
owner. Follow §10 before running an admin command on a file-backed store.

### 2.1 Check the deployment

In a disposable deployment, check the following sequence. Use
[HTTP validation](HTTP_RELEASE_GATE.md) for the automated coverage.

1. Create an administrator. The activation URL and single-use code are
   separate fields. Keep the code out of logs.
2. Check `GET /api/v1/auth/config` for `local`. Activate and log in over
   HTTPS. Verify the session at `GET /api/v1/admin/session`.
3. Create a client. Follow the returned location until the tenant is
   `ready`. The initial `202` acknowledges a reservation.
4. Issue a test key. Verify it lists the expected tools on `POST /mcp`.
   A missing key and a revoked key must both fail authentication.
5. Check wrong-origin and missing-CSRF refusals. Verify that recovery
   invalidates the old session.

### 2.2 Packaged UI

The Docker build compiles the Dioxus console and embeds the checked bundle
in `memory_mcp_http`. The [packaging guide](../../README.md#control-plane-ui-asset-packaging)
describes the build inputs. The Docker job checks assets, routing and the
content security policy. To exercise browser interactions, use the
[separate browser tests](../../crates/ui/tests/api_keys.browser.mjs)
with the pinned Dioxus CLI, Playwright and Chromium.

```sh
# Use the same shell and $bundle as in the packaging guide.
node crates/ui/tests/api_keys.browser.mjs "$bundle/public"
```

Check the one-time key dialog, focus, keyboard dismissal, narrow layouts
and session expiry. For earlier console failures and the browser evidence,
see the [versioned diagnostic record](https://github.com/like-a-freedom/memory_mcp/blob/996de070cbb5353283686751e8b73befa8873bc6/docs/operations/LOCAL_ADMIN.md#26-packaged-ui).

## 3. Deployment configuration

### 3.1 Environment variables read for local mode

Choose `MEMORY_MCP_HTTP_AUTH_METHODS` explicitly. The server defaults
to `oidc`. The repository's [Compose file](../../docker-compose.yml)
defaults to `local`. The older `MEMORY_MCP_HTTP_AUTH_MODE` accepts one
method. Conflicting settings fail startup.

| Method set | Configuration |
| --- | --- |
| `local` | Supply the local plan version and all seven limits in §3.3. Omit OIDC settings and provider-specific keys. Signup defaults to `invite_only`. `open` is rejected |
| `local,oidc` | Supply the local plan settings and the OIDC issuer and client ID. Use the same keys and control registry on every replica |
| `oidc` | Local routes and local administrator creation are unavailable. Follow the [provider configuration](../../README.md#browser-authentication-methods) |

For a local administrator deployment, check these settings against the
[loader](../../crates/memory-mcp/src/http/config/types.rs) and
[validator](../../crates/memory-mcp/src/http/config/validate.rs).

| Setting | Contract |
| --- | --- |
| `MEMORY_MCP_HTTP_PUBLIC_BASE_URL` | HTTPS. Plain HTTP is accepted only on loopback for development |
| `ALLOWED_HOSTS`, `ALLOWED_ORIGINS` | Supply the public host including its port and the exact browser origin. Local mutations require a matching origin |
| `SURREALDB_CONTROL_{URL,USERNAME,PASSWORD,DB,NAMESPACE}` | Control registry, including local administrator records |
| `SURREALDB_TENANT_{URL,USERNAME,PASSWORD,DB,NAMESPACE}` | Tenant storage with a distinct namespace and database binding |
| `MEMORY_MCP_HTTP_LOCAL_DEFAULT_PLAN_VERSION` | Positive `u32`. The same version must carry the same limits on each replica |
| `MEMORY_MCP_HTTP_SECRET_KEY` | Optional protected root secret of at least 32 bytes. Derives missing keys and the API pepper. Explicit settings take precedence |

Without a root secret, supply `MEMORY_MCP_API_KEY_PEPPER` (at least
32 bytes), `MEMORY_MCP_HTTP_SESSION_KEY` and `MEMORY_MCP_HTTP_CSRF_KEY`
(each 64 hex characters). See §9 before changing any key.

With `oidc` enabled, configure `MEMORY_MCP_HTTP_OIDC_ISSUER` and
`MEMORY_MCP_HTTP_OIDC_CLIENT_ID`. The audience defaults to the client ID,
the redirect URI to the public base URL's `/auth/oidc/callback` and the
algorithm to `auto`. Signup defaults to `invite_only`. Operator identities
enable the corresponding administrative access.

The three OIDC-specific slots are `MEMORY_MCP_HTTP_IDENTITY_INDEX_KEY`,
`MEMORY_MCP_HTTP_OIDC_STATE_KEY` and `MEMORY_MCP_HTTP_OIDC_NONCE_KEY`.
With `oidc` enabled, supply each explicitly or derive it from the root.
With `local` alone, **leave all three unset**. The loader derives them
from the root when present, otherwise from the session key. Supplying
them explicitly in local-only mode fails startup.

### 3.2 HTTPS and cookies

Local browser auth runs over TLS. The `__Host-` cookie prefix requires `Secure`,
`Path=/`, and no `Domain`, which browsers only accept over HTTPS (localhost is
the usual exception). Cookie attributes issued by
`crates/memory-mcp/src/control/local_admin/handlers.rs` and
`.../csrf.rs`:

| Cookie | Attributes |
|---|---|
| `__Host-memory_mcp_admin_preauth` | `Path=/; Secure; HttpOnly; SameSite=Strict; Max-Age=300` |
| `__Host-memory_mcp_admin` | `Path=/; Secure; HttpOnly; SameSite=Strict` (no `Max-Age` on login; `Max-Age=<remaining absolute lifetime>` on reauth; `Max-Age=0` on logout) |

There is no insecure-cookie switch. TLS may terminate at a trusted proxy, but
the proxy must overwrite `Host` and must not expose the private listener
directly. A request that presents the same cookie name twice is rejected
outright (`403`) rather than resolved by "first wins".

### 3.3 The seven plan limits and the default plan

All seven are read by `load_signup_plan_limits`; if any is set, all must be set,
otherwise startup fails. Local mode requires them explicitly — there is no
fallback to `PlanLimits::default()`.

| Variable |
|---|
| `MEMORY_MCP_HTTP_MAX_INGESTED_BYTES` |
| `MEMORY_MCP_HTTP_MAX_EPISODE_COUNT` |
| `MEMORY_MCP_HTTP_INGEST_PER_MINUTE` |
| `MEMORY_MCP_HTTP_MAX_OPEN_APP_SESSIONS` |
| `MEMORY_MCP_HTTP_MAX_ACTIVE_API_KEYS` |
| `MEMORY_MCP_HTTP_PER_TENANT_REQUEST_CONCURRENCY` |
| `MEMORY_MCP_HTTP_EXTRACTION_CONCURRENCY` |

At startup (`HttpState::assemble`, `crates/memory-mcp/src/http.rs`) the server
ensures a plan with version `MEMORY_MCP_HTTP_LOCAL_DEFAULT_PLAN_VERSION` and
exactly these limits (`ensure_local_plan`). Lookup is by globally unique version:
a stored plan at that version with a different limit set fails startup with
`plan_limit_mismatch`. The version-1 `free` plan is ensured **only** when `oidc`
is in the method set — a `local`-only deployment publishes no `free` plan at all,
so it no longer has to keep the two limit sets identical. `MEMORY_MCP_HTTP_MAX_ACTIVE_API_KEYS`
is the per-client key cap enforced at issuance (§6).

### 3.4 Check startup

Read `GET /api/v1/auth/config` and compare its methods with the deployment
configuration. If the server refuses startup, check for disabled-method
settings, mismatched key fingerprints and an existing plan version with
different limits. See [OIDC outages](#oidc-outages) for provider failures.

### 3.5 Browser-auth policy record and key material

Each replica reconciles the entire configured method set against the
durable `browser_auth_policy` row. The row contains key fingerprints and
a policy epoch. A key mismatch or an implicit method removal blocks
startup. Use [the removal procedure](#removing-the-local-method-sso-only)
to narrow the set. [ADR-0057](../adr/0057-additive-browser-auth-methods.md)
describes how the methods coexist.

Migration 047 introduced `browser_policy_epoch` on control-plane sessions.
A missing or stale epoch requires a fresh login. Data-plane API keys have
a separate lifecycle.

## 4. First administrator: create and activate

### 4.1 CLI contract

Use the `memory_mcp` binary built with `streamable-http`. The
[admin CLI](../../crates/memory-mcp/src/cli/admin_config.rs) connects only
to the control registry. It needs no tenant storage, plan limits, model
workers or OIDC discovery.

* Supply all five `SURREALDB_CONTROL_*` values from §3.1. Use the same
  session and CSRF keys or root secret as the server.
* Set `MEMORY_MCP_HTTP_AUTH_METHODS` to include `local` for `create` and
  `recover`. With `auth-methods remove`, supply the target set and operator
  identity settings as described in §5.
* Set `MEMORY_MCP_HTTP_PUBLIC_BASE_URL` for the activation link. The CLI
  defaults to `https://localhost`. For a remote database upgrade review
  [index maintenance](../../README.md#remote-servers-and-v4-index-maintenance)
  before enabling a rebuild.

Create the first administrator from the operator shell.

```bash
memory_mcp admin create --username ops.one
```

Exact response shape on stdout (one pretty-printed JSON object; keys are pinned
by `tests/local_admin_cli.rs`):

```json
{
  "admin_id": "adm_<32 lowercase hex>",
  "username": "ops.one",
  "code": "<64 lowercase hex>",
  "expires_at": "<RFC 3339>",
  "activation_url": "https://<public-base-url>/admin/activate"
}
```

- `activation_url` is a **fixed** path and never embeds the code; the operator
  must convey the code separately.
- The code is 15-minute material (see §4.3) delivered exactly once on stdout.
  It is never echoed to stderr and must not be captured into CI artifacts. If it
  is lost, run `admin recover`.
- The durable row holds only an **HMAC verifier** derived from the code under
  the session key with a fixed purpose label (`challenge_verifier`). The raw
  code is never written to `local_admin_challenge`, so reading the registry — or
  restoring a backup of it — cannot redeem a live activation or reset code
  inside its 15-minute window. The derivation and migration `047` shipped
  together, so no deployment holds a pre-derivation row.
- Running `create` twice for the same username does not mint a second code: the
  durable transaction rejects a repeated `activate` issue for any existing
  administrator (`admin_already_exists` → conflict). To replace lost or expired
  material, use `recover`.
- The record created is `state = pending_activation`,
  `credential_generation = 1`, and an audit row with `actor_kind='cli'`,
  `actor_id='local_admin_cli'`.

Username and password rules (`service/local_admin/policy.rs`):

| Field | Rule |
|---|---|
| Username | ASCII, `[a-z0-9][a-z0-9._-]{2,63}` (3–64 chars). Outer ASCII whitespace trimmed and ASCII case-folded to lowercase before validation. No Unicode lookalikes or aliases |
| Password | 15–128 Unicode scalar values, at most 1024 UTF-8 bytes, no NUL. Not trimmed, not normalized, no character-class rules; paste and password managers are fine |

The server stores only an Argon2id PHC hash: version 19, `m=19456 KiB, t=2, p=1`,
32-byte output, independent 16-byte random salt per hash. Hashing runs on
`spawn_blocking` with a per-process semaphore of 2 running jobs, at most 8
queued, and a 2-second admission timeout (exhaustion → `503`). Stored PHC
parameters must equal the production set (version 19, `m=19456`, `t=2`,
`p=1`); anything else is refused before any expensive work;
corrupt or foreign hashes fail closed as invalid credentials.

### 4.2 Activation over the browser

Open `/admin/activate` from the CLI output. A development build without
a UI bundle can return 404 for this page. In that case check the [UI
build](#22-packaged-ui). The browser uses this sequence, covered by
`activation_login_session_roundtrip`.

1. `GET /api/v1/auth/local/csrf` → `200 {"csrf_token": "<hex>"}` and sets the
   pre-auth cookie. The pre-auth cookie carries no identity.
2. `POST /api/v1/auth/local/challenge` with `{"code": "...", "kind": "activate"}`
   → `200 {"username": "ops.one", "expires_at": "<RFC 3339>"}`. This validates
   without consuming. Every invalid, expired, used, wrong-kind, or malformed code
   returns the identical `400 invalid_challenge`. The `activate`/`reset` request
   DTOs accept only `code` and `password` (unknown fields are rejected), so a
   browser cannot substitute a different username — the reserved name is
   server-side state.
3. `POST /api/v1/auth/local/activate` with `{"code": "...", "password": "..."}`
   → `204`, **no session**. Atomically: the challenge is consumed, siblings and
   all of that administrator's sessions are revoked, the password hash is set,
   the state becomes `active`, and `credential_generation` increments. Two
   concurrent submissions yield exactly one success.
4. Login: `POST /api/v1/auth/local/login` with `{"username": "...", "password": "..."}`
   → `204` plus the session cookie; the pre-auth cookie is cleared in the same
   response.

Every public POST requires all three of: a present `Origin` exactly matching
`ALLOWED_ORIGINS`, the pre-auth cookie, and the matching `X-CSRF-Token` header.
`Content-Type` must be `application/json` (parameters such as `; charset=utf-8`
are accepted); any other type is `415 unsupported_media_type`. Bodies are capped
at 16 KiB (`413 payload_too_large` beyond that). Malformed JSON is
`400 bad_request`. Unknown JSON fields are rejected (strict DTOs). Each local
request is bounded by `MEMORY_MCP_HTTP_REQUEST_DEADLINE_SECS` via a local-only
deadline middleware.

Login failure is uniform: unknown user, pending user, recovery-required user, and
wrong password all get the same one dummy Argon2id verification followed by
`401 invalid_credentials`. The authentication state is never disclosed.

### 4.3 Session lifetime

`resolve_session` and the mutation guard (`surreal_store/local_admin.rs`) use
database time:

| Property | Value |
|---|---|
| Idle expiry | 30 minutes, refreshed on each resolved request, clamped to `min(now + 30 min, absolute expiry)` |
| Absolute expiry | 24 hours, never extended by reauth (reauth preserves the original deadline) |
| Challenge (activation/reset code) | 15 minutes, not renewable by the browser |
| Recent-auth window | 600 seconds; credential-affecting and client-mutating requests older than this get `403 reauth_required` |
| Pre-auth CSRF material | 5 minutes |

A revoked or expired session is never recreated or extended.

Reauthentication (`POST /api/v1/admin/reauth`, body `{"password": "..."}`) verifies
the current password, revokes the presented cookie, and inserts a new one inside
one transaction, preserving the absolute deadline. It does not require
already-recent auth (otherwise a stale session could never be repaired). It does
not change the password. Concurrent rotations have one winner; if logout commits
first, rotation fails.

Logout (`POST /api/v1/admin/logout`) requires `Origin`; a request presenting a
valid session must also carry the session CSRF token, otherwise `403`. A request
with no session (or with an expired/revoked cookie) returns `204` and clears the
cookie without touching any other session.

Session CSRF tokens bind the administrator, session and policy epoch.
Pre-authentication tokens bind the cookie value and epoch. Removing a
method advances the epoch and invalidates outstanding tokens.

## 5. Recovery

```bash
memory_mcp admin recover --username ops.one
```

Exact response shape (again one JSON object; `reset_url` replaces
`activation_url`):

```json
{
  "admin_id": "adm_...",
  "username": "ops.one",
  "code": "<64 lowercase hex>",
  "expires_at": "<RFC 3339>",
  "reset_url": "https://<public-base-url>/admin/reset"
}
```

In one transaction this increments `credential_generation`, sets the state to
`recovery_required`, revokes **every** session and **every** outstanding
challenge for that administrator, inserts the new `reset` verifier, and appends
the audit row. Recovery works for a pending administrator too, so it is also the
way to replace lost or expired activation material while keeping the allocated
username. Two concurrent recoveries serialize; only the challenge matching the
final generation is usable.

The browser flow is `GET /api/v1/auth/local/csrf` →
`POST /api/v1/auth/local/challenge` with `{"code": "...", "kind": "reset"}` →
`POST /api/v1/auth/local/reset` with `{"code": "...", "password": "..."}` → `204`
(no session) → normal login.

### Why the browser can never reset a password

The only code paths that write a password are `finish_challenge` for the
`activate` and `reset` kinds. Both require a one-time code that only the CLI can
issue (`admin create` / `admin recover`), both require the pre-auth cookie, CSRF
token and `Origin`, and neither is reachable from a session. `POST /api/v1/admin/reauth`
verifies the existing password and rotates the session but does not change it.
There is no self-service or in-session password change anywhere in the local
surface.

### Requests in flight during recovery

Recovery rejects later mutations from the old session. Earlier writes
still count, even if the caller sees their response after recovery.
Reads already admitted can also finish. Check the client inventory and
audit log before retrying an operation. See [the verified cases](#13-verification-matrix).

### Removing the local method ("SSO only")

1. Start with `MEMORY_MCP_HTTP_AUTH_METHODS=local,oidc`. Verify that
   an OIDC operator can sign in and administer the deployment. The
   registry refuses to remove the last method.
2. Stage `oidc` as the target set on every replica. Stop replicas and
   prevent restarts with the old settings. A stale configuration can
   re-enable `local`.
3. Run this command once against the control registry. Supply the actual
   issuer and subject verifier. The CLI requires an operator identity
   and refuses to remove a method still enabled in its environment.

```sh
export MEMORY_MCP_HTTP_AUTH_METHODS=oidc
export MEMORY_MCP_HTTP_OPERATOR_IDENTITIES='<issuer>|<hex(subject_verifier)>'
memory_mcp admin auth-methods remove --method local
```

4. Check `removed_method`, `enabled_methods` and `epoch` in the JSON reply.
   The transaction advances the epoch, invalidates every browser session
   and records `auth_method_removed` in `local_admin_audit`.
5. Restart every replica with the returned set. Verify fresh operator
   sign-in and the absence of local routes. Local recovery commands
   require `local` to be enabled.

## 6. Client and key administration

### 6.1 Route table

Mounting: `crates/memory-mcp/src/http/router.rs` (local branch only). Auth column
refers to the `__Host-memory_mcp_admin` session cookie. All local routes are
wrapped in the host-allowlist middleware and the local deadline middleware.

| Method | Path | Auth | Success | Failure codes observed in code |
|---|---|---|---|---|
| GET | `/api/v1/auth/config` | none | `200` with the enabled `methods` array | Use the returned set to select the sign-in flow |
| GET | `/api/v1/auth/local/csrf` | none | `200 {"csrf_token": ...}` + pre-auth cookie | `503` if local auth is not configured |
| POST | `/api/v1/auth/local/challenge` | pre-auth | `200 {username, expires_at}` | `400 invalid_challenge`, `400 bad_request`, `403`, `413`, `415`, `429`, `503` |
| POST | `/api/v1/auth/local/activate` | pre-auth | `204` | as above + `409` on state conflict |
| POST | `/api/v1/auth/local/reset` | pre-auth | `204` | as above |
| POST | `/api/v1/auth/local/login` | pre-auth | `204` + session cookie | `401 invalid_credentials`, `429`, `503` |
| GET | `/api/v1/admin/session` | session | `200 {admin_id, username, auth_time, absolute_expiry, csrf_token}` | `401 unauthorized` |
| POST | `/api/v1/admin/reauth` | session + CSRF | `204` + rotated cookie | `401`, `403`, `429` |
| POST | `/api/v1/admin/logout` | session + CSRF | `204` | `401`, `403`; `204` when no session is presented |
| GET | `/api/v1/admin/clients` | session | `200 {items, next_cursor}` | `400` (bad `limit`), `401` |
| POST | `/api/v1/admin/clients` | session + CSRF + recent auth | `202` + `Location: /api/v1/admin/clients/{account_id}` | `400`, `401`, `403 reauth_required`, `409 conflict`/`idempotency_conflict` |
| GET | `/api/v1/admin/clients/{account_id}` | session | `200 ClientView` | `401`, `404 not_found` |
| GET | `/api/v1/admin/clients/{account_id}/keys` | session | `200 {items, next_cursor}` | `400`, `401`, `404` |
| POST | `/api/v1/admin/clients/{account_id}/keys` | session + CSRF + recent auth | `201 {id, name, secret, expires_at}` | `400`, `401`, `403`, `404`, `409 key_cap_reached`/`idempotency_conflict`/`secret_already_issued`/`conflict` |
| DELETE | `/api/v1/admin/clients/{account_id}/keys/{key_id}` | session + CSRF | `204` | `401`, `403`, `404 not_found` |
| POST | `/api/v1/admin/clients/{account_id}/suspend` | session + CSRF + recent auth | `204` | `401`, `403`, `404`, `409 conflict` |
| POST | `/api/v1/admin/clients/{account_id}/resume` | session + CSRF + recent auth | `204` | `401`, `403`, `404`, `409 conflict` |
| POST | `/api/v1/admin/clients/{account_id}/identity_invitation` | session + CSRF + recent auth | `200 {"authorize_url": ...}` | `401`, `403`, `404`, `409 conflict` |

There is no client-delete, purge, quota-edit, or admin-removal route.

**Error envelope** (single renderer, `handlers.rs::error_response_with_key`):

```json
{"error": {"code": "<stable code>", "message": "<safe text>", "key_id": "<only for secret_already_issued>"},
 "correlation_id": "<uuid v4>"}
```

Stable codes: `bad_request` (400), `invalid_challenge` (400), `payload_too_large`
(413), `unsupported_media_type` (415), `invalid_credentials` (401), `unauthorized`
(401), `forbidden` (403), `reauth_required` (403), `not_found` (404), `conflict`
(409), `idempotency_conflict` (409), `key_cap_reached` (409),
`secret_already_issued` (409), `throttled` (429), `temporarily_unavailable`
(503). Storage error detail is never rendered.

Two details worth knowing as an operator or client author:

- A `429` carries `Retry-After: <seconds>` **and** the retry delay in the message
  text (`"retry after <n>s"`), as spec §7 requires. The `503` deadline response
  also carries `Retry-After: 1`.
- Every error response carries a server-generated request id twice: as the
  `x-request-id` response header and as `correlation_id` in the body. Both are
  the same UUID v4.

There is deliberately **no `500`** on the local surface. A storage or adapter
failure (`LocalAdminError::Infrastructure`, what the durable store's `infra()`
helper produces for every storage error) is rendered as `503
temporarily_unavailable`, exactly like the explicit `Unavailable` variant (KDF
admission exhaustion, missing peer metadata, unconfigured local auth) and the
deadline middleware. This is what spec §7 ("storage outage fails auth closed
with sanitized `503`, never process-local fallback") and spec §8 ("store/admission
outage `503`") require. An operator alerting on `503` therefore *does* see a
registry outage.

Unmatched `/api/` and `/auth/` paths return JSON with HTTP 404. The
[HTTP tests](../../crates/memory-mcp/tests/http_local_admin.rs) check
the response. The [Docker job](../../.github/workflows/ci.yml) also
checks unknown routes with the UI embedded.

### 6.2 Pagination

`GET .../clients` and `GET .../keys` accept `after` (opaque cursor: `account_id`
for clients, `key_id` for keys) and `limit` (default 50, must be 1–100, otherwise
`400`). They return `{"items": [...], "next_cursor": <string|null>}`.
`next_cursor` is set only when a full page was returned. Key history grows
beyond the active-key cap and is always paginated.

### 6.3 Create and read clients

`POST /api/v1/admin/clients` takes `{"display_name": "..."}` plus an
`Idempotency-Key` header containing a UUID (required; a missing or non-UUID value
is `400 bad_request`). It atomically creates the `Account` (`Active`), the
`Tenant` (`Reserved`, plan version = the local default), the metadata sidecar,
the operation record, and the audit row, and returns `202` with the `ClientView`
and a `Location` header.

`ClientView` fields: `account_id`, `tenant_id`, `display_name`, `account_status`,
`tenant_status`, `plan_version`, `schema_version`, `version`,
`provisioning_reason`.

`account_status`, `tenant_status`, `plan_version` and `schema_version` are read
from the live `account` and `tenant` rows the provisioning worker writes, not
from the metadata sidecar the create transaction filled in. The sidecar is only
a point-in-time snapshot, so a client whose tenant reached `ready` reports
`ready` immediately. `version` is the one exception: it is the sidecar's optimistic
concurrency guard, which `suspend`/`resume` and key issuance advance, and it is
distinct from the tenant's own version.

`provisioning_reason` is `null` whenever provisioning is healthy, and otherwise a
closed, allowlisted sentence: `provisioning failed` or
`provisioning failed at <stage>` for a `failed` tenant, and
`retrying from <stage>` for a tenant that is still `reserved`,
`namespace_creating` or `migrating` with a recorded retry stage. `<stage>` is one
of `reserved`, `namespace_creating`, `migrating`, `ready`, `suspended`, `failed`,
`deleting`, `purged`. Raw storage or migration text is never returned through
this field.

The initial `tenant_status` is `reserved`; the existing provisioning worker
advances it to `ready`, normally within one scheduler tick (1 s). Poll
`GET /api/v1/admin/clients/{account_id}` until `account_status == "active"` and
`tenant_status == "ready"` before issuing keys — issuance requires exactly that
pair (§6.4).

Local administrators share [client access](#12-administrator-access-and-limits).
Each administrator has a separate audit trail and idempotency scope.
Reusing another administrator's operation ID cannot recover their result.

### 6.4 Idempotency contract

| Operation | Rule |
|---|---|
| Client create | Scoped to `(admin_id, operation_kind='client_create', idempotency_id)`. Same key **and** same `display_name` → `202` with the existing resource's current view, no second Account/Tenant. Same key, different `display_name` → `409 idempotency_conflict` |
| Key issue | Scoped to `(admin_id, operation_kind='key_issue', idempotency_id)`, with the fingerprint covering `name` and the expiry choice. Same key and same body → `409 secret_already_issued` carrying `key_id`. Same key, different body → `409 idempotency_conflict` |

Operation records are kept with their resources and have no TTL. Note that the
key-issue fingerprint does not include the target `account_id`, so replaying one
`Idempotency-Key` against a *different* client with an identical name and expiry
is treated as a replay of the first operation (it returns the first key's id with
`409`). Use one idempotency key per deliberate issuance.

Rules for clients and clients-of-clients: the server never auto-retries a
credential POST; on a lost response, list the client's keys and revoke the unknown
one, then issue a new one with a fresh idempotency key.

### 6.5 One-time secret rule

Send one JSON object to `POST /api/v1/admin/clients/{account_id}/keys`.
To issue a key without an expiry, choose `never` explicitly.

```json
{"name": "worker-a", "expiry": {"kind": "never"}}
```

To limit the lifetime, set `expiry` to `{"kind":"days","days":30}`.
Use an integer from 1 to 3,650. Missing, null or invalid expiry values
and unknown fields return HTTP 400. The [request](../../crates/memory-mcp/src/control/local_admin/handlers/clients.rs)
does not accept a grant list. The [store](../../crates/memory-mcp/src/http/registry/surreal_store/local_admin.rs)
assigns [read and write access](../../crates/memory-mcp/src/models/registry.rs).

A successful request returns HTTP 201. For the example above, the body
has this form.

```json
{"id": "ak_<uuid>", "name": "worker-a", "secret": "mem_sk_ak_<uuid>_<64 hex>", "expires_at": null}
```

`secret` is the full bearer credential and is shown **exactly once**. Only
the keyed verifier (HMAC over the pepper, `KeyedVerifier`) is persisted, in
`local_admin_client_key`. The material is produced by one shared helper
(`service/credential_material.rs::generate_api_key_material`), which the
`credential_material` unit tests pin to the data-plane parser
(`principal::api_keys::ApiKeyCredential`) so the issued shape cannot drift from
the accepted shape. Retrying the same idempotency key can never produce the
secret a second time; it returns `409 secret_already_issued` with `key_id`. The
repair path is therefore **revoke + reissue**: `DELETE .../keys/{key_id}` then a
new `POST .../keys` with a new idempotency key. Deliver the secret to the client
out of band; the service has no email or other delivery mechanism.

Key cap: issuance requires `Account=Active` and `Tenant=Ready`, then counts
non-revoked, non-expired keys for the account and refuses with
`409 key_cap_reached` at `plan.limits.max_active_api_keys`. `created_at` and
`expires_at` are derived from database time inside the insertion transaction;
"never" is stored as `expires_at = NONE`. The count, the cap and the insert are
one transaction, and the same transaction advances the client's guard `version`,
so two admins issuing concurrently at `cap − 1` serialize on that row: at most
one succeeds. There is no separate per-account counter row.

**Issued keys authenticate `POST /mcp`.** The credential is
`mem_sk_ak_<uuid>_<secret>` (the form `principal/api_keys.rs` parses), and the
insertion transaction writes **two** rows: the authoritative `api_key` row that
`RegistryStore::find_api_key` reads for data-plane authorization, and the
`local_admin_client_key` sidecar that the admin surface lists and scopes
revocation by. Revocation updates both in one transaction, so the sidecar cannot
drift from the authorization row. `http_local_admin.rs::issued_key_authenticates_on_the_data_plane`
asserts the round trip; `revoking_an_issued_key_denies_with_and_without_a_warm_cache`
asserts that revocation takes effect immediately, on a cold and a warm cache;
`a_key_for_one_client_cannot_reach_another` asserts cross-client isolation.

### 6.6 Identity invitations (OIDC bootstrap)

`invite_only` has no self-service path, so the first identity of a client's
Account is delivered by invitation:
`POST /api/v1/admin/clients/{account_id}/identity_invitation` with `{}` (or
`{"replace_existing": true}`) returns an `authorize_url`. That URL *is* the
invitation — hand it to whoever owns the identity. The link is created only
when they complete the provider round trip (ADR-0057: proof of ownership,
never an assertion); the flow is single-use and expires in ten minutes.

- Accepting the invitation signs the browser in as the bound Account (the
  acceptance is the first login). A browser that already holds a session keeps
  it.
- `replace_existing` is the remediation for an invitation the wrong person
  completed: the Account's single mis-bound identity is swapped for the newly
  attested one in one guarded transaction (both audit rows land with it, and
  the Account never has zero identities). It is refused unless the Account
  currently holds exactly one identity.
- Both changes are audited as `actor_kind=operator`, naming the inviting
  administrator.

This is also the SSO-only bootstrap: invite your own identity to a client,
sign in, read the identity's `subject_verifier` from
`GET /api/v1/account/identity_links`, and put
`<issuer>|<hex(subject_verifier)>` into `MEMORY_MCP_HTTP_OPERATOR_IDENTITIES`.
Only then does `memory_mcp admin auth-methods remove --method local` pass its
last-administrator rule (§ 5).

## 7. Suspend and resume

`POST .../suspend` / `POST .../resume` take `{"expected_version": <u64>}` and are
compare-and-swap operations on `ClientView.version`.

| Operation | Requires (coherent source state) | Result |
|---|---|---|
| Suspend | `Account=Active`, `Tenant=Ready`, `suspended_from_ready=false` | `Account=Suspended`, `Tenant=Suspended`, marker `true` |
| Resume | `Account=Suspended`, `Tenant=Suspended`, marker `true` | `Account=Active`, `Tenant=Ready`, marker `false` |

- A request whose client is **already** at the coherent desired state returns
  `204` with no writes and no audit **even if `expected_version` is stale**. The
  no-op check runs before the version check.
- Otherwise, a source-state mismatch (including `Reserved`, `Migrating`,
  `Failed`, `Deleting`, `Purged` tenants) is `409 conflict`, and so is a stale
  `expected_version` (`409 conflict`, same code and message; refresh the client
  and retry).
- A successful change increments the sidecar `version` and the existing Tenant
  `version` in one transaction, and appends the audit row
  (`client_suspended` / `client_resumed`).
- An incoherent pair is never repaired implicitly.
- The sidecar `version` is the client's optimistic-concurrency guard and is also
  advanced by key issuance and key revocation. Read it, then mutate.
- A suspended tenant is **not** provisioning work: `list_due_provisioning`
  excludes `suspended`, and `provision_one` treats it as a terminal no-op, so the
  worker neither claims a lease nor logs a conflict every tick while a client is
  suspended. Resume is the explicit `Suspended → Ready` transition.

Suspension is a local-side state change: it flips the durable `Account` and
`Tenant` rows that the data plane already reads, so a cached bearer principal is
rejected on its next re-read. Preserving that guarantee requires the data-plane
key revalidation that exists in `authenticate_bearer`: a positive cache hit
re-reads the key row (status, expiry **and** owner) plus the account status
before authorizing. Keys already issued are preserved across suspend/resume;
revoked and expired keys stay invalid. The separate subscription
`is_current` recheck remains bounded by
`MEMORY_MCP_HTTP_SUBSCRIPTION_AUTH_RECHECK_SECS` (default 30 s, maximum 60 s);
in-flight operations are not cancelled retroactively. Data-plane key expiry uses
replica wall-clock time, so keep replica clocks synchronized.

## 8. Throttling

Admission is **mandatory and pre-credential**: every entry point that can consume
password or challenge material calls `LocalAdminService::admit` before any
credential lookup, KDF, or challenge read (`service/local_admin/auth.rs`). It is
not an optional HTTP pre-check, so no route can be used to bypass it.

### 8.1 Policy

Counters are durable rows in `local_admin_rate_bucket`, shared by all replicas
(no process-local fallback). Fixed windows and caps
(`surreal_store/local_admin.rs`):

| Domain | Dimension | Cap | Fixed window |
|---|---|---|---|
| Credentials (login **and** reauth) | per username bucket | 5 | 15 minutes (`900s`) |
| Credentials (login **and** reauth) | per source bucket | 30 | 5 minutes (`300s`) |
| Challenge (inspect, activate, reset) | per source bucket | 10 | 15 minutes (`900s`) |

A successful login does not clear any budget, and another replica shares the same
counters. Saturation fails closed: an over-cap bucket increments a saturating
denied counter instead of creating or evicting rows, and returns `429 throttled`
with the seconds until the window reopens in the message. There is no persistent
account lockout — the window simply reopens. A coarse in-process admission limit
supplements but never replaces these durable counters. Known and unknown
usernames use the same keyed normalization, and a malformed login name is keyed
as bounded raw input (first 64 bytes, char-boundary safe) into the same
credential domain plus the same source bucket, so syntax validation is not an
account-existence oracle.

`inspect` + `finish` deliberately share one challenge budget: a normal
inspect-then-finish flow consumes two attempts of the ten.

### 8.1.1 Concurrent writes

Two requests can update the same rate bucket or compete for a client's
last available key. The [registry](../../crates/memory-mcp/src/http/registry/surreal_store/local_admin.rs)
retries an aborted transaction on a write conflict up to five times,
waiting 2, 4, 8, 16 and 32 ms. Each retry reads the current state.

In the [concurrency tests](../../crates/memory-mcp/tests/http_local_admin.rs),
two administrators racing for the last key slot receive one `201`
and one `409 key_cap_reached`. Three simultaneous logins for the same
identity receive distinct cookies.

### 8.2 Source identity

Throttling uses the **direct socket peer IP** only
(`control/local_admin.rs::direct_peer`). `Forwarded`, `X-Forwarded-For`, and
`X-Real-IP` are deliberately ignored, because a client can set them freely and
honouring them would let one source mint unlimited buckets. IPv4-mapped IPv6
peers are normalized to IPv4 so one client cannot appear as two buckets. If the
server has no `ConnectInfo` (started without connect-info), no source can be
determined and every such attempt fails closed with
`503 temporarily_unavailable`.

Consequence for a deployment behind one reverse proxy: **all browser and API
clients share the proxy's source bucket.** Thirty credential attempts per five
minutes and ten challenge attempts per fifteen minutes are then a deployment-wide
budget, and a single abusive client can throttle unrelated users. This is an
accepted availability trade-off, not a bug; forwarded client-IP support is
explicitly deferred. Trusted forwarded **Host** handling is separate and
unchanged: the proxy must overwrite `Host` and reject duplicates/comma lists.

### 8.3 Bucket collisions and the fixed-window boundary

Keyed usernames and sources map into a fixed slot range of **4096 slots per
dimension** (`ATTEMPT_BUCKET_SLOTS = 4096`, valid bucket ids `0..=4095`); the
store rejects out-of-range buckets and requires the username dimension for
credential attempts. Two consequences the operator must accept:

- **Collisions throttle unrelated users** (two distinct usernames or sources hashing
  to the same slot share a budget) but can never grant extra attempts.
- **Fixed-window boundary bursts** are possible: a caller can spend a full budget
  at the end of one window and another full budget at the start of the next. The
  windows are fixed, not rolling.

Because the table is keyed by `(domain, dimension, slot)` with a unique index,
cardinality is bounded by construction to roughly 12,288 rows (three slot spaces
of 4096) regardless of offered input. A bounded cleanup pass
(`LocalAdminStore::cleanup_rate_buckets` → `SurrealRegistryStore::cleanup_expired_rate_buckets`,
batches of 512, database-time based) is registered as a scheduler job
(`local_admin_rate::rate_bucket_cleanup_scheduler_job`, at most one pass every
300 seconds per process). Because expiry is enforced by database time on every
reservation, a missed or delayed pass can never admit an extra attempt; the job
therefore reclaims rows rather than enforcing the policy.

### 8.4 Failure auditing

The audit table records two kinds of event:

- **Admitted authentication failures** append at most one deduplicated row per
  `(request id, action)` pair. The service reserves the attempt first and only
  then records the rejection, so a throttled or never-admitted request leaves no
  audit row at all — it only moves the saturating counter in
  `local_admin_rate_bucket`. Actions are `login`, `reauth` and `challenge`;
  reasons are `invalid_credentials` and `invalid_challenge`; the actor is
  `anonymous` unless the username resolved to an admin.
- **Everything else** (invalid cookie, stale mutation, pre-admission denial) is
  counted by the fixed action/reason aggregate slots in the same rate table.
  There is deliberately no append-per-invalid-cookie path.

If the failure-audit write fails, the request fails closed with `503
temporarily_unavailable` rather than the caller's `401`/`400`: spec §10 requires
that a failed-login audit failure is never silently dropped, and it never permits
the login. The audit row carries `event_time`, `actor_kind`/`actor_id`, `action`,
`outcome`, the safe `reason` enum, the request id, and — for key issuance —
`grants_client_data_access`. Bounded bucket identifiers are **not** projected
into the audit row: the approved migration `047` has no such columns, and the
bucket dimensions are already aggregated in `local_admin_rate_bucket`.

## 9. Secrets and rotation

### 9.1 Where the keys live

Keep secrets in a protected deployment environment. Both the CLI and
HTTP server [resolve key slots](../../crates/memory-mcp/src/config/secrets.rs)
from explicit settings first, then the root secret. Keep the effective
session and CSRF keys identical across replicas. The durable policy stores
fingerprints of those two keys. Keep fingerprints and secrets out of logs.

### 9.2 Rotation limits

There is no supported local administrator key rotation command. Changing
the session key, CSRF key or a root secret that derives either can prevent
startup. Changing the pepper invalidates client keys. Inspect the
[credential dependencies](CREDENTIAL_ROTATION.md) and rehearse recovery
on a separate copy before planning changes. Preserve the matching secrets
with each backup under separate access controls.

### 9.3 Clock requirements

Most deadlines use database time (`time::now()`): challenge expiry, session
idle/absolute expiry, recent-auth, throttle windows, and key expiry derivation.
Two things do **not**: the pre-auth material timestamp is checked against server
UTC with a maximum accepted skew of **30 seconds** in either direction (out of
range fails closed, it is not clamped), and data-plane key expiry uses replica
wall-clock time. Replica clocks must therefore be synchronized (NTP or
equivalent) and skewed replicas must be fixed rather than tolerated.

## 10. Backups, restore, and the embedded-CLI caveat

The control registry stores administrators, password hashes, sessions,
challenges, client key verifiers, throttles, operations and audit records.
Back it up with the matching tenant data and protect it as credential
material. The [registry catalog](../../crates/memory-mcp/src/http/registry/migrations.rs)
also tracks browser policy, key grants, OIDC authentication time and
withdrawal authority.

A restore can bring back revoked credentials. Keep ingress closed.

1. Restore to an isolated target with matching key material and method
   settings. Check the policy and key fingerprints before any restart.
   The [rotation limits](#92-rotation-limits) apply to mixed deployments too.
2. Reconcile accounts, grants, revocations and tenant status against
   changes since the snapshot. Use `admin recover` for each affected
   administrator. It invalidates earlier sessions and challenges.
3. Complete the [restore drill](RESTORE_DRILL.md#verification). Keep the
   deployment offline if you cannot account for reverted credentials or
   securely replace compromised key material.

Restrict CLI access to operators with control-registry authority.

**Embedded registry.** Stop the HTTP process before opening the same
SurrealKV directory with the CLI. This also applies to the `rocksdb://`
alias. The [CLI tests](../../crates/memory-mcp/tests/local_admin_cli.rs)
cover creation and recovery in successive processes. A remote control
registry accepts separate client connections.

**Migration assets.** The binary embeds the ordered registry SQL from
`src/http/registry/migrations.rs`. Deploy the exact qualified artifact.
The registry checks stored migration identities and checksums before applying
DDL. Unknown versions require offline inspection. Never edit the ledger to
force a downgrade.

## 11. Rollback

Follow the [offline recovery procedure](RESTORE_DRILL.md#offline-conversion-and-acceptance).
Stop every replica. Before reopening, restore the compatible original
store and binary together. After a new acknowledged write, preserve
the current store and recover forward. An older binary can reject a
newer ledger or fail to enforce the browser policy.

Disabling local sign-in leaves client accounts, tenants and issued API
keys in the registry. Revoke unwanted keys explicitly. For the original
migration 047 analysis see the [historical rollback notes](https://github.com/like-a-freedom/memory_mcp/blob/996de070cbb5353283686751e8b73befa8873bc6/docs/operations/LOCAL_ADMIN.md#11-rollback).

## 12. Administrator access and limits

All local administrators can manage all locally created clients. The
creator identifies the audit actor and scopes idempotent retries.
[The HTTP tests](../../crates/memory-mcp/tests/http_local_admin.rs)
verify that a second administrator can list, read and suspend a client.

An administrator can issue a key for a ready client and use its grants
to access that tenant's memory. The `key_issued` audit record includes
the account, tenant, key ID and `grants_client_data_access = true`.
Restrict administrator access accordingly.

* Local administrators cannot adopt existing OIDC accounts.
* Use the CLI for recovery and browser method removal. There is no
  administrator deletion, role editor, browser password reset or local MFA.
* The local console has no client deletion, purge or quota editor.
  Local sign-in has no public signup or email recovery.

## 13. Verification matrix

These checks ran locally on 16 December 2026. Use [HTTP validation](HTTP_RELEASE_GATE.md)
for the commands and [CI](CI.md#remote-database-checks) for the remote setup.

| Boundary | Evidence | Scope |
| --- | --- | --- |
| Configuration and CLI | [8 configuration tests](../../crates/memory-mcp/tests/admin_config_environment.rs) and [11 CLI tests](../../crates/memory-mcp/tests/local_admin_cli.rs) passed | Key resolution, method selection, command validation, activation and recovery |
| HTTP | [44 local-admin tests](../../crates/memory-mcp/tests/http_local_admin.rs) and [2 startup tests](../../crates/memory-mcp/tests/http_server_startup.rs) passed | Browser API, sessions, client administration, key lifecycle and child cleanup. The parent test runs the ignored child fixture |
| Service and storage | 100 tests passed with the `local_admin` library filter | The six remote scenarios run separately |
| Remote transactions | [All six](../../crates/memory-mcp/src/http/registry/surreal_store/local_admin_remote.rs) passed against SurrealDB 4.1.0 | Separate connections to one disposable server, including session rotation and revocation races |

No live deployment, multi-node failover, key rotation, browser interaction
or production restore was exercised in this check. See the [earlier
verification record](https://github.com/like-a-freedom/memory_mcp/blob/996de070cbb5353283686751e8b73befa8873bc6/docs/operations/LOCAL_ADMIN.md#13-verification-matrix)
for historical test mappings and implementation differences.

## OIDC outages

Enable `local` alongside `oidc` explicitly before an incident if local administration is required. Provider unavailability never enables a method, changes the durable authentication policy, or bypasses password, CSRF, session expiry or revocation checks. With `local,oidc`, local login and existing sessions remain available even when discovery fails during cold startup. API keys also remain independent. See [OIDC limits and recovery](LIMITATIONS.md) for retry and key-expiry behavior.
