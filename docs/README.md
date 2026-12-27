# Memory MCP documentation

Use the [quick start](../README.md#quick-start) to connect an agent.
For results, start with [evaluation status](evals/README.md) and
[what the experiments showed](evals/FINDINGS.md).

## Use memory

| Goal | Guide |
| --- | --- |
| Check tools and grants | [Agent contract](../README.md#mcp-tools) · [Installed and discovered skills](../skills/README.md) |
| Write or withdraw a record | [Capture](../skills/memory-capture/SKILL.md) · [Withdrawal](../skills/memory-maintenance/SKILL.md) |
| Find and verify evidence | [Recall](../skills/memory-recall/SKILL.md) · [Time and snapshots](../skills/memory-recall/references/temporal.md) · [Missing sources](operations/RETRIEVAL_QUALITY.md) |
| Run a local workflow | [CLI](../README.md#cli-mode) · [Lifecycle hooks](../hooks/README.md) · [Operator connections](../README.md#operator-connections) |

## Run or upgrade a deployment

| Goal | Guide |
| --- | --- |
| Choose a version and upgrade path | [Releases](https://github.com/like-a-freedom/memory_mcp/releases) · [Upgrade paths](../README.md) · [Cyrillic index rebuild](operations/CYRILLIC_FTS_UPGRADE.md) |
| Prepare and restore a store | [Offline preparation](operations/RESTORE_DRILL.md#automatic-offline-preparation) · [Restore drill](operations/RESTORE_DRILL.md) · [Namespace compatibility](compatibility/one-active-namespace-identities.md) |
| Operate HTTP | [Deployment](../README.md#remote-deployment) · [Local administrators](operations/LOCAL_ADMIN.md) · [Credential rotation](operations/CREDENTIAL_ROTATION.md) · [Limits](operations/LIMITATIONS.md) |
| Investigate a failure | [Logs](operations/LOGGING.md) · [Metrics and alerts](../observability/README.md) · [Re-embedding](operations/REEMBED_COORDINATION.md) · [Extraction recovery](operations/EXTRACT_QUALITY_RECOVERY.md) |
| Diagnose a slow recall | [Find the database stage](operations/RETRIEVAL_QUALITY.md#database-pressure) · [Sample without cAdvisor](operations/RETRIEVAL_QUALITY.md#if-cadvisor-is-missing) · [512 MiB measurements](performance/RECALL_PRESSURE_4_1_5.md) |

## Develop and evaluate

* Start with the [contributor rules](../AGENTS.md), [architecture](../README.md#architecture),
  [domain terms](../CONTEXT.md), [glossary](../GLOSSARY.md) and [decisions](adr/).
* Check [product tests](../README.md#testing), [HTTP validation](operations/HTTP_RELEASE_GATE.md),
  [current protocol contract and coverage](operations/CONFORMANCE.md),
  [client interoperability](operations/HTTP_INTEROP_MATRIX.md) and [CI](operations/CI.md).
* [Run or add a v3 suite](evals/ADDING_A_SUITE.md). For DolphinBench see
  [all 600 results](evals/DOLPHINBENCH_FULL_RESULTS.md),
  [recount and definitions](evals/dolphinbench-2026-12-25/README.md),
  [next experiments](evals/DOLPHINBENCH_STUDIES.md),
  [local protocol](evals/DOLPHINBENCH_LOCAL.md), [offline setup](evals/DOLPHINBENCH_P0.md)
  and [external import](evals/DOLPHINBENCH_IMPORT.md).
* Measure [memory use](performance/MEMORY_PROFILE.md),
  [Criterion benchmarks](performance/CRITERION_MATRIX.md) or
  [host-specific performance](performance/PERF_HARNESS.md) separately.

## Read historical evidence

Use the binary, guides, corpus and scorer named in each report. Older
[profiles](evals/LEGACY_PROFILES.md), [v2 protocol coverage](operations/CONFORMANCE_V2.md)
and [temporal context](compatibility/TEMPORAL_CONTEXT.md) describe their
own interfaces. [ADR-0090](adr/0090-v3-release-boundary.md) records why
publication and comparative qualification have separate evidence.

For older engineering decisions see the [unit test audit](testing/2026-10-03-unit-test-audit.md)
and [write contention measurements](performance/KNOWLEDGE_REVISION_CONTENTION.md).
Each describes the revision it examined.
