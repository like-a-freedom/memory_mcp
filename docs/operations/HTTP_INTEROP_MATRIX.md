# HTTP interoperability matrix

No v3 client and version pair has a recorded pass here. The
[server checks](HTTP_RELEASE_GATE.md) and [earlier conformance runs](CONFORMANCE.md)
answer separate questions. Record a client result only after testing
that release against a running HTTP deployment.

## How a row becomes `Pass`

1. Pin the client and server versions. Record the proxy, enabled
   methods, public path prefix and requested protocol revision. Check
   [streaming and access to metrics](HTTP_RELEASE_GATE.md#proxy-streaming).
2. Discover the server using the client's [protocol revision](../adr/0071-dual-era-mcp-http-profile.md).
   For `2026-07-28` use `server/discover` and verify capabilities. For
   `2025-11-25` use `initialize` and verify the negotiated version.
   Expect no `Mcp-Session-Id`.
3. Check `tools/list` against the [grants](../../README.md#mcp-tools).
   In a disposable account with write and read access, call `remember`
   with a synthetic observation. Verify the receipt. Call `recall` by
   public ID and check the returned text and ID. Check tool errors
   even when HTTP returns 200.
4. Send a supported notification. Expect 202 and an empty body.
   For an SSE request, check that the final response carries the request ID.
5. Record the outcome of each step. If a client cannot exercise a
   step, say which one. Keep that row open.

## Matrix

| Client to check | Version | Protocol | Discovery | Tools | Notification | SSE | Result | Evidence |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Zed | — | — | — | — | — | — | Not run | — |
| Claude Code | — | — | — | — | — | — | Not run | — |
| Cursor | — | — | — | — | — | — | Not run | — |
| Python SDK | — | 2025-11-25 | — | — | — | — | Not run | — |
| Python SDK | — | 2026-07-28 | — | — | — | — | Not run | — |
| TypeScript SDK | — | 2025-11-25 | — | — | — | — | Not run | — |
| TypeScript SDK | — | 2026-07-28 | — | — | — | — | Not run | — |
| Go SDK | — | 2026-07-28 | — | — | — | — | Not run | — |
| Inspector | — | — | — | — | — | — | Not run | — |

## Updating a row

Add one row per client build and protocol. Use the actual version or
commit and negotiated revision. Link a sanitized record under
`docs/operations/interop-evidence/<client>/<date>/`. Include errors and
unverified steps. Omit tokens, keys, private hostnames and memory
content. A test of one revision covers only that revision.
