# Which memory tools reach the client?

**16 December 2026 · Memory MCP 3.2.1 · macOS ARM64 debug builds.**
With read and write access, stdio and authenticated HTTP returned
the same tool array. A default stdio session also has withdrawal access.
Check the [grants](../../skills/README.md) before attributing a missing
tool to the transport.

| Connection | Grants | Tools | Bytes |
| --- | --- | --- | ---: |
| Default stdio | Read, write, retract | `recall`, `remember`, `retract` | 14,585 |
| Restricted stdio | Read, write | `recall`, `remember` | 13,217 |
| Restricted stdio | Read | `recall` | 10,409 |
| Restricted stdio | Write | `remember` | 2,809 |
| Restricted stdio | Retract | `retract` | 1,369 |
| HTTP with a [test key](../../crates/memory-mcp/src/http/test_bootstrap.rs) | Read, write | `recall`, `remember` | 13,217 |

Each row reproduced twice per protocol (`2025-11-25` and `2026-07-28`).
The [probe](../../scripts/measure_memory_catalog.py) follows `tools/list`
to the last page. It hashes the ordered array encoded as compact UTF-8
JSON with sorted object keys. Framing, client filtering and model input
tokens fall outside the measurement.

## Repeat the default captures

Run from the repository root. Bypass proxies for loopback. The HTTP
build below enables test credentials. Keep that binary out of deployments.

```sh
export NO_PROXY=localhost,127.0.0.1 no_proxy=localhost,127.0.0.1
python3 -m unittest discover -s scripts -p 'test_measure_memory_catalog.py'
cargo gc build --locked -p memory_mcp --bin memory_mcp
cargo gc build --locked -p memory_mcp --bin memory_mcp_http \
  --features fs-watch,mcp-apps,streamable-http,test-fixtures
for protocol in 2025-11-25 2026-07-28; do
  python3 scripts/measure_memory_catalog.py target/debug/memory_mcp \
    --transport stdio --protocol "$protocol"
  python3 scripts/measure_memory_catalog.py target/debug/memory_mcp_http \
    --transport http --protocol "$protocol"
done
```

For a restricted row, use the same `measure(process, protocol)` function.
Start a separate stdio child with `MEMORY_MCP_STDIO_GRANTS` in its
environment. Pass `memory:read,memory:write` for the HTTP comparison or
a [single grant](../../crates/memory-mcp/src/mcp/access.rs) for a one-tool
check. The CLI isolates its child from the shell's environment.

## Fingerprints

Product sources match `26b738ae`. All six probe tests passed.
SHA-256 identifies the local executables and the measured arrays.

| Input | SHA-256 |
| --- | --- |
| `memory_mcp` | `b949c3745f1004b7a3bc095f44518e492abd75ce3a1cf89a040b112a18c0aa9d` |
| `memory_mcp_http` | `9c47df631a8d9b45697c34b30c78e3eeaaf4077f33f03a601d34cef51a8b228c` |
| Three tools | `2bb216dc18aa3bbc64a5598306ac55f670b24df6e3dfeb5cf477ff58dfda64ba` |
| Two tools | `e21b619259f886c93f4993166bee07545724b33b882f0300e6a4404414839d91` |
| `recall` alone | `596f1ea11d1eef841fe9c8f135ef807c48ca2a7710a634ca5669fe4ec746abd5` |
| `remember` alone | `a8b97570bd5c7127fea5f2b3ce6dc9e686937d7505c0d8bb081fd7a1363ec891` |
| `retract` alone | `619e3c29e0b422ebc5527719a1d197445eb363f3680af89abffe5b011a007731` |

The [13 December capture](AGENT_MEMORY_CATALOG_2026-12-13.json) names
a binary starting with `909adf8d`. The [pinned v2 control](AGENT_MEMORY_INCUMBENT_2026-12-13.md#pinned-debug-binaries-targetdebug)
starts with `d92dc21f`. Both arms in the [development fixture](../../evals/paired/agent-interface-v1/README.md)
pair that second binary with the first capture's catalog hash. Recheck
each actual binary under the same grants, host and model before claiming
token savings or a change in [task completion](README.md#separate-qualification-work).
