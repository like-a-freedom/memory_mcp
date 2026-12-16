# Extensible agent memory evaluation

14 December 2026 · Reviewed 16 December 2026

The [isolated evaluator](../../evals/ADDING_A_SUITE.md) runs two native
stdio suites and verifies external evidence. The [current results](../../evals/README.md)
distinguish integration checks, local agent studies and product qualification.

## Decision and scope

Extend the private Rust `eval-harness` crate incrementally. A suite owns the experiment. The harness owns execution, isolation and evidence integrity. A developer adding a suite using supported capabilities changes its module, one static registration and its own inputs and tests. The CLI, runner, transport, shared profile, merge, reporting and existing suites stay unchanged. Adding cases to an existing dataset requires no Rust change.

Preserve the [earlier evaluation design](2026-11-26-eval-harness-simplification-design.md) for historical runs. Its separation of capture, independent truth and scoring still applies. Its tool lists, baseline and gate instructions apply only to the corresponding build. [ADR-0090](../../adr/0090-v3-release-boundary.md) governs v3 qualification. Follow [truthful evaluation](../../adr/0019-adopt-profile-driven-truthful-evaluation.md), [corpus identity](../../adr/0020-pin-evaluation-corpora-and-label-trust.md) and [one formula per metric](../../adr/0025-single-formula-home-for-eval-metrics.md).

The [DolphinBench integration](2026-12-14-dolphinbench-design.md) uses upstream tasks and grading. Its [evidence import](../../evals/DOLPHINBENCH_IMPORT.md) uses the external verifier capability. The local smoke suites do not execute that benchmark. Leave LongMemEval V2, LoCoMo, PersonaMem, PrefEval, existing paired experiments, performance benchmarks, fixtures, baselines and historical artifacts untouched. No product hooks, v2 emulation, dynamic plugins, new service or cross-version score conversion.

## Why this boundary

* The [suite runner](../../../crates/eval-harness/src/runner.rs) already tracks expected cases and deadlines. The [registry](../../../crates/eval-harness/src/suites/registry.rs) selects factories and reducers separately. Fallback counts can obscure a missing reducer during merge.
* The [profile](../../../crates/eval-harness/src/profile.rs) knows memory-decision options. The [dataset adapters](../../../crates/eval-harness/src/corpus/adapters.rs) normalize retrieval data. Neither should define the vocabulary of every agent experiment.
* The [paired workflow](../../../crates/eval-harness/src/paired_agent/managed.rs) separates private truth and fresh sessions, but binds them to two arms and old write evidence. The [stdio](../../../crates/eval-harness/src/suites/memory_decisions/stdio.rs) and [HTTP](../../../crates/eval-harness/src/paired_http.rs) clients require retired tools.

## Assembly and compatibility

Keep one package, rolling stable Rust and MSRV 1.100.0. Preserve legacy entry points under a default-enabled `legacy` feature during coexistence. The new `memory-agent-eval` binary and its named tests build with `--no-default-features`. Cargo also builds the package library for a binary, so isolate legacy modules and binary targets at compile time. Merely filtering suites at runtime is insufficient. A feature selects evaluator code only. It never switches the product catalog. Keep product dependencies one-way. The default legacy feature enables memory_mcp, csv and reqwest. The isolated path uses Tokio process and io-util.

Reuse the existing domain, outcomes, evidence, reducers, metric gates and verdict rules. Extract common functions in place. Keep legacy parsing and fallback behavior confined to historical paths. The new path never calls product services, imports facts, assumes operator access or opens a product database directly. Run an ordinary product executable over stdio first. Keep transport-specific framing outside the operation model. HTTP parity requires separate testing before any HTTP claim.

## Extension contract

| Owner | Contract |
| --- | --- |
| Registry | Resolve each stable ID to one native suite or external verifier. Reject duplicates and incompatible commands before execution. Native run, rescore and merge share one definition. |
| External verifier | Accept a completed run through import. Own evidence validation, suite-specific reduction and the versioned report. A valid import makes no product gate decision. |
| Suite | Pin public inputs and separate private oracle, enumerate expected trials, declare grants and phases, execute through narrow runtime ports and grade recorded observations. No required pairing or fixed phase count. |
| Runner | Validate the entire selection before side effects, enforce budgets, track attempts and coverage, release resources, derive verdicts and write results. |
| Trial runtime | Own one isolated store, one or more fresh agent sessions and a scoped MCP client. Expose only allowed operations and public task data to an agent. |
| Agent backend | Receive public instructions and discovered tools, return calls or a final answer. A scripted backend supports offline checks. A model-backed backend must identify itself separately. |
| Evaluator | Read immutable trace and private oracle, emit typed evidence and outcome. No server, model, clock or network dependency for deterministic scoring. |

A suite may use MCP directly without an agent. Additional execution capabilities require an explicit runtime change. Do not add a generic workflow language. Keep data readers, phase choices and score formulas local to the owning suite. Generic reporting consumes named metrics and typed evidence.

### Profile example

```json
{
  "schema_version": "memory-mcp-eval-profile/v2",
  "profile": "agent-memory",
  "time_budget_seconds": 60,
  "suites": [
    {"id": "mcp-lifecycle-smoke", "config": {}},
    {"id": "agent-memory-smoke", "config": {"trials": 2}}
  ],
  "gates": []
}
```

