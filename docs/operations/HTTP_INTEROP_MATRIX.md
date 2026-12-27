# HTTP client interoperability — v3.6.0

No v3.6.0 client/version pair has a recorded pass here. The
[repository protocol checks](HTTP_RELEASE_GATE.md) and
[current implementation contract](CONFORMANCE.md) answer separate questions.
An HTTP integration target is not a test of Zed, Claude Code, Cursor or a
released SDK. The [dated v2 client/provider experiments](CONFORMANCE_V2.md)
remain historical and do not establish v3 interoperability or certification.

## How a row becomes `Pass`

1. Pin the client and server versions or commits. Record the transport,
   enabled server features, catalog, grants, authentication method, proxy,
   public path prefix and requested protocol revision. Check
   [streaming and access to metrics](HTTP_RELEASE_GATE.md#proxy-streaming).
2. For `2026-07-28`, discover with `server/discover`, inspect capabilities
   and send the required per-request metadata and mirrored HTTP headers.
   For a legacy revision, use `initialize` and record the negotiated value.
   Verify that the client accepts the server's absence of session/resume
   headers. Advertised revision support does not imply the old separate
   HTTP+SSE endpoint pair.
3. For an agent connection, check the grant-filtered `tools/list` schemas
   and annotations. In a disposable account, `remember` one synthetic
   observation, check its receipt and `recall` its public ID. With explicit
   retract authority, withdraw it and verify visibility changes. A client
   without that grant should observe refusal instead. Check `isError` and
   per-position rejection even when HTTP returns 200.
4. Check a read-only credential: mutation tools must be absent and direct
   calls refused. If assessing operator support, use a separate configured
   operator instance and listed API key; inspect its three-tool catalog,
   open/read/close an app session with the same credential, and check action
   grant enforcement. Do not expect both catalogs on one connection.
5. Send a supported notification and expect 202 with an empty body. Check
   an SSE response's request ID and a clean stream close. For `2025-03-26`
   batch support, include ordinary requests and a notification, verify all
   non-notification replies, and test a refused member without losing valid
   siblings. Later revisions must not send batches.
6. Exercise optional features only when both sides advertise them. For
   Skills, list/get a skill and read a manifest file. For Tasks, force a
   queued remember with a test threshold and poll to a terminal outcome;
   verify retry/cancel behavior. Do not require task notifications, which
   this server does not deliver. For modern operator HTTP subscriptions,
   verify that only the acknowledged owned app-session resource delivers
   an update and closing the stream releases it. Legacy initialization
   does not advertise this subscription facility. The app-session feature
   does not advertise the MCP Apps UI extension.
7. Record each step and its evidence. Mark unsupported optional features
   explicitly. If a client cannot exercise a required step, keep the row
   open and state the gap rather than deriving a pass from server tests.

## Matrix

| Client to check | Version | Protocol | Catalog / auth | Discovery | Tool round trip | Streams / optional features | Result | Evidence |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Zed | — | — | — | — | — | — | Not run | — |
| Claude Code | — | — | — | — | — | — | Not run | — |
| Cursor | — | — | — | — | — | — | Not run | — |
| Python SDK | — | 2025-11-25 | Agent / — | — | — | — | Not run | — |
| Python SDK | — | 2026-07-28 | Agent / — | — | — | — | Not run | — |
| TypeScript SDK | — | 2025-11-25 | Agent / — | — | — | — | Not run | — |
| TypeScript SDK | — | 2026-07-28 | Agent / — | — | — | — | Not run | — |
| Go SDK | — | 2026-07-28 | Agent / — | — | — | — | Not run | — |
| Inspector | — | — | — | — | — | — | Not run | — |

## Updating a row

Add one row per client build, catalog, authentication flow and protocol.
Use the actual version or commit and negotiated revision. Link a sanitized
record under `docs/operations/interop-evidence/<client>/<date>/`; create it
when recording a run. Include refusals, skipped optional features, proxy
settings and unverified steps. Omit tokens, keys, private hostnames and
memory content. A single protocol/client/provider result covers only that
combination, not every OAuth provider or transport.
