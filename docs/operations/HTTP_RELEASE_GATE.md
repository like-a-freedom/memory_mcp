# HTTP validation

The HTTP binary serves multiple tenants. The project makes no availability,
capacity or disaster-recovery commitment. For an HTTP change, start with
[product checks](../../README.md#testing) and [CI lint](CI.md#local-checks).

Run the administrator and startup tests with the CI feature set.

```sh
cargo gc test -p memory_mcp --features fs-watch,mcp-apps,streamable-http,test-fixtures --locked \
  --test http_local_admin --test admin_config_environment --test local_admin_cli \
  --test http_server_startup -- --test-threads=1
```

For protocol and isolation changes, verify the HTTP contract, control
plane and tenant boundary on disposable fixtures.

```sh
cargo gc test -p memory_mcp --features fs-watch,mcp-apps,streamable-http,test-fixtures --locked \
  --test http_proto_conformance --test http_control_plane --test http_isolation \
  -- --test-threads=1
```

On 16 December 2026 the three targets passed 77, 24 and 4 tests locally.
The unsupported legacy batch case and the [separate Keycloak rehearsal](CREDENTIAL_ROTATION.md#isolated-oidc-rehearsal)
were skipped. See [protocol coverage](CONFORMANCE.md) for the earlier
external checks and their limits.

For concurrency or tenant isolation changes, also run the in-memory
20-tenant regression.

```sh
cargo gc test -p memory_mcp --features fs-watch,mcp-apps,streamable-http,test-fixtures --locked \
  --test http_load_concurrency load_20_active_tenants_under_expected_qps -- --test-threads=1
```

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

All four cases passed locally on 16 December 2026. Without the block,
`/metrics` returned 200 and the proxy check failed. The tests cover
direct response headers, an SSE response through the proxy and a 404
for the exact `/metrics` path. Check the deployed proxy separately,
including any public path prefix.

One case sets a 130-second timeout. The shutdown case uses three seconds
and discards elapsed time. These checks do not establish a minimum
stream duration or verify the production timeout.

## Deployment evidence

The commit SHA and CI logs are sufficient evidence. The project does not
generate or commit a separate release gate matrix.

Proxy, SDK interoperability, restore, credential rotation, and capacity
checks become required only before a shared remote deployment is exposed to
other users. Define the workload and recovery objective first.
