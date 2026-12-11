# Tool design

## Discoverability and names

- Map representative user requests to tool candidates. Keep independent capabilities separate when their permissions, ownership, or discovery needs differ; group a deterministic sequence when doing so reduces calls without hiding needed choices.
- Prefer typed discrete tools over a server-side code-execution or generic `call_tool` proxy. Putting code execution inside an MCP server forces nested escaping on Codemode hosts, prevents inner code from calling other servers, and weakens per-tool host approval. Use a stateful code tool only to wrap a widely known SDK for interactive sessions on hosts without harness-side code execution, when a sandbox enforces the security boundary.
- Do not wrap recurring local batch work in MCP when a CLI or standalone script lets humans inspect, version, and replay the procedure without per-step inference.
- Use specific verb–object names and a consistent vocabulary. Avoid synonyms that conceal meaningful differences. Check the MCP naming rules for the negotiated specification revision.
- Choose prefixes based on how target hosts expose and aggregate tools. Avoid redundant prefixes when the host namespaces them; retain disambiguating prefixes when hosts flatten names or users already depend on them. Measure tool selection instead of assuming one naming convention fits every client.
- A public rename can break clients, stored operation identities, audit records, and alerts. Inventory consumers and persisted identifiers; plan aliases or migration when needed. Keep idempotency identities stable across renames.

## Descriptions and schemas

- Explain what a tool does, when to choose it, meaningful boundaries, and available alternatives. Reference only tools that exist. Keep argument types, bounds, defaults, and enums in the schema; add cross-field rules where the agent can see them.
- Set and measure description and discovery budgets for the actual host. Eager and deferred loading have different costs; no universal character limit or tool count applies.
- Use simple schemas, including arrays or nested objects when relationships require them. Specify bounds and unknown-field behavior. Avoid changing accepted inputs without a compatibility plan.
- Align runtime validation with the schema. Document distinctions between similarly named fields and ensure any shared filter and result vocabulary is consistent.

## Annotations

- Set supported annotations to match observable effects: `readOnlyHint` for operations without changes, `destructiveHint` for destructive updates, `idempotentHint` when repeating the same arguments adds no further effect, and `openWorldHint` for interaction with external entities. A read-only tool can still expose sensitive data; an idempotent write can still require approval.
- Treat annotations as client hints. Enforce authorization and validation on the server; verify that target clients interpret the annotations as expected.

## Implementation boundaries

- Keep business operations independent of transport so stdio and HTTP adapters share the same validation and authorization rules.
- Check the installed SDK version and its documentation before choosing registration or transport APIs. Preserve the project's language and dependencies unless migration is in scope.

## Results and errors

- Return the data needed for the next decision, with status, provenance, pagination, or guidance where useful. Follow the negotiated MCP result and error contract, particularly for task handles. Preserve existing response compatibility.
- Return `structuredContent` backed by an `outputSchema` for tools whose outputs clients filter, aggregate, or pass to later calls. Programmatic and Codemode hosts consume JSON directly; prose-only replies force fragile text parsing.
- Keep response shapes identical across empty, small, and maximum-size results. Agents often probe a few items to inspect the schema before running a batch script; switching fields or format by result size to save tokens breaks the batch script.
- Make guidance specific to the returned result and refer only to available actions. Explain partial results and continuation semantics. Do not advertise unpopulated fields; when historical data is legitimately absent, distinguish unknown from empty according to the documented contract.
- Give numeric results the denominator, time range, or freshness needed to interpret them. Do not add unrelated metadata to every result.

## Writes, concurrency, and latency

- When offering preview and apply, perform the same relevant validation and conflict checks. Revalidate on apply because state may change after preview; bind approvals to the proposed action where needed.
- For retryable writes with possible duplicate effects, use a stable idempotency key or equivalent guarantee. Document scope, retention, replay behavior, and conflicting reuse. Do not derive durable operation identity solely from a public tool name.
- Design read and query tools for concurrent fan-out from programmatic hosts (for example, `Promise.all` or `Promise.allSettled`). Return clear per-call `isError` failures, avoid shared mutable session state across concurrent calls, and document rate or concurrency limits.
- Measure representative and worst realistic inputs against the target client's deadline. Inspect query plans when needed; choose indexes for actual predicates and workloads rather than prescribing one database strategy. Log timing and bounded, non-sensitive metadata.
