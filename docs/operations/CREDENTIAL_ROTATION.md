# HTTP credentials and rotation

For one lost or exposed API key, revoke the credential and issue a new
one. To change only the grants, [edit permissions](#change-permissions-without-rotating-an-account-key).
The deployment keys below can affect every account.

## Check the effective keys

An explicit variable wins. The [shared resolver](../../crates/memory-mcp/src/config/secrets.rs)
derives omitted secrets from `MEMORY_MCP_HTTP_SECRET_KEY` when set
(at least 32 bytes). Changing the root changes every derived secret.
[Local-only deployments](LOCAL_ADMIN.md#31-environment-variables-read-for-local-mode)
must omit the three OIDC-specific variables.

| Variable | Impact of replacing the effective value |
| --- | --- |
| `MEMORY_MCP_API_KEY_PEPPER` | All existing API keys fail verification. Issue replacements. Use at least 32 bytes |
| `MEMORY_MCP_HTTP_IDENTITY_INDEX_KEY` | Stored OIDC subject verifiers no longer match. Plan for identity relinking and check operator bindings |
| `MEMORY_MCP_HTTP_SESSION_KEY` | Account sessions and pending local challenges fail verification. Local administrator cookies have independent verifiers |
| `MEMORY_MCP_HTTP_CSRF_KEY` | Existing CSRF tokens fail verification |
| `MEMORY_MCP_HTTP_OIDC_STATE_KEY` and `MEMORY_MCP_HTTP_OIDC_NONCE_KEY` | Restart any OIDC flows in progress |

**When `local` is enabled**, including `local,oidc`, the
[registry](../../crates/memory-mcp/src/http/registry/surreal_store/browser_policy.rs)
checks the session and CSRF key fingerprints on startup. A mismatch
blocks startup. There is no supported in-place rotation command for
these fingerprints. Keep the matching key set with each backup under
separate access controls. See [recovery limits](LOCAL_ADMIN.md#92-rotation-limits).

## Verification

Rehearse on an isolated copy. List affected credentials, confirm fresh
sign-in, check the intended grants and verify that revoked credentials
fail. Check operator access and tenant isolation before reopening.
Record the deployment, commit, time and outcome without storing secrets.

Use these tests to check the code with disposable fixtures. They cannot
verify a deployed key change.

```sh
cargo gc test -p memory_mcp --features fs-watch,mcp-apps,streamable-http,test-fixtures --locked \
  --test http_control_plane --test http_isolation -- --test-threads=1
```

The [isolated OIDC rehearsal](#isolated-oidc-rehearsal) has separate
provider and database requirements.

## Scope an account key

For the OIDC account endpoint `POST /api/v1/account/api_keys`, send
`{"name":"reader","grants":["memory:read"]}` for a read-only credential.
Use `["memory:write"]` for capture only. Omitting `grants` retains both
permissions. Empty, duplicate, null and unknown grants or misspelled
fields return HTTP 400. Request `memory:retract` explicitly under the
[withdrawal key policy](#withdrawal-key-policy). Use the account endpoint with the owner's
authenticated session and CSRF token. A stale authentication requires a new
provider login (401). Missing account permission returns 403. The account
must be active and its tenant ready. A successful response returns 201 and
shows the credential once.
Check the returned key ID in the account inventory before deployment.

### Change permissions without rotating an account key

In the OIDC console, open **API keys**. Select permissions when creating a key,
or choose **Edit permissions** on an active key and save. Every client sharing
the secret receives the new permissions. Reconnect clients that cache discovery.
An exposed secret must still be revoked and replaced.

For API automation, read the key's `version` and `grants` with
`GET /api/v1/account/api_keys`. Send the complete replacement set to
`PATCH /api/v1/account/api_keys/{id}` with the account session, CSRF header
and JSON body such as `{"version":0,"grants":["memory:read","memory:write","memory:retract"]}`.
Use the actual version from the list. Success returns 204 and increments the
version. The ID, verifier and expiry stay unchanged. All edits require a
sign-in within ten minutes. For 401 sign in again, for 403 check the CSRF
token and account policy, and for 409 reload the list and review the current
state before retrying. Expired and revoked keys cannot be edited.
Local administrator issuance continues to use the ordinary read/write policy.

## Withdrawal key policy

Use the trusted control registry during maintenance. Verify the selected account
and identity binding first. Bind the exact account identifier as a string and
the authorized decision as a boolean. Keep withdrawal disabled until the
deployed issuer passes the recent-auth rehearsal and release gates are met.

```surql
UPSERT type::record('api_key_authority', $account_id)
    SET revision = (revision ?? 0) + 1, allow_retract = $decision
    RETURN revision, allow_retract;
```

Check the returned revision and decision. On conflict reread the record and
reconcile concurrent changes before retrying. Disabling withdrawal permanently
revokes each active key carrying that grant, including any other grants on the
same credential. Verify revocation in the account key inventory. Issue separate
ordinary keys for continuing workloads. Re-enabling requires fresh credentials.

### Isolated OIDC rehearsal

The ignored `http_control_plane::keycloak_recent_auth` case uses a disposable
[Keycloak container](https://www.keycloak.org/server/containers) (tested with
26.4.7) and a fresh standalone SurrealDB 4.1.0 instance. Bind both to loopback
only. Never point this case at a shared registry. It removes the 061 marker
and ledger entry while the HTTP server is stopped to simulate a legacy cookie.

Import an enabled realm `drill` with public client `test-client`, authorization
code flow, RS256, S256 PKCE and exact redirect
`https://app.test.example.com/auth/oidc/callback`. The test forwards the
callback query to the fixture without following external redirects. Create
enabled user `testowner` with completed profile, verified test email, no pending
actions and a random, non-temporary base64url password without padding.
Supply the password as `DRILL_PASSWORD`, the provider's HTTP port as
`DRILL_PORT` and the empty database as `MEMORY_TEST_FRESH_WS=ws://127.0.0.1:<port>`
using disposable root/root credentials. Run only this case and destroy both
instances and credentials after the drill.

```sh
cargo gc test -p memory_mcp --locked \
  --features fs-watch,mcp-apps,streamable-http,test-fixtures \
  --test http_control_plane -- --ignored --exact keycloak_recent_auth
```

A recent-auth operation must succeed before upgrade, return 401 after 061
while the old session can still obtain CSRF, then succeed after a new login.
The drill then requests a withdrawal-only key before and after explicit
account approval. It checks refusal without policy, refusal for the old
session, successful issuance for the owner and independent data-plane grants.
Repeat the [OIDC authentication time](https://openid.net/specs/openid-connect-core-1_0.html#AuthRequest)
check against the deployment's own issuer before granting withdrawal rights.
