# MCP protocol contract and coverage — v3

This guide maps the v3 source contract to repository tests. It is not certification,
a complete normative audit, or evidence that every client interoperates.
Use [HTTP validation](HTTP_RELEASE_GATE.md) for reproduction and the
[client matrix](HTTP_INTEROP_MATRIX.md) for separately recorded client runs.
The [v2 coverage map](CONFORMANCE_V2.md) preserves the dated eight-tool,
external-suite and OAuth experiments; those results do not qualify v3.

## Catalogs and access

An ordinary connection exposes only the permitted subset of `remember`,
`recall` and `retract`. The separate operator catalog exposes `open_app`,
`app_command` and `resolve`. No connection combines all six, and the old
`ingest`, `extract`, `invalidate`, `explain` and `assemble_context` names
are absent from both catalogs. Tests that call Rust compatibility methods
directly cover those methods only. Discovery and dispatch require wire tests.

| Catalog | Tool | Access | readOnlyHint | destructiveHint | idempotentHint | openWorldHint |
| --- | --- | --- | --- | --- | --- | --- |
| Agent | `remember` | `memory:write` | false | false | false | false |
| Agent | `recall` | `memory:read` | true | false | true | false |
| Agent | `retract` | `memory:retract` | false | true | true | false |
| Operator | `open_app` | Read and write; see connection policy below | false | false | false | false |
| Operator | `app_command` | Read and write; withdrawal actions also require retract | false | true | false | false |
| Operator | `resolve` | Write, within the operator connection policy | false | false | false | false |

Annotations describe tool effects, not authorization. `remember` without a
retry key creates a new observation, so its idempotent hint is false.
`retract` changes current visibility while preserving history. `open_app`
creates a session; ingestion review with `source_text` also stores a draft.
`resolve` can create an entity or add a spelling. `app_command` covers
mutating actions even when some commands only inspect or close a session.

Stdio defaults to all three local grants. Set
`MEMORY_MCP_STDIO_GRANTS` to a nonempty comma-separated subset to restrict
both discovery and direct dispatch. `MEMORY_MCP_STDIO_CATALOG=operator`
requires `mcp-apps` and all three local grants. This is local process
configuration, not remote authentication.

