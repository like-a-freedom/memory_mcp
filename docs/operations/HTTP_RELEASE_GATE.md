# HTTP validation — v3.6.0

The HTTP binary serves multiple tenants. The project makes no availability,
capacity or disaster-recovery commitment. Use the current
[protocol contract and coverage](CONFORMANCE.md), [product checks](../../README.md#testing)
and [CI lint](CI.md#local-checks). A passing target establishes its checked
scenarios on that build; it is not MCP certification or a client pass.

## Product protocol and access

Run from the repository root with disposable fixtures. Keep process-level
concurrency bounded; the stdio target starts real embedded-storage binaries.
Use `cargo gc` locally and preserve the feature set used by CI.

```sh
cargo gc test -p memory_mcp --features fs-watch,mcp-apps,streamable-http,test-fixtures --locked \
  --test agent_contract --test agent_wire --test stdio_source_authority \
  --test http_proto_conformance --test http_legacy_batch -- --test-threads=2
```

This covers the grant-filtered agent catalog, operator catalog/schema
metadata, observation/recall/withdrawal contracts, modern metadata and error
handling, legacy negotiation and batches. Check both kinds of connection:
ordinary `/mcp` exposes agent tools; a dedicated apps-enabled operator
instance is restricted to listed API keys. Do not treat legacy helper
handlers used by fault-injection tests as public v3 agent tools.

The controlled stdio adapter scenarios exercise cancellation with a missing
SDK reply, sibling completion, pending-slot reuse, integral numeric IDs,
and oversized-line drain/recovery. Run their owning library tests separately
when changing framing or shared task subscription validation:

```sh
cargo gc test -p memory_mcp --features fs-watch,mcp-apps,streamable-http,test-fixtures --locked \
  --lib -- stdio_transport::integration_tests task_subscription_tests --test-threads=2
```

For HTTP batch changes, retain the tests for per-member authentication,
grants and quota, 64-member admission, notification-only 202 responses,
stream backpressure, body-drop resource release, the outer deadline and
independent upload/reply limits. For Tasks, retain the `agent_wire`
queued-write, canceled-prefix, revoked-worker and retention cases. For
subscriptions, test modern operator discovery separately from legacy
initialization; only the former advertises durable resource updates.

## Administration, startup and isolation

```sh
cargo gc test -p memory_mcp --features fs-watch,mcp-apps,streamable-http,test-fixtures --locked \
  --test http_local_admin --test admin_config_environment --test local_admin_cli \
  --test http_server_startup -- --test-threads=2

cargo gc test -p memory_mcp --features fs-watch,mcp-apps,streamable-http,test-fixtures --locked \
  --test http_control_plane --test http_isolation --test agent_key_grant_upgrade \
  -- --test-threads=2
```

For concurrency or tenant-isolation changes, also run the controlled
20-tenant regression. Its workload is not a production capacity guarantee.

```sh
cargo gc test -p memory_mcp --features fs-watch,mcp-apps,streamable-http,test-fixtures --locked \
  --test http_load_concurrency load_20_active_tenants_under_expected_qps -- --test-threads=2
```

`test-fixtures` binaries require a nonempty `MEMORY_MCP_HTTP_TEST_BOOTSTRAP`.
Production binaries reject this variable and the fixture fault-injection
variables. Keep fixture builds and release artifacts distinct. For the
control-plane UI, follow the [packaging guide](../../README.md#control-plane-ui-asset-packaging)
and [console checks](LOCAL_ADMIN.md#22-packaged-ui); a native API-only server
starting successfully does not verify the packaged UI.

## Proxy streaming

Run the [proxy tests](../../crates/memory-mcp/tests/http_proxy_streaming.rs)
with the [local Python proxy](../../scripts/test_proxy.py) from the
repository root. The HTTP profile mounts `/metrics`. This check requires
the proxy to block it.

```sh
PROXY_BLOCK_METRICS=1 MEMORY_MCP_TEST_PROXY_BIN="python3 scripts/test_proxy.py" \
  cargo gc test -p memory_mcp --features fs-watch,mcp-apps,streamable-http,test-fixtures --locked \
  --test http_proxy_streaming -- --include-ignored --test-threads=1
```

Check the deployed proxy separately, including its public path prefix,
Host/Origin policy, authentication forwarding, response buffering and
stream/disconnect behavior. One fixture case sets a 130-second timeout;
the shutdown case uses three seconds and discards elapsed time. These checks
do not establish a minimum stream duration or the production timeout.

## Recorded results and deployment evidence

On 2026-12-27 the HTTP protocol and batch targets passed 78 and 29 tests
locally with `fs-watch,mcp-apps,streamable-http,test-fixtures` and two test
threads. The same day's focused stdio work passed six controlled tests and
five subprocess regressions. These are dated local results, not a declaration
that all shipping checks or all protocol requirements have passed. Use the
release commit SHA and its CI logs for final qualification.

On 2026-12-16, the then-v2 protocol/control-plane/isolation targets passed
77/24/4 tests, with the old legacy batch gap and the separate Keycloak
rehearsal skipped. The four proxy cases also passed on that date with the
metrics block enabled. These historical results do not qualify v3.6.0.
See [v2 evidence](CONFORMANCE_V2.md) and the
[isolated OIDC rehearsal](CREDENTIAL_ROTATION.md#isolated-oidc-rehearsal).

The project does not generate or commit a separate release gate matrix.
Before exposing a shared remote deployment to other users, qualify its proxy,
client/SDK flow, restore and credential-rotation procedures, and the intended
capacity/recovery workload. Record client results in the
[interoperability matrix](HTTP_INTEROP_MATRIX.md) only after exercising the
actual client build against the server build being assessed.
