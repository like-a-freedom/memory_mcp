# Agent memory qualification and cutover

## Release decision on 2026-12-14

[ADR-0090](../../adr/0090-v3-release-boundary.md) moves the catalog switch
and stable version designation ahead of qualification. The 17 checks below
remain open for evidence and production deployment. Use a pinned v2 control,
since the v3 build no longer selects a catalog through a test flag.

## Scope

Candidate implementation closed on 2026-12-14 at `f66a85ce`. All 44 implementation
and offline rehearsal items were reviewed. The same revision preserves the itemized
evidence in Git. These 17 open items retain their original identifiers. No release,
quality equivalence or production conversion is implied by integration into master.

Use the [contract](../specs/2026-12-13-agent-memory-interface-design.md),
[incumbent record](../../evals/AGENT_MEMORY_INCUMBENT_2026-12-13.md) and
[local validation cases](../../evals/AGENT_MEMORY_RESEARCH_2026-12-13.md#local-validation).
The deployed eight-tool build and guidance stay paired until qualification.
Keep each deployment paired with its own skill bundle. Never mix catalogs within a request.

The legacy `eval-harness` assumes the old contracts. Its redesign is a separate
work package outside the completed product implementation. Existing probes and
fixtures from `dd223a95` need independent review. Do not extend the legacy adapter
or count its results toward release. No changes to the evaluator are authorized
by closing the implementation plan.

## Order and evidence

Start with 01.1–01.3 and 02.1–02.3, then pilot 01.4 and freeze 02.4–02.5.
Qualify limits and guidance before 14. Freeze the exact binaries and repeat
the offline drill before the sealed run. A failed or inconclusive gate keeps
the deployed release in service. Production work requires the owner's window.

For each check retain revision, binary and fixture hashes, features, transport,
provider configuration, measured result and sanitized evidence. Keep private
inputs outside the repository. Check an item only when its evidence passes.
For behavior changes start with a failing scenario, verify the fix and run
the smallest affected regression set. Requalify any changed release artifact.

## 01. Establish the observable baseline

- [ ] **01.1** Run `python3 -m unittest discover -s scripts -p test_measure_memory_catalog.py`
  and `python3 scripts/measure_memory_catalog.py target/debug/memory_mcp`. Compare the
  [diagnostic](../../evals/AGENT_MEMORY_CATALOG_2026-12-13.json) only for the same binary hash.
  Capture authenticated HTTP and modern protocol catalogs separately with the existing transport
  fixtures. Count actual model input tokens using the evaluated host. Catalog bytes alone cannot
  measure context cost.

- [ ] **01.2** In the redesigned evaluator add negative controls for
  successful RPC with missing evidence, accepted but unfinished work, correct alternate evidence and
  unauthorized transient reads. Run paired tests. Preserve both inline extract and episode-based
  workflows. Do not have the adapter supply missing steps.

- [ ] **01.3** Review and complete `evals/paired/agent-interface-v1/` with development histories, oracle, provider profiles and
  plan. Separate hidden holdout from repository examples. Include current reads without a cutoff,
  update, conflict, bilingual aliases, historical correction, justified abstention, interrupted
  batches, procedures, unsupported inference and contaminated sources. Bind each to acceptable
  source sets, prohibited effects, time bounds and independent state probes. Derive cases from the
  [walkthrough](../../evals/AGENT_MEMORY_RESEARCH_2026-12-13.md#contract-walkthrough).

- [ ] **01.4** Run incumbent pilot on synthetic isolated stores. Record task success, sufficient evidence,
  citation precision, abstention, repeat reliability, failures, retries, calls, tokens, p50/p95
  latency, time to searchability, cost and schema size. Freeze resource ceilings and capture
  conditions before holdout. Missing live-provider evidence remains pending.

## 02. Validate the comparison and freeze the decision rule

- [ ] **02.1** Verify the replacement scoring and qualification pipeline with a
  fabricated equal pair, missing trial, single critical failure and deliberately improved pair. A
  missing run is invalid, an unresolved interval inconclusive, a critical failure blocking. A
  genuinely improved complete pair must be capable of passing.

- [ ] **02.2** Pin A deployed, B original catalog on the candidate engine, C three tools on that same engine.
  Use separate A/C and B/C plans with matching history IDs and independently reset stores. Preserve
  the actual legacy guarantees in A. In B retain legacy wire shapes and adapt shared operations
  internally. Keep new capabilities outside shared denominators. If equivalence of B and C backends
  cannot be demonstrated, withhold causal attribution.

- [ ] **02.3** Validate the replacement CLI and typed artifacts end to end. Hash managed tasks,
  export paired inputs, score observations, compare runs, summarize reliability and qualify
  workflows. Retain arm, transport, evidence sets and interaction costs. Preserve historical
  artifact readers separately. Report fixed replay separately from agent-managed histories.

- [ ] **02.4** Implement the [decision rule](../specs/2026-12-13-agent-memory-interface-design.md#decision-rule-before-the-sealed-run). Use one
  independent history as the cluster. For bounded history-level paired differences in [-1,1], a
  conservative fallback lower bound is mean minus sqrt(2 ln(K/0.05)/n) for K frozen one-sided
  comparisons and n independent histories per comparison. Normalize bounded repair-turn gains by the
  fixed turn budget. Require independent sampling for population claims. Keep curated scenarios as
  exact regression tests. Simulate power for the joint gate from disjoint pilot clusters. Existing
  plan-paired-power addresses binary pairs only. Do not count repetitions as additional histories.
  Freeze K, exclusions and independent sampling assumptions before seeing holdout results. Report
  fixed-suite pass rates separately. If no gain is plausible on an already perfect stratum, flag the
  infeasible population claim at pilot time. Never use a zero-width bootstrap interval on ties as
  evidence of equivalence.

- [ ] **02.5** Stop before the sealed run if no feasible sample exists. Zero margin with genuinely equal
  performance is unlikely to clear a positive-precision bound. Record infeasibility and retain A.
  Never relax the margin after inspecting results.

## 03. Qualify admission and response bounds

- [ ] **03.4** Qualify provisional limits for item count, bytes, IDs, nesting, quotes, pages, task admission and token
  lifetime from 01 and transport ceilings. Include dependency and projection limits. Freeze before 14.2. At each owning boundary test
  limit−1, limit and limit+1 including escaped Unicode. Bound the largest possible receipt before
  admission so an acknowledged batch can always return all positions.

## 13. Verify client guidance and packaging

- [ ] **13.4** Validate candidate guidance against passing examples. Reconcile
  [v3 skills](../../../skills/README.md), `crates/memory-mcp/src/mcp/skills.rs`,
  hooks/README.md, README, AGENTS, CONTEXT and packaging. Verify installed prompts, resources and
  actual CLI help. Pin identical legacy guidance for A and B. Use common task instructions and
  equivalent context budgets for the catalog comparison. Run shipped skill bundles separately as an
  end-to-end product comparison. Do not assign a skill-induced gain to catalog size.

## 14. Select and qualify the release artifact

- [ ] **14.1** Ablate optional classifiers, evidence grouping versus visible labels and temporal inference
  one at a time on development histories. Select a provisional C using only development data.
  Pre-register evidence alone, grouped evidence and grouped evidence with labels. Use identical
  input histories and identical visible evidence in the latter pair. Compare labels against grouping
  alone on a separate untouched sample with independent histories, including agent-managed trials.
  Require a positive simultaneous lower bound on reduced unsupported definitive answers, the same
  no-loss gates for evidence, final action, appropriate abstention and reliability, and resource
  ceilings. Count failures as failures. Keep labels off on inconclusive results. Never attribute a
  combined A/C gain to labels. Keep the simplest qualifying variant. Separate development, label
  confirmation and final holdout histories. Never select the variant on the final holdout.
  Investigate an extra inspection tool only under the specification decision rule. No safety ablation.

- [ ] **14.2** After optional gates and before sealed qualification freeze C and build the final candidate
  without legacy agent dispatch or B-only code. Repeat the [offline upgrade and recovery drill](../../operations/RESTORE_DRILL.md#automatic-offline-preparation)
  against the exact release binaries and production feature set before opening the holdout. Verify the live registry and packaged skill resources against the release notes. Keep the old binary for rollback.

- [ ] **14.3** Run the 02 design, including both real transports, forced provider failures and normal
  profiles. Record independent state before and after each history and transient denied effects.
  Report every protected stratum and all negative results. Never pool replay with agent-managed
  capture. Any subsequent behavior change requires fresh held-out qualification and renewed
  migration rehearsal where affected. Do not tune against the prior holdout. Record hashes for the
  exact artifact to deploy.

## 16. Release in the owner's maintenance window

Follow the [offline acceptance criteria](../../operations/RESTORE_DRILL.md#offline-conversion-and-acceptance) for every binding.

- [ ] **16.1** Run targeted regressions, default and HTTP builds, `cargo gc fmt --all --check`,
  `cargo gc test -p memory_mcp --locked`, the redesigned evaluator suite and the repository lint below.
  Verify installed release assets and migration binary hashes against 14.2–14.3. Require qualification and rehearsal
  reports for the same binary hashes, zero unresolved integrity failures and the owner’s scheduled
  production window. Confirm maintenance authorization. Close ingress and producers. Drain old
  extract tasks under the old worker while suppressing new submissions, then stop every writer and
  automatic restart. Abort before conversion if queues cannot be drained or safely accounted for.

- [ ] **16.2** Take the final consistent backup and restore separately. Apply only required control and
  tenant upgrades to the copy, verify all bindings, repeat for no-op, switch the registry and tenant
  stores together under the fence. Smoke-test authorized read-only probes before enabling writes. On
  pre-open failure restore the original binding and compatible binaries before reopening. Verify the
  untouched store first. After reopening fence again on failure and recover all new writes. Retain
  original, backup, compatible binaries and sanitized reconciliation report under the operator's
  retention policy.

- [ ] **16.3** Confirm deployed catalogs, grants, worker queues, retrieval and error rates. Publish the
  release decision with measured scopes and residual risks. Do not mark the transition complete on
  the strength of a local diagnostic.

```sh
cargo gc clippy --workspace --all-targets --features fs-watch,mcp-apps,streamable-http,test-fixtures --locked -- -D warnings
```