HTTP `/mcp` authenticates Bearer API keys or configured OIDC access tokens.
Grants apply to API keys as well as OAuth scopes. A missing grant is not
inferred from account membership; ordinary newly issued API keys default
to read and write, without retract. An operator instance additionally
requires `mcp-apps`, `MEMORY_MCP_HTTP_OPERATOR_KEY_IDS`, a listed API-key
ID and read/write grants; OIDC bearers and unlisted keys cannot use it.
App sessions are bound to their creating credential. Do not select tenants
or namespaces through arguments. See [operator setup](../../README.md#operator-connections)
and [credential rotation](CREDENTIAL_ROTATION.md).

Evidence: [agent_wire.rs](../../crates/memory-mcp/tests/agent_wire.rs)
`modern_catalog_matches_the_built_artifact`, `http_catalog_matches_the_built_artifact`,
`handshake_catalog_matches_the_built_artifact`, `candidate_discovery_excludes_legacy_surfaces`;
[stdio_source_authority.rs](../../crates/memory-mcp/tests/stdio_source_authority.rs)
`stdio_grants_read_only_filters_discovery_and_refuses_direct_mutation`,
`operator_stdio_is_separate_from_agent_routes`, `operator_catalog_describes_session_effects_and_arguments`;
[agent_key_grant_upgrade.rs](../../crates/memory-mcp/tests/agent_key_grant_upgrade.rs)
`withdrawal_downgrade_invalidates_a_warm_replica_and_its_existing_principal`.

## Schemas, results and limits

`tools/list` supplies input and output schemas generated for JSON Schema
2020-12. Discover these schemas with the same credential used for calls.
The agent inputs reject unknown fields. `remember` accepts an `items` array
and an optional exact-batch `idempotency_key`; malformed positions can be
rejected without discarding valid siblings. Attribution and RFC 3339
observation/validity times are explicit. A literal path or URL stays source
text: submitting it does not authorize file reads or network fetching.

`recall` accepts `query` for required terms, `hints` as one string of optional
clues, or both. Hints-only searches are valid. Explicit `ids`, snapshot/window
selectors and detail levels support evidence inspection. A continuation sends
`cursor` alone. `page_size` is an integer from 1 to 64 and requires
`detail="overview"`. A lead or partial match is not confirmation; use the
returned ID and snapshot to inspect evidence. `retract` takes IDs and a
nonempty reason. Missing or inaccessible evidence uses `unavailable`.

Agent results use `structuredContent`: per-position write/withdrawal
receipts, evidence pages, or actionable errors with `code`, `message`,
optional `field` and `retryable`. Check per-position rejection even when
`isError` is false. Top-level agent validation failures use `isError=true`.
Operator successes retain the `ToolResponse` envelope. Tool failures,
including invalid tool arguments and missing App Sessions, set `isError`
and return `message` and `data` in `structuredContent`. The text block
contains the same JSON. Each operator output schema covers both outcomes.
Malformed JSON-RPC or method parameters, unknown methods, missing client
capabilities and protocol failures remain protocol errors. A tool execution
error is not interchangeable with an HTTP failure status.

Operator schemas expose app/action enums and conditional requirements:
inspector targets, diff bounds, graph endpoints, and exactly one ingestion
source. `dry_run=true` is accepted only for supported preview actions;
review edits can change items even with an empty patch. `commit_review`
(and its `commit_ingestion_review` alias) writes both approved and edited
items and closes the session. Approval and rejection validate every ID before
changing any item. Each changed item appears once in `updated_item_ids`.
An unchanged status and reason produce no entry.

The inspector reads current records. It rejects `as_of`. A graph pins the
supplied `as_of` or the time it opened for both validity and recording.
Expansion and edge details use that same cutoff. Withdrawals still apply.
Reopen an older session that lacks a cutoff. Only a visible path can
supply context. An absent entity cannot form a path to itself. Edge
metadata omits an invalidation recorded after the cutoff. Reopen a graph
after a withdrawal invalidates a cached edge. A diff requires two timestamps
and a matching record ID for a specific entity, episode or fact. It uses `valid` by
default or `ingested` for the recording axis. Invalid dates and axes
return tool errors.

On stdio, omit `ttl_seconds` to keep the session open until it closes.
A supplied lifetime must be positive and yield an RFC 3339 expiry.
The server checks it before an inline review can store a draft.
HTTP applies its own lifetime policy. See the [app guide](../../skills/memory-apps/SKILL.md).

Stdio serializes commands on the same session. HTTP reserves the reviewed
version before writing facts. Once reserved, the selection is frozen and a
competing cancellation or edit fails. Closing the session and publishing its
invalidation share a transaction. Fact writes can precede this transaction.
If interrupted, retry `commit_review` on the same unexpired session to finish
the selection using deterministic fact IDs. A validation failure before
reservation leaves the session editable. A successful terminal command has
no resource URI and reports that the session is closed.

| Boundary | Current limit or policy |
| --- | --- |
| Observation batch | 1–64 positions; each observation content at most 256 KiB UTF-8 |
| Retry key / withdrawal reason | At most 512 / 4,096 UTF-8 bytes; nonempty |
| Recall search text | `query` and `hints` together at most 4,096 UTF-8 bytes |
| Recall / withdrawal selection | At most 64 IDs; public references are bounded at admission |
| Recall page | 32 KiB serialized structured payload budget; continuation and limitations remain explicit |
| Negotiated remember arguments | 8 MiB serialized argument ceiling with the default synchronous policy; synchronous threshold defaults to 1 MiB |
| Tool call window | 1,000 calls per fixed 60 seconds per runtime; process-local, not a distributed quota |
| Stdio framing | 16 MiB per line, bounded drain/recovery after an oversized line |
| Stdio legacy batch | At most 64 members, 8 pending batches, 16 MiB buffered response per batch |
| HTTP defaults | 8 MiB request body; 20 preflight requests / 64 MiB retained input; 256 admitted requests; 2-minute request deadline |
| HTTP legacy batch | At most 64 members; one buffered member reply of at most 8 MiB; upload limit is independent of reply capacity |

A configured synchronous threshold above 8 MiB also raises the argument
parser allowance. Runtime byte checks remain authoritative for multibyte and escaped input;
JSON Schema `maxLength` does not replace UTF-8 byte validation. HTTP body
policy also includes the JSON-RPC envelope, so an 8 MiB application ceiling
does not guarantee that the default HTTP upload policy accepts that envelope.
HTTP admission, deadlines and subscription/task settings are configurable;
see [configuration](../../README.md#configuration) and
[defaults in source](../../crates/memory-mcp/src/http/config/parse.rs).

Evidence: [agent_contract.rs](../../crates/memory-mcp/tests/agent_contract.rs)
`selector_contract`, `observation_contract`, `withdrawal_contract`,
`recall_schema_distinguishes_validity_from_recording_time`;
[hints.rs](../../crates/memory-mcp/tests/agent_contract/hints.rs)
`overview_page_size_is_discoverable_with_its_bounds_and_detail_requirement`,
`overview_page_size_preserves_the_byte_limit_before_the_requested_count`;
[agent_wire.rs](../../crates/memory-mcp/tests/agent_wire.rs)
`candidate_task_argument_below_limit`, `candidate_task_argument_at_limit`,
`candidate_task_argument_above_limit`, `candidate_http_maximum_receipts_preserve_every_position`.
The [stdio operator scenarios](../../crates/memory-mcp/tests/stdio_source_authority.rs)
check the advertised success and failure variants, missing sessions and
malformed tool arguments. The historical v2 Ajv run does not establish
conformance for the v3 catalogs.

## Revisions and transports

The current rmcp dependency is 3.17.0. Discovery advertises the revisions
known to this pinned SDK: `2024-11-05`, `2025-03-26`, `2025-06-18`,
`2025-11-25` and `2026-07-28`. Advertising a revision is not a claim that
every optional feature or historical transport binding is implemented.
In particular, this HTTP service uses `/mcp` Streamable HTTP; it does not
provide the old separate HTTP+SSE endpoint pair.

Modern `2026-07-28` calls use `server/discover` or inline requests carrying
`params._meta` protocol version and client capabilities. `clientInfo` is
optional. HTTP mirrors routing fields into `MCP-Protocol-Version`,
`Mcp-Method` and applicable `Mcp-Name`; task operations also mirror task IDs.
Contradictory or repeated routing headers are refused. Unsupported versions
return `-32022` and the supported list, header disagreement `-32020`.
Malformed known methods return `-32602`; unknown or unavailable methods
return `-32601`. Modern lifecycle `initialize` and `ping` are unavailable.

Legacy clients initialize and use the negotiated handshake-era revision;
unsupported initialization proposals fall back to a supported legacy
revision. Both eras reach the same grant-filtered catalog. HTTP emits no
session/resume headers: GET and DELETE on `/mcp` return 405. A supported
HTTP notification returns 202 with an empty body. SSE replies are scoped
to the POST and carry the request ID. Stdio uses newline-delimited JSON-RPC;
stdout contains no ordinary log text.

Only `2025-03-26` accepts JSON-RPC batches. Stdio dispatches members through
rmcp and collects ordinary replies into an array, omitting notifications
and canceled obligations. Initialization can itself be in the first batch.
Numeric IDs such as `1.0` normalize consistently with the SDK. HTTP invokes
the ordinary preflight/auth/grant/quota stack per member, sequentially,
and streams member replies through SSE. Backpressure defers later dispatch;
dropping the body releases pending work and input reservations. The outer
request deadline applies across dispatch and response consumption. Neither
transport obtains batch support by bypassing authorization.

Evidence: [http_proto_conformance.rs](../../crates/memory-mcp/tests/http_proto_conformance.rs)
`server_discover_advertises_every_known_revision`,
`unsupported_initialize_proposal_negotiates_legacy_revision`,
`unknown_modern_version_is_refused_with_the_supported_list`,
`conflicting_repeated_method_headers_are_rejected_over_http`,
`no_mcp_session_resume_headers_are_emitted`, `both_eras_reach_the_same_tools`;
[http_legacy_batch.rs](../../crates/memory-mcp/tests/http_legacy_batch.rs)
`legacy_batch_scope_refusal_does_not_discard_successful_siblings`,
`legacy_batch_reserves_ingest_quota_for_each_member`,
`legacy_batch_stream_defers_later_dispatch_and_releases_capacity_on_drop`,
`legacy_batch_stream_preserves_shorter_outer_deadline_after_headers`,
`legacy_batch_response_has_independent_bounded_capacity`;
[stdio_source_authority.rs](../../crates/memory-mcp/tests/stdio_source_authority.rs)
`legacy_stdio_initial_batch_negotiates_and_dispatches_requests`,
`legacy_stdio_batch_dispatches_mixed_members_through_grants`;
[stdio transport integration tests](../../crates/memory-mcp/src/cli/runtime/stdio_transport.rs)
`cancellation_releases_batch_siblings_and_pending_slots`,
`integral_numeric_batch_ids_match_sdk_normalized_replies`,
`oversized_line_is_drained_before_the_next_request`.

## Subscriptions and optional extensions

| Surface | Advertised and implemented behavior | Deliberate limit |
| --- | --- | --- |
| Agent resources / Skills | Read-granted agents discover grant-filtered skills, use `skills/list`, `skills/get` and read manifest files as resources | Skills is beta; optional `resources/directory/read` is not advertised |
| Agent subscriptions | `subscriptions/listen` is unavailable. Stdio returns `-32601` and authorized HTTP returns 404 with `-32601` | Ordinary resource reads do not open streams |
| Operator modern HTTP | With the durable backend, discovery advertises resource subscriptions; `subscriptions/listen` acknowledges updates for owned app sessions and the `graph`, `inspector`, and `ingestion_review` roots | The `diff` and `lifecycle` roots, list-change and task filters are omitted; authorization is rechecked during the stream |
| Operator modern stdio | Accepts a listen request and acknowledges an empty supported filter; cancellation/EOF releases it | No resource-change or task-status notifications are delivered |
| Operator legacy HTTP / stdio | Ordinary resources and operator tools remain available | Legacy initialization does not advertise `resources.subscribe`; legacy `resources/subscribe` and `resources/unsubscribe` are unavailable |
| Tasks | Modern remember can return a task when serialized arguments exceed the synchronous threshold and both sides support Tasks; poll/update/cancel use credential-scoped task operations | No task status notification delivery; taskIds are not acknowledged |
| App sessions | `mcp-apps` provides operator workflows and HTML session resources | Does not advertise `io.modelcontextprotocol/ui`, MCP Apps tool/resource metadata or `text/html;profile=mcp-app` |

HTTP checks authentication and grants before reporting an
[unavailable method](https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/streamable-http).
After access checks, an unsupported protocol version on `subscriptions/listen`
returns `-32022` with `requested` and `supported` on both catalogs, before
the server checks the subscription filter. Agent requests do not consume
subscription capacity. On the operator route with a supported version, a
malformed filter returns 400 with `-32602`. A concrete session requires
the opening credential and both expiry deadlines must still be in the future.
An inaccessible session returns 403 before the stream opens.

The HTTP listener reads the durable log in sequence order, at most one
queue capacity per poll (up to 256 events). Updates to the same URI can
coalesce. A full batch leaves later records available for the next poll.
A blocked send has a five-second deadline.

On a supported listen route, nonempty `taskIds` requires the client Tasks
extension capability even when task notifications cannot be delivered.
Invalid `taskIds` reports `-32602`. A missing or malformed capability object
reports `-32021` with `requiredCapabilities`. An empty array requires no Tasks
capability.

Task availability depends on the write grant and backend. HTTP uses durable
remember tasks; local stdio tasks live in the process. Without negotiated
Tasks, an oversized modern remember returns `-32021` before retry-key
reservation. Successful keyed writes converge with their task retries.
HTTP tasks survive disconnect, recover a canceled prefix and respect current
worker authority. Retained v2 extraction task results have compatibility
reads until expiry; this does not restore an `extract` tool to the agent
catalog. Poll for terminal state: cancel acceptance is not proof that no
work committed, and a task completed before cancellation retains its result.

Evidence: [agent_wire.rs](../../crates/memory-mcp/tests/agent_wire.rs)
`agent_http_subscription_method_is_unavailable`,
`operator_subscription_rejects_malformed_resource_uri`,
`operator_advertises_subscriptions_only_for_modern_discovery`,
`candidate_local_task_converges_with_synchronous_keyed_write`,
`candidate_http_queued_remember_survives_disconnect`,
`candidate_http_revoked_worker_cannot_write_or_poison_retry`,
`candidate_http_recover_cancelled_prefix_and_resume`,
`candidate_http_retained_extract_is_readable_only_until_expiry`;
[agent_authority.rs](../../crates/memory-mcp/tests/agent_authority.rs)
`unavailable_subscription_precedes_admission`,
`operator_subscription_requires_the_opening_key`,
[http_proto_conformance.rs](../../crates/memory-mcp/tests/http_proto_conformance.rs)
`subscription_does_not_acknowledge_unowned_session`,
`subscription_delivers_only_requested_session_invalidation`,
`disconnected_subscription_releases_http_admission_slot`,
`task_subscription_authentication_precedes_capability_rejection`;
[stdio_source_authority.rs](../../crates/memory-mcp/tests/stdio_source_authority.rs)
`modern_stdio_skill_manifests_match_served_resources`,
`modern_stdio_does_not_acknowledge_unsupported_task_notifications`,
`modern_stdio_empty_task_subscription_does_not_require_task_capability`;
[shared validation](../../crates/memory-mcp/src/mcp/method.rs)
`empty_task_filter_does_not_require_task_capability`,
`malformed_task_capability_does_not_authorize_task_filter`.

## Product checks and official results

The [optional CI profile](../../.github/scripts/product-tests.sh) runs the HTTP
protocol target and selected stdio subprocess tests. Both use the product
catalogs. The [shared assertions](../../crates/memory-mcp/tests/common/mcp_contract.rs)
check JSON text against structured tool output, tool errors, complete results,
private zero-TTL caching and the published template for a live session.
The operator tests read HTML, close the session and verify that the URI
stops working. HTTP also checks `remember` above the synchronous threshold
without client Tasks support (400 with `-32021` and `requiredCapabilities`).

Run the external CLI separately on each isolated HTTP catalog with
`server --requirements 2026-07-28`. Use a fresh output directory per run.
Keep the original `checks.json` files even when the runner exits nonzero.
The [report command](../../crates/xtask/src/mcp_report.rs) reads the results
from runner 0.2.0 without contacting a server or using credentials.

```sh
cargo gc run --quiet --locked -p xtask -- mcp-report --catalog agent "$AGENT_RESULTS" > agent.json
cargo gc run --quiet --locked -p xtask -- mcp-report --catalog operator "$OPERATOR_RESULTS" > operator.json
```

Each command writes JSON and exits nonzero for scored failures, failures
of locally required checks (including wire schemas on unscored probes),
skipped locally required checks, or an incomplete run. A required skip means the
report lacks evidence for that check; skipped unsupported or applicable checks
alone do not trigger this local gate. Run the commands independently. `complete`
indicates only that all 50 scenarios have check records, not that required checks
ran or passed. Duplicate or unknown scenarios,
empty check lists and unknown statuses are rejected. `official` counts
checks by upstream scoring tier. `scored_scenarios` counts scenarios.
`scored_profile` groups the scored checks and `profile` includes the
pending and extension checks too. Each check keeps its original ID and status.

| Local group | Interpretation |
| --- | --- |
| `required` | Direct checks of this profile, including JSON-RPC wire schemas on responses to unsupported requests |
| `applicable` | The behavior exists, but the runner uses a demonstration tool or URI. Check the real operation in CI |
| `unsupported` | The requested behavior is outside the selected catalog, such as prompts, multimedia or multi-round input |

These are local categories. They never alter the official score. A scenario
can mix them. For example, `caching` checks the real resource and tool lists
alongside the unavailable `prompts/list`.

## Official suite run on 2026-12-29

The [MCP conformance runner](https://github.com/modelcontextprotocol/conformance)
version `0.2.0` ran against each v3 catalog on a separate loopback HTTP
server. Both used the CI features, a disposable SurrealDB 4.1.5 instance and
a fixture key with all three memory grants. The runner accepts a URL and has
no bearer option. A local Node preload added the fixture credential only to
that endpoint's requests and paced traffic below the key limit. It did not
change requests' JSON, routing headers, server responses or expected failures.
No failure baseline was used.

The CLI exited with failures on every run. Counts below are individual
checks, including the runner's wire-schema checks. Rows overlap. The
[2026-07-28 requirement set](https://github.com/modelcontextprotocol/conformance/blob/main/requirements/2026-07-28.yaml)
separates 37 scored server scenarios from 13 pending or extension scenarios.

| Server selection | Scenarios per catalog | Agent passed / failed | Operator passed / failed |
| --- | ---: | ---: | ---: |
| `--requirements 2026-07-28`, scored after the subscription fix | 37 | 75 / 31 | 78 / 31 |
| Same run, unscored | 13 | 31 / 33 | 28 / 36 |
| Earlier `--suite all --spec-version 2026-07-28` | 40 | 92 / 39 | 94 / 37 |
| Earlier `--requirements 2025-11-25`, including unscored | 33 | 36 / 25 | 36 / 25 |

In each modern requirements run 28 of 37 scored scenarios had failures.
Across all 50 scenarios each catalog had two warnings. The agent had six
skipped checks and the operator had three. Returning `-32601` for the
unavailable agent stream moved two failed checks and one successful check
to skipped. The operator still acknowledged its stream. All 46 emitted
wire-schema checks passed per catalog, as did all 14
standard HTTP header checks. With a read/write-only operator key, the
whitespace case gets 403 because its `app_command` omits the action. That
requires the withdrawal grant too. See the [grant check](../../crates/memory-mcp/src/http/middleware/auth.rs).

Among the 37 scored scenarios, all 72 agent and 75 operator checks classified
as `required` passed. The agent had five `applicable` and 26 `unsupported`
failures. The operator had six and 25 respectively because it publishes
session templates. These counts describe the local interpretation of the
same 31 failures in each catalog.

The scored failures include named demonstration tools and resource URIs,
prompts, completion and multi-round requests. Caching checks include
`prompts/list`. The stateless scenario expects diagnostic tools and an
acknowledged subscription. Only the operator catalog supports that stream.
The unscored scenarios also assume specific Tasks fixtures, custom header
annotations and a demonstration schema tool. These results remain failures
in the suite. Adding demonstration routes to the live catalogs would violate
the [agent contract](../adr/0087-minimal-agent-memory-interface.md).

The server runner targets HTTP. A separate probe launched both binaries,
checked discovery and resource reads against the [published schema](https://github.com/modelcontextprotocol/modelcontextprotocol/blob/main/schema/2026-07-28/schema.json),
and validated real tool results against each discovered output schema using
Draft 2020-12. Per transport it checked six successes, nine tool errors,
JSON text parity and nine refused names per catalog. These samples cover
the product tools. They cannot establish full certification or replace
the failed suite scenarios.

## Evidence boundaries

On 2026-12-27, the focused stdio work passed six controlled transport/shared
validation tests and five subprocess regressions with two test threads.
An earlier 25-way subprocess attempt hit startup timeouts; it does not
establish parallel startup capacity. Use bounded test concurrency.
On the same date all 29 HTTP batch tests and all 78 HTTP protocol tests
passed locally with the CI feature set and two test threads. A separate
stdio probe used Python jsonschema with Draft 2020-12 and format checking.
It validated the input and output schemas of all six tools, representative
requests and successful results, and JSON text against structured content.
These samples cannot cover every argument combination or client.

Use the release commit's CI logs for shipping checks. This guide records
no complete client-version matrix, production proxy qualification or
capacity certification for v3. The dated v2 experiments remain
[historical evidence](CONFORMANCE_V2.md). HTTP cancellation tests that use
an in-process router or controlled transport do not prove direct TCP/proxy
disconnect behavior. Optional prompts, completion, sampling, roots and
modern logging are not advertised product features.

Specification references: [versioning and compatibility](https://modelcontextprotocol.io/specification/2026-07-28/basic/versioning),
[transport bindings](https://modelcontextprotocol.io/specification/2026-07-28/basic/transports),
[2025-03-26 batches](https://modelcontextprotocol.io/specification/2025-03-26/basic/transports),
[cancellation](https://modelcontextprotocol.io/specification/2025-03-26/basic/utilities/cancellation),
and [Skills beta](https://skills.extensions.modelcontextprotocol.io/specification/beta/skills).
