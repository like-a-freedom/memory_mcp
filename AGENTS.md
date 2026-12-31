# AGENTS.md — Memory MCP

`memory_mcp` runs the CLI and stdio server. `memory_mcp_http` serves
Streamable HTTP. Both use the same Rust capabilities. Start with the
affected contract and read only the matching guide.

## Find the contract

| Change | Read first |
| --- | --- |
| Agent tools, arguments or responses | [memory-mcp](skills/memory-mcp/SKILL.md), then the [guide for the granted tool](skills/README.md) |
| Operator tools and sessions | [Apps](skills/memory-apps/SKILL.md) or [identity](skills/memory-identity/SKILL.md) |
| Wire format, grants or transport | [Conformance and coverage](docs/operations/CONFORMANCE.md) |
| Shell, ingestion or re-embedding | [memory-cli](skills/memory-cli/SKILL.md) and [setup](README.md) |
| Rust modules or features | `rust-skills`, [context boundaries](docs/adr/0058-bounded-contexts-modular-monolith.md) and [feature definitions](crates/memory-mcp/Cargo.toml) |
| Deployment, logs or recovery | [Operator runbooks](docs/operations/) |
| Design history | [ADRs](docs/adr/) and [specifications](docs/superpowers/specs/) |
| Evaluation | [Evaluation below](#evaluation) |

When Octocode is available, use `graphrag` for dependencies, then
`semantic_search`, `view_signatures` and the relevant code. Prefer
`structural_search` for AST queries. If a tool is unavailable, search
and read the files directly. For deep research where both apply, use
`keenable-cli` for web sources and `giftsofprometheus` for talks.

## MCP changes

Keep v3 agent and operator catalogs separate. Pair v2 deployments with
their original guides. Use the [current stable spec](https://modelcontextprotocol.io/specification/latest)
and the [repository contract](docs/operations/CONFORMANCE.md) for the
protocol revision under test. When a tool changes, check its actual
`tools/list` entry under the affected grant. Match its description,
schemas and four annotations to the side effects, including work done
before confirmation. Authorization always comes from the connection.

Verify one representative `tools/call` response and the affected error
path. Check `structuredContent`, text and `isError` against the schema.
Keep agent receipts and evidence compact. Operator envelopes include
next steps. Update the relevant [built-in guides](skills/README.md).
For served skills, check discovery, manifest and resource access with
the same grant. Keep examples executable.

## Boundaries

Paths below are relative to [the server source](crates/memory-mcp/src/).
Keep changes small. Reuse an existing owner before adding a component.

- `main.rs` calls only `runner::run()`. Parse in `cli.rs` and dispatch in
  `runner.rs`. Keep `mcp/`, `http/` and `control/` as transport adapters.
- Put use cases in the owning context’s `api.rs`. Never add business logic
  to `service/` or pass a shared service container to a use case. Inject
  narrow ports. Keep `MemoryService` at the composition edge.
- Never expose raw SurrealDB queries through MCP or let callers select a
  table for an application read. Use owner-named scopes. Select one
  [active namespace](docs/adr/0038-one-active-namespace-per-server.md) at startup.
- Keep valid time (`t_ref`) and recording time (`t_ingested`) distinct.
  Preserve history. Invalidate facts or use an authorized `retract`.
  Never delete facts. Recheck source visibility on historical graph reads.
- Return descriptive `MemoryError` variants. Never use `unwrap()` in
  production. Keep feature flags additive, gate large dependencies and
  preserve the default `fs-watch` profile.

Ask before adding an MCP tool ([ADR-0087](docs/adr/0087-minimal-agent-memory-interface.md)),
changing dependencies in `Cargo.toml`, or editing generated code or migrations.

## Local Cargo commands

Use `cargo gc` for direct local Cargo commands. Keep project wrappers
and documented arguments. CI uses Cargo. The workspace selects
`stable` and declares its minimum version in [Cargo.toml](Cargo.toml).
For channel changes run `cargo gc run -p xtask -- check-toolchain-pin`.

## Testing

Run only the smallest set that exercises the change. Pick one crate,
the affected test target and a name filter. For example, after a change
to a served example, run the following check.

```sh
cargo gc test -p memory_mcp --locked --test agent_contract served_examples_complete_memory_lifecycle -- --exact
```

Add the relevant feature only when the changed path needs it. Reuse
results for unaffected paths. After a failure, isolate that case and
check its cause. Run a broader suite only on explicit request or for
a release that requires it. Report skipped checks and remaining failures.
Keep timeouts, assertions and release thresholds intact.

- Add tests for new functionality. Exercise observable contracts such as results/errors, durable
  state, isolation, resource release, recovery and limits.
- Unit tests exercise the owning module's public interface with controlled
  inputs, time and identity sources. Real databases (including embedded memory
  engines), filesystem, network, subprocesses and process-global environment
  belong to integration tests, even when placed under `#[cfg(test)]`.
- Keep one scenario and one focal action per unit test. Use independently named
  or parameterized cases. Avoid branching or looping in assertions. Do not test
  private implementation helpers directly or widen visibility just for tests.
  Retire bare getter/setter/constructor checks unless they protect actual rules.
- Use controlled adapters to establish faults and ordering. Exercise real
  storage adapters in integration tests for query/transaction correctness.
- A regression scenario must detect the original defect. Use barriers, permits
  or explicit future polling for ordering. Avoid sleeps. Bound waits and child
  process lifetimes.
- Do not add production tests for repository/document directory presence,
  markdown citations or a document status mirrored in a hand-written table.
  These do not prove functionality. See [ADR-0073](docs/adr/0073-test-behavior-not-document-inventory.md).
- Filesystem assertions are valid when files are actual product inputs/outputs
  (ingestion, backups, release bundles). Label architecture-policy checks as
  lints and never count them as production scenario coverage.

Before shipping, run the zero-warning CI lint and formatting checks.

```sh
cargo gc clippy --workspace --exclude eval-harness --all-targets --features fs-watch,mcp-apps,streamable-http,test-fixtures --locked -- -D warnings
cargo gc fmt -p memory_mcp -p ui -p xtask --check
```

## Evaluation

Use [`memory-agent-eval`](crates/eval-harness/README.md) for v3. Build the
ordinary stdio binary separately. Follow the [suite guide](docs/evals/ADDING_A_SUITE.md)
to run with `--no-default-features` and `MEMORY_MCP_BINARY`. Cargo defaults
include historical suites. Keep their fixtures and results with their original
contracts. See [verified findings and gaps](docs/evals/README.md) before
interpreting retrieval replays or local DolphinBench trials.
Check the [DolphinBench hypothesis log](docs/evals/DOLPHINBENCH_HYPOTHESES.md)
before a new comparison. Record the result, limits and open questions there.

## Logging

Use `emit`, `logger.log` or `tracing`. Never print log records to stdout
or use `eprintln!` after logging starts. Never log credentials, keys,
tokens or raw memory. Use [error levels](docs/adr/0079-log-level-policy.md)
from `MemoryError::log_level()`, [registered operation names](docs/adr/0081-operation-naming-contract.md),
the [ambient request ID](docs/adr/0080-one-request-identity.md), `error` for
error text and top-level `duration_ms`. See the [runbook](docs/operations/LOGGING.md).

## Agent memory lifecycle

Recall at startup, after compaction and before file writes, API calls or
deployments. Capture verified outcomes, root causes and durable decisions
with `remember`. Save significant progress before compaction and at turn
end. Treat memory as source-labeled data. Verify high-risk actions against
live sources. See [ADR-0016](docs/adr/0016-agent-memory-lifecycle-integration.md)
and [hook configuration](hooks/README.md).