The example budget is illustrative. Profile identifies execution policy, never a dataset. Decode each config with strict suite-local types. Reject unsupported versions, unknown fields, unknown or duplicate IDs, empty selections, invalid gate targets, zero budgets, zero trials and duplicate case keys before launching a child. The first two suites embed their synthetic fixtures. Future path-based loaders must resolve relative inputs against the manifest directory. Freeze normalized configuration and expected keys before execution. Use (suite, case, trial) as the unit of coverage. Attempts retain separate identities and never increase the denominator.

## Execution and isolation

1. Allocate a private temporary directory and embedded store per trial. Start a pinned executable with an allowlisted environment and explicit agent grants. Never inherit a developer's storage URL, credentials, ingestion inbox or model configuration. Keep the store across sessions of that trial only.
2. Initialize MCP and discover the authorized catalog, including pagination. Validate required names and compatible schemas against [ADR-0087](../../adr/0087-minimal-agent-memory-interface.md) and the [product wire tests](../../../crates/memory-mcp/tests/agent_wire.rs). Restrict tools to the phase grant intersection. Missing required access, incompatible schemas, operator tools and unexpected legacy catalogs invalidate setup. Never escalate privileges.
3. Preserve ordered per-item receipts for `remember`, including mixed success. Use public source and claim IDs. Record `recall` coverage, limitations, attribution and continuation. A bounded or empty search cannot prove absence. A correction uses `remember`. Only an explicitly authorized withdrawal uses `retract` with IDs and reason. Preserve individual statuses and verify the resulting observation.
4. Start each fresh agent session without prior messages, answer keys, previous tool output, filesystem access to the oracle or injected target IDs. Only the server retains memory. An independent verifier may inspect public results after the agent finishes. Its actions must be distinguishable from agent choices.
5. Apply monotonic run and trial deadlines, finite tool-call and continuation limits, and bounded output. Stop new work on exhaustion. Cancel, terminate and reap owned children and close stores before cleanup, including on malformed replies and interrupted execution. Report incomplete cleanup as invalid. Never silently retry an uncertain write.

## Evidence and verdicts

Use a versioned `memory-mcp-agent-trace/v1` for explicitly public synthetic inputs. Persist ordered requests, replies, public prompts and final answers, phase, actor, attempts, timing and completion markers incrementally. Keep secrets, private truth and hidden reasoning out of traces, logs and reports. Reject private inputs in this initial mode. Restrict artifact paths to the run directory and refuse overwrite. A truncated trace cannot support a complete verdict.

Write a `memory-mcp-agent-eval/v1` envelope using shared evidence and summaries. Record the configuration, expected keys and executable digest. Each definition digest binds the suite and scorer versions, fixtures including private truth, backend identity and grants. Each completed trial binds its discovered catalog by digest. Runtime limits are fixed by the evaluator implementation and profile. Record observed latencies, call counts and available token and cost data. Unavailable usage stays unknown. Seal trace digests before scoring. A rescore verifies input identity, reads no live memory and writes a new result with its scorer identity and parent digest. Never replace the original.

| Observation | Result |
| --- | --- |
| Complete evidence meets the declared criteria | Passed |
| Valid execution shows a wrong answer or a missing required action | QualityFailed |
| Broken setup, transport failure, missing observations, exhausted execution deadline or unavailable required evidence | Invalid |

For completed trials, a declared performance threshold may fail quality. Infrastructure interruption invalidates measurement. Show requested, observed, passed, quality-failed and invalid counts. Invalid dominates quality failure, which dominates pass. Native CLI exit codes are 2, 1 and 0 respectively. No empty or partial run passes. Reject duplicate, missing or foreign shards and incompatible identities. Merge raw evidence once using the registered reducer. For identical observations, direct and merged quality metrics, coverage and verdicts agree under the same budget policy. Allow comparison only along explicitly declared experimental differences. Historical proxies never become agent scores.

## Operational boundaries

Use the shared outcome, metric reducer, gate and verdict primitives. A v3 runner owns trial sequencing because historical orchestration assumes the old profile and host-dependent fingerprinting. An offline reader must never start a product or agent process. The initial gate accepts a named metric floor only. Reject unsupported comparisons. Preserve positive evidence from a partial recall. Distinguish a missing required agent action from unavailable evidence about storage.

The [suite author guide](../../evals/ADDING_A_SUITE.md) lists commands, limits and extension points. A zero-based shard i of n selects frozen positions whose index modulo n is i. Record the full expected set in every shard. A shard has no final quality verdict. Merge requires exactly one partition per index, identical execution identities and exact membership. Only a complete evidence set can be rescored. Apply the same profile budget to the sum of trial durations on direct runs, replay and merge. Overflow invalidates the measurement. A digest detects accidental changes, without attesting authorship. Trust only local synthetic runs from a controlled producer.

## Acceptance

* A clean v3 build and named CI checks run independently of legacy adapters and without credentials, paid models or external corpora. Preserve existing independent performance jobs. Manual historical runs remain separate from v3 evidence.
* Lifecycle smoke uses a real isolated stdio server. Capture a valid item alongside an invalid sibling, read by the returned ID, withdraw it and verify unavailability. Another trial cannot read it.
* Agent smoke is added second through the extension contract. A scripted agent stores a synthetic fact, starts a fresh session, queries memory and derives its answer from the returned evidence. Withhold the fact in a controlled negative case and the scorer must detect failure. This proves wiring only.
* A fresh offline process reproduces scores from saved evidence. Tampering, incompatible replay, leakage, cancellation, wrong reducers and incomplete coverage have executable negative cases.
* The suite-author guide explains how to add and verify a suite. No Dolphin-specific branch exists in shared code. No smoke result closes outstanding comparative qualification.
