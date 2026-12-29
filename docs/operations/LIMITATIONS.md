# Operating limits

## Tenants and credentials

* Use remote SurrealDB for shared HTTP deployments. Embedded HTTP
  storage is for development. The [local stdio profile](../../README.md#quick-start)
  uses an embedded store by default.
* The HTTP service has no tenant export or single-tenant restore API.
  Back up the registry and tenant data together. The
  [restore drill](RESTORE_DRILL.md) covers changes since a snapshot,
  including deletions and revocations.
* Tenant namespaces stay reserved after deletion. Clients cannot query
  another tenant. A [local administrator](LOCAL_ADMIN.md#12-administrator-access-and-limits)
  can issue a key for any locally managed client.
* Browser sessions expire at idle and absolute limits. Keep API keys
  separately. A key secret appears once. [Replace a lost key](CREDENTIAL_ROTATION.md)
  before resuming the client.

## Changing embedding providers

An incompatible vector signature can leave a tenant on lexical and
graph retrieval. Backfill fills missing fact vectors. It cannot
replace existing vectors from another model. Check the effective model,
provider, endpoint, dimension and `embedding.reembed_required` events.

For a ready HTTP tenant use `POST /api/v1/operator/tenants/{id}/reembed`.
This operation rewrites the tenant's vectors. Check the tenant binding and
provider configuration before requesting it. The [operator handler](../../crates/memory-mcp/src/control/operator.rs)
uses the same queue capacity and retention settings as other durable tasks.

| HTTP response | Meaning and next check |
| --- | --- |
| 202 | A new task was queued. Verify completion and run a semantic query |
| 204 | A live re-embedding task already exists. Follow that run |
| 409 | Check that the tenant is ready and the queue has room. A suspended or deleting tenant cannot start a new pass |

Once a pass reaches a terminal state, another request can start a fresh pass.

`memory_mcp reembed` uses the namespace selected at startup. It cannot
select a tenant by account ID. For an interrupted rebuild with a missing
index, follow [offline recovery](REEMBED_COORDINATION.md). It requires
the exact tenant storage binding and a complete catalog.

## OIDC availability

`/health/ready` reports `oidc.enabled`, `oidc.metadata` and `oidc.jwks`
without contacting the provider. HTTP readiness can stay green while
OIDC sign-in fails. Established sessions and API keys retain their
usual expiry, policy and revocation checks.

| Signal | Meaning and response |
| --- | --- |
| `metadata` | `disabled`, `initializing`, `ready`, `backoff` or `invalid_response`. After successful discovery, restart for issuer, endpoint or signing-policy changes |
| `jwks` | `disabled`, `empty`, `fresh` or `stale`. A cold process needs verification keys. Keys expire 300 seconds after the last successful fetch. A successful refresh drops omitted keys immediately |
| `503 temporarily_unavailable` | Verification unavailable. The response includes `Cache-Control: no-store` and `Retry-After`. Start a fresh sign-in after a failed token exchange. A code is sent once |
| `401` | Invalid credentials. Bearer requests include a challenge |

[Provider requests](../../crates/memory-mcp/src/control/oidc/provider.rs)
have a two-second connect timeout, five-second total timeout, a 256 KiB
body limit and no redirects. [Retries](../../crates/memory-mcp/src/control/oidc/retry.rs)
use exponential backoff with jitter from 1 to 60 seconds. A 429 or 503
can extend the wait to 300 seconds via `Retry-After`. Invalid metadata
and other permanent errors retry after 60 seconds.

[JWKS refreshes](../../crates/memory-mcp/src/control/oidc/jwks.rs) share
one gate with at least one second between requests. Proactive refresh
starts at 240–270 seconds. Failed refreshes never extend key lifetime.
There is no persistent cache. Keep credentials, tokens and provider
response bodies out of diagnostics.
