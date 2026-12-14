# Credential Rotation Runbook

## Environment Variables and Their Keys

| Variable | Purpose | Rotation Impact |
|----------|---------|-----------------|
| `MEMORY_MCP_API_KEY_PEPPER` | HMAC pepper for API key verification; must be ≥ 32 bytes of secret material (hex encoding is conventional but not required) | Invalidates all existing API keys |
| `MEMORY_MCP_HTTP_IDENTITY_INDEX_KEY` | Blind index key for OIDC subject verifiers | Requires OIDC identity relinking |
| `MEMORY_MCP_HTTP_SESSION_KEY` | Keyed hash for control-plane account-session cookies; also HMACs local-admin one-time challenge codes and feeds the `browser_auth_policy` fingerprint | Invalidates all control-plane browser sessions and in-flight local login challenges. Local-admin session cookies are independent random verifiers and are not revoked directly, but on the next start the stored fingerprint no longer matches and the policy join fails |
| `MEMORY_MCP_HTTP_OIDC_STATE_KEY` | OIDC state nonce encryption key | Invalidates in-flight login flows |
| `MEMORY_MCP_HTTP_OIDC_NONCE_KEY` | OIDC nonce encryption key | Invalidates in-flight login flows |
| `MEMORY_MCP_HTTP_CSRF_KEY` | CSRF token HMAC key | Invalidates all CSRF tokens |

## Rotation Order

Rotate in this order to minimize disruption:

1. **API-key pepper first** — invalidates restored/compromised keys. Users must generate new keys.
2. **OIDC identity-index key second** — requires restored OIDC identities to relink via the control plane.
3. **Browser/OIDC session keys** — control-plane users must re-login; in a `local` deployment expect the policy-join failure described above and reconcile `browser_auth_policy` before restart.
4. **CSRF keys** — invalidated alongside session rotation.

## Notes

- Rotation alone does not erase restored data. Data persists in SurrealDB regardless of key rotation.
- After rotation, verify with the conformance suite and isolation tests.
- Document the rotation in your change log with timestamp and reason.

## Verification

After rotating any key above, run the focused conformance and isolation checks
against the intended deployment:

```bash
# Re-validate the relevant control-plane and isolation behavior after rotation.
cargo test -p memory_mcp --features streamable-http,control-plane,test-fixtures --test http_control_plane -- --test-threads=1
cargo test -p memory_mcp --features streamable-http,control-plane,test-fixtures --test http_isolation -- --test-threads=1
```

The control-plane test seeds a session via its test fixture and exercises the
cookie/key path; the isolation test re-provisions tenants and exercises the
rotated API-key pepper. Record deployment and commit manually when this
runbook is used for a remote deployment.

## Scope an account key

For the OIDC account endpoint `POST /api/v1/account/api_keys`, send
`{"name":"reader","grants":["memory:read"]}` for a read-only credential.
Use `["memory:write"]` for capture only. Omitting `grants` retains both
permissions. Empty, duplicate, null and unknown grants or misspelled
fields return HTTP 400. Use v3 for an explicit
`memory:retract` selection. Use the account endpoint with the owner's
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
