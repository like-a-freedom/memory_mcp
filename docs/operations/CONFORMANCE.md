# Protocol Conformance Coverage Map

> Historical v2 coverage. The eight-tool results below do not qualify v3.
> Use [the v3 contract](../../README.md#mcp-tools) and the [remaining checks](../superpowers/plans/2026-12-14-agent-memory-qualification-and-cutover.md)
> when assessing a v3 deployment.

## Audit boundaries (2026-12-12)

The comparison target is MCP `2026-07-28`, its legacy compatibility rules,
and the beta Skills extension. The table below is a test index, not proof of
complete conformance. Optional client-side capabilities and unadvertised
extensions are not server requirements.

On 2026-12-12, the `http_proto_conformance` integration target passed 77
tests with `streamable-http,mcp-apps,test-fixtures` and two test threads;
one legacy batch test remained ignored. This is coverage of that target, not
an exhaustive conformance result.

- Selected scenarios from the [official MCP conformance suite](https://github.com/modelcontextprotocol/conformance)
  were run on 2026-12-12 against the test-fixtures HTTP server through a
  loopback gateway that adds the test API key and forwards request headers and
  bodies. This does not test authentication or the direct network path.
  `tools-list` passed 4/4, `resources-list` 2/2 and
  `sep-2164-resource-not-found` 4/4. `http-header-validation` passed 14/14,
  `server-sse-multiple-streams` 2/2, and `dns-rebinding-protection` 2/2
  after allowing the test client's exact Origin in the server configuration.
  The custom-header scenario could not exercise its five checks because no
  tool advertises `x-mcp-header`; its wire-schema check passed. These runs use
  a gateway and do not test repeated raw headers or a direct TCP disconnect.
  The `json-schema-2020-12` scenario requires a named demonstration tool and
  therefore could not assess the product's schemas. Separately, Ajv 2020
  compiled the actual input and output schemas of all eight tools returned by
  `tools/list`. Unknown formats, including `date-time` and integer formats,
  were ignored; this checks schema compilation, not response values or format
  validation. In separate loopback HTTP runs, Ajv also validated one successful
  structured response from each of the eight tools against the schema returned
  by `tools/list`, with format validation disabled. The `mcp-apps` run opened
  and closed an ingestion-review session; the `invalidate` run first extracted
  a fact. Error responses were not validated against these output schemas.
  `server-stateless` passed 24/28; its four
  remaining checks reported that named diagnostic tools were absent. `caching`
  passed 7/8; its remaining check calls `prompts/list`, which this server does
  not advertise. `resources-templates-read` requires a specific test fixture
  URI absent from this product. These are selected results, not a full suite
  run or a conformance claim.
  On 2026-12-12, npm's default release `0.1.16` did not recognize
  `2026-07-28`; prerelease `0.2.0-alpha.12` could list its frozen requirements
  with `conformance list --requirements 2026-07-28`. Its server command did
  not offer an authorization-header option, whereas this server requires
  credentials. The upstream
  [DNS-rebinding scenario](https://github.com/modelcontextprotocol/conformance/issues/535)
  also has a reported coverage gap: a combined Host/Origin rejection does not
  prove the required Origin check. The separate Origin tests below remain
  necessary even if that official scenario passes.
- Modern requests without optional `clientInfo` are accepted over HTTP and
  stdio; required protocol version and client capabilities remain separate.
- HTTP version negotiation, request/header agreement, tool discovery, and
  rejection cases have black-box coverage below. Modern `initialize` has the
  diagnostic gap documented in the table; a dual-era server is not subject to
  the modern-only server's SHOULD for that diagnostic.
- Legacy `2025-03-26` initialization is accepted, but JSON-RPC batches
  valid in that revision are rejected on HTTP by preflight and on stdio by
  rmcp. The ignored `legacy_2025_03_batch_requests_are_served` and
  `legacy_stdio_2025_03_batch_requests_are_served` tests reproduce the gap.
  HTTP batch support must preserve per-operation authorization and admission;
  simply bypassing preflight would not be safe.
- On stdio, `resources/read` without the required `uri` is dispatched by
  rmcp 3.13.0 as an unknown custom method and returns `-32601` instead of
  `-32602`. The ignored
  `modern_stdio_read_resource_without_uri_reports_invalid_params` process test
  reproduces this. An [upstream fix](https://github.com/modelcontextprotocol/rust-sdk/pull/1375)
  is open; this observation does not establish the behavior of every method
  or transport.
- Header mismatches return HTTP 400 and JSON-RPC `-32020` with the request ID.
  Encoded `Mcp-Name` values are decoded before comparison; malformed or
  conflicting encoded names and repeated routing headers are rejected.
- Skills advertise the extension and resources and have HTTP coverage for
  discovery, list, get and file reads. The manifest's digest and frontmatter
  are checked against embedded content in the skill module. A modern stdio
  process test also reads every file in every advertised manifest and verifies
  its size and digest. The extension is beta and directory reading is not
  advertised. An HTTP test verifies that `skills/get` rejects an unknown
  skill URI with `-32602`.
- A modern stdio subprocess is checked without a handshake for discovery,
  skill listing, resource reads, per-request version and metadata validation
  after an initial request, and opening and cancelling an empty subscription. A
  process test also verifies that a requested skill resource is omitted from
  the acknowledged filter: stdio does not deliver resource-change events.
  Two concurrent subscriptions receive acknowledgments correlated to their
  respective numeric and string request IDs. A controlled in-memory
  stdio-framed connection also verifies that cancelling
  an in-flight extraction stops its handler without sending a response and
  leaves the connection usable. Closing stdin after discovery or while a
  subscription is active exits successfully. This is not a full stdio
  conformance test.
  On 2026-12-12, the `modern_stdio` process-test subset passed 20 tests
  sequentially; two tests for the rmcp `taskIds` limitation were ignored.
  A parallel run timed out waiting for subprocess responses, so the passing
  result used `--test-threads=1` and does not establish parallel-run stability.
- Dropping an HTTP request before its first response stops an in-flight
  extraction through the rmcp transport. This controlled integration test
  exercises transport dispatch with embedded storage; it does not cover a
  TCP disconnect or middleware surrounding production dispatch.
- A live HTTP test closes a subscription response and verifies that its
  admission slot becomes available to a new subscription.
- Resource and resource-template lists return all entries in one page and
  reject unissued cursors with `-32602`; protocol-level regression tests
  cover both methods.
- Validation failures from `ingest`, `extract`, `explain`, `resolve`,
  `invalidate`, `assemble_context`, `open_app` and `app_command` return tool
  results with `isError`; internal failures remain JSON-RPC errors. Task-backed
  extraction completes with the same tool error, including after recovery of a
  durable task. Invalid argument types are reported consistently whether the
  client declares Tasks or not. Previously saved successful task results remain
  readable. Internal app-session failures remain server errors rather than
  being relabelled as invalid user input. MCP transport tests also cover the
  durable session limit and transient failures when opening the inspector and
  executing a graph command. A storage test covers stale session versions with
  the outbox enabled and checks that no extra event is published.
- Tool calls share a fixed 1,000-per-minute limit within each server runtime;
  transport tests verify the limit across handler clones, the protocol error
  for unknown tools at the limit, and recovery after the window expires. A real
  HTTP test exhausts one OAuth tenant's limit and verifies another tenant's
  API-key request remains available. This is process-local, not a distributed
  quota across replicas or runtime eviction.
- Missing resources include the requested URI and return `-32002` to legacy
  clients and `-32602` to modern clients. Stdio and HTTP tests cover both
  revisions; stdio also covers missing app sessions with `mcp-apps` enabled.
- Durable task cancellation remains working until a terminal outcome is
  known; a completed-before-cancel task exposes its completed result.
  Task views use the stored update timestamp.
- Expired `cancel_requested` leases are recovered; already committed artifacts
  are left for reconciliation. The artifact write and fenced task-row update
  share a transaction; a controlled race test checks that a worker whose lease
  was recovered cannot subsequently write an artifact.
- MCP task reads and cancellation are limited to extract tasks; operator
  re-embedding tasks in the same tenant store are not exposed through MCP.
  Durable task updates ignore unsolicited input responses for known tasks,
  which never request client input.
- A repeated durable extract request can reuse a task; its initial response
  reflects that task's persisted status and timestamps, including terminal
  states and retention TTL, rather than inventing a new working state. Expired
  terminal tasks no longer block a new request; active tasks remain deduplicated.
  A cancelled extraction can be requested again without losing its old status;
  a task completed before cancellation retains its successful result.
- Oversized synchronous extracts from clients without Tasks return `-32021`
  with the required Tasks capability, rather than an invalid-parameters error.
- Task polling is supported. `rmcp` 3.13.0's `SubscriptionFilter` has no
  `taskIds` field and its subscription sink rejects task notifications.
  HTTP checks this field before rmcp deserializes it and rejects requests
  with an invalid `taskIds` type or without the required client capability;
  task notifications themselves are
  not supported or acknowledged. On stdio the SDK discards this field before
  dispatch, so the required missing-capability error is not enforced for such
  requests. Task status notifications are optional; their absence alone is
  not a Tasks conformance failure. The ignored
  `modern_stdio_task_subscription_requires_client_capability` integration test
  records the required response and can be run with `-- --ignored` when
  evaluating an SDK fix. An isolated rmcp prototype that preserved `taskIds`
  and checked client capabilities before acknowledgement passed tests for
  missing and declared capabilities on stdio and HTTP. The prototype
  also passed focused checks for filter serialization, invalid types,
  intersection and subset semantics. It still refuses to acknowledge task
  notifications because rmcp cannot deliver them, and has not been integrated
  or reviewed as an upstream SDK change. A later prototype also handles
  malformed arrays and `null` as invalid parameters (`-32602`): it passed
  14 stdio tests, nine HTTP Tasks tests, the rmcp library suite (337 tests),
  and workspace Clippy in an isolated checkout. The ignored
  `modern_stdio_invalid_task_subscription_reports_invalid_params` test records
  the requirement still unmet by the dependency used by this project.
- Modern cache hints were verified on HTTP discovery, tools and resource
  listing, resource templates and reads, and on stdio discovery and reads.
- HTTP task polling is tested for a mismatched routing header, a missing
  client Tasks capability, and an unknown task ID.
- Open OAuth subscriptions recheck token expiry as well as account status at
  the configured interval. The server does not introspect OAuth revocation.
- The HTTP subscription checks authorization and concrete resource ownership
  and captures the durable outbox position before rmcp acknowledges the filter.
  The listener rechecks authorization after establishment. Ownership is
  validated before acknowledgment, so a session closed after admission can
  still deliver its closing event from the outbox.
  Unsupported list-change notifications are omitted from the acknowledged
  filter, including when no requested notification type can be honored.
  Without `mcp-apps`, resource subscriptions are omitted and the resulting
  empty stream remains open until cancellation.
  A live HTTP test closes two app sessions and verifies that the subscribed
  session's outbox event is delivered with the requested URI and subscription
  ID, while the other session's earlier event is filtered out.
- On HTTP shutdown, the server sends a cancellation notification followed by
  a successful completion, both carrying the subscription ID. This path and
  resource release are covered by
  `subscription_eviction_releases_unrelated_tenant_runtime_dependencies`.
  Controlled transport tests also cover client disconnect during a pending
  outbox poll and notification followed by an error after a poll fails.
- The optional app surface serves HTML session resources, but does not yet
  advertise the MCP Apps extension or link `open_app` to a UI resource via
  tool metadata. Session snapshots use `text/html`, not the MCP Apps media
  profile. Dynamic session text is escaped inside the HTML data block.
- Durable extract task polling wraps the stored payload in the original MCP
  tool-result shape. A protocol-level test checks the result and update time;
  failed extractions preserve the synchronous JSON-RPC error code, message and
  data. Older persisted errors without a code fall back to `-32603`.
  Invalid persisted extraction parameters and service initialization failures
  terminate the task as failed instead of leaving it running until lease expiry.
- OAuth scope enforcement uses the validated JSON-RPC method and tool name.
  `memory:read` permits discovery and read operations; `memory:write` is
  required for mutations, including `resolve`. OAuth tokens without the
  required scope receive 403. API keys retain their existing permissions.
  The initial 401 challenge names the scope for the validated operation.
  Deployments must configure their identity provider to issue these scopes;
  previously accepted tokens without them no longer authorize MCP requests.
- OAuth access tokens must name the advertised `public_base_url` resource as
  audience; the browser OIDC audience is checked separately for ID tokens.
  For a resource mounted below a path, metadata is also available at the
  RFC 9728 well-known URL with that path after `oauth-protected-resource`.
  Expired access tokens are refused without clock-skew grace. Operators must
  configure their provider to issue tokens for this resource.
  MCP TypeScript client 2.5.0 discovery was checked against the real HTTP
  server and a local OIDC mock, including a prefixed resource URL. Separately,
  the official JavaScript SDK 1.32.2 discovered a local mock provider, built
  an authorization URL with the challenged scope, resource and PKCE, exchanged
  a fixture code for a signed fixture token, and listed tools on the server.
  The mock does not authenticate a user or validate the authorization code;
  this does not establish full authorization-server interoperability.
- A separate local interoperability run used JavaScript SDK 1.32.2 and
  `oidc-provider` 9.16.1 with automated login and consent. The provider issued
  an authorization code and an RS256 resource-bound JWT through PKCE; the
  client exchanged the code and listed tools on the real HTTP server. This run
  used legacy MCP `2025-11-25`.
- The same flow passed with `@modelcontextprotocol/client` 2.5.0 pinned to
  MCP `2026-07-28`, including issuer validation and persisted discovery state.
  A read-only token was refused for `ingest`; the client requested both read
  and write scopes and successfully retried with the new token. Login and
  consent were automated locally, not exercised through a human-facing UI.
- The tests listed here do not cover every normative requirement or every
  transport/feature combination. In particular, modern stdio, Apps, Tasks,
  subscriptions and cancellation need an independent requirement-by-
  requirement audit before claiming full conformance.

Sources: [MCP versioning](https://modelcontextprotocol.io/specification/2026-07-28/basic/versioning),
[authorization](https://modelcontextprotocol.io/specification/2026-07-28/basic/authorization),
and [Skills beta](https://skills.extensions.modelcontextprotocol.io/specification/beta/skills).

The table maps selected tests in `http_proto_conformance.rs` to the
specification sections they cover.

## Test Coverage

| Test | Spec Section | Description |
|------|--------------|-------------|
| `get_on_mcp_returns_405` | §3.1 | GET on /mcp returns 405 Method Not Allowed |
| `delete_on_mcp_returns_405` | §3.1 | DELETE on /mcp returns 405 Method Not Allowed |
| `disallowed_host_returns_403` | §3.1 | Request with disallowed Host header returns 403 |
| `disallowed_origin_returns_403` | §3.1 | Request with disallowed Origin header returns 403 |
| `health_live_returns_ok` | §17 | GET /health/live returns 200 OK |
| `health_ready_returns_json` | §17 | GET /health/ready returns JSON with status field |
| `no_mcp_session_id_header_is_set` | §3.1 | Response does not include an Mcp-Session-Id header |
| `server_discover_advertises_every_known_revision` | §3.1 | Discovery advertises both the modern and legacy revisions the endpoint serves |
| `legacy_initialize_negotiates_a_legacy_revision_without_a_session` | §3.1 | A legacy `initialize` is served, negotiates a handshake-era revision, and mints no session |
| `legacy_ping_is_served_on_the_legacy_era` | §3.1 | A legacy-shaped request carrying no per-request `_meta` is served |
| `both_eras_reach_the_same_tools` | §3.1 | Legacy and modern clients receive the same eight-tool surface |
| `legacy_tools_call_succeeds_without_the_modern_mirrored_headers` | §3.1 | A legacy `tools/call` executes without `Mcp-Method` or `Mcp-Name`, which are 2026-07-28 headers |
| `legacy_era_never_mints_a_session` | §3.1 | No legacy request sets a session or resume header |
| `legacy_forged_mcp_method_header_is_still_rejected` | §3.1 | A legacy body with a contradicting `Mcp-Method` is rejected |
| `legacy_request_cannot_claim_a_modern_revision` | §3.1 | A legacy-shaped body may not claim a revision that has no handshake |
| `unknown_modern_version_is_refused_with_the_supported_list` | §3.1 | An unknown `_meta` revision returns -32022 listing supported revisions |
| `modern_envelope_initialize_is_refused_without_naming_supported_versions` | §3.1 | Known diagnostic gap: a modern-envelope `initialize` returns -32601 with no supported list |
| `body_over_limit_returns_413` | §3.1 | Request body exceeding limit returns 413 |
| `missing_accept_returns_406` | §3.1 | Request without Accept header returns 406 |
| `header_body_mismatch_returns_header_mismatch_error` | §3.1 | Content-Type header/body mismatch returns error |
| `encoded_mcp_name_reaches_resource_handler` | §3.1 | Base64-encoded `Mcp-Name` reaches the matching resource handler |
| `conflicting_repeated_method_headers_are_rejected_over_http` | Streamable HTTP: Server Validation | Ambiguous repeated method headers produce `-32020` |
| `task_get_requires_matching_task_id_header` | Tasks: Routing Headers | Task routing header must match the task ID |
| `task_get_requires_task_id_header` | Tasks: Routing Headers | Task routing header is required |
| `task_get_requires_advertised_client_capability_over_http` | Tasks: Error Handling | Undeclared Tasks capability produces `-32021` |
| `task_get_unknown_task_returns_invalid_params_over_http` | Tasks: Error Handling | Unknown task produces `-32602` |
| `task_notification_subscription_requires_client_capability` | Tasks: Error Handling | Undeclared Tasks capability produces `-32021` for a mixed subscription |
| `tools_call_requires_matching_mcp_name` | §3.1 | tools/call requires matching `Mcp-Name` tool header |
| `missing_mcp_method_returns_400_before_authentication` | §3.1 | Missing `Mcp-Method` is rejected before auth |
| `missing_mcp_name_returns_400_before_authentication` | §3.1 | Missing `Mcp-Name` is rejected before auth |
| `mismatched_mcp_name_returns_400` | §3.1 | Body and `Mcp-Name` mismatch returns 400 |
| `missing_protocol_version_returns_400` | §3.1 | Missing protocol version is rejected |
| `notification_returns_202_with_empty_body` | §3.1 | Accepted notification returns 202 with no body |
| `forged_subscription_header_cannot_bypass_preflight` | §3.1 | Subscription classification cannot bypass header/body validation |
| `subscription_does_not_acknowledge_unowned_session` | Subscriptions | An unowned session is rejected before the filter is acknowledged |
| `disconnected_subscription_releases_http_admission_slot` | Cancellation | A closed HTTP subscription releases its admission slot |
| `mixed_subscription_acknowledges_only_supported_notifications` | Subscriptions | Supported resource updates survive a mixed filter |
| `subscription_delivers_only_requested_session_invalidation` | Subscriptions | Durable session changes are filtered and delivered with the correct URI and subscription ID |
| `unsupported_only_subscription_acknowledges_an_empty_filter` | Subscriptions | An unsupported-only filter is acknowledged as empty |
| `removed_ping_method_is_not_available` | §3.1 | Removed `ping` method returns method-not-found |

## Running Conformance Tests

```bash
cargo test -p memory_mcp --features streamable-http,test-fixtures \
  --test http_proto_conformance -- --nocapture
```

## Control-plane UI asset packaging

The `streamable-http` profile embeds the compiled Dioxus 0.7 SPA from
inside the backend binary. Build the bundle with the matching Dioxus CLI and
provide its absolute output directory when compiling `memory_mcp`:

```bash
cd crates/ui
dx bundle --platform web --release --out-dir "$PWD/../../target/ui-dist"
cd ../..
MEMORY_MCP_UI_DIST="$PWD/target/ui-dist/public" \
  cargo build --release --features streamable-http
```

The directory must contain a non-empty `index.html`. Asset paths are sorted and
embedded at compile time; the backend does not read the directory at runtime or
fetch missing assets. Providing the bundle is optional: when
`MEMORY_MCP_UI_DIST` is absent the binary still compiles with an
empty UI catalog and does not serve a UI. If the variable is set but the bundle
is malformed (no `index.html`, a symlink, an invalid entry), the build fails
fast rather than silently shipping a UI-less image. The Dioxus CLI is not part
of the Rust workspace dependencies and must be installed separately.

## Notes

- Tests spawn the `memory_mcp_http` binary on an ephemeral port
- Each test is independent and cleans up after itself
- The bootstrap API key is `mem_sk_ak_01234567-89ab-4cde-8f01-23456789abcd_conformancesuite0123456789abcdef`

## Test-fixtures builds

Binaries compiled with `--features test-fixtures` require `MEMORY_MCP_HTTP_TEST_BOOTSTRAP` to be set to a non-empty value, otherwise `HttpConfig::validate` returns `ConfigInvalid` at startup. Production builds (without `test-fixtures`) reject the same variable with the same error so the fixture cannot leak into a release image. The fault-injection variables `MEMORY_MCP_HTTP_TEST_FAULT_POINT` and `MEMORY_MCP_HTTP_TEST_FAULT_AT` are also feature-gated to `test-fixtures` and rejected in production.
