# ADR-0090. Release the three-operation contract before comparative qualification

Accepted on 2026-12-14 by the project owner.

## Decision

Stable v3.0.0 ships [ADR-0087](0087-minimal-agent-memory-interface.md)
in ordinary stdio and HTTP builds. Grants determine which operations and
[guides](../../skills/README.md) a caller sees. The operator catalog requires
a separate connection. No test feature or candidate flag selects v3.

## Rationale and limits

One default keeps installed guidance, discovery, authorization and task
admission aligned. This is a breaking client change. Refresh tool caches,
approval policies and skills together. The [research assessment](../evals/AGENT_MEMORY_RESEARCH_2026-12-13.md)
motivates the design. It does not measure parity on this project.

The owner accepted the risk of publishing before the [17 remaining
checks](../superpowers/plans/2026-12-14-agent-memory-qualification-and-cutover.md).
These checks remain open. Prior benchmark results and the v2 evaluator do
not establish v3 quality. This decision changes publication order only.
It authorizes no production writes, conversion, rollout or data deletion.
Keep the prior executable, guides and stopped source store together.
Follow the [offline preparation and rollback procedure](../operations/RESTORE_DRILL.md#automatic-offline-preparation)
before switching any existing deployment.

## CI scope

The owner excluded the v2 evaluator from v3 builds pending redesign.
[CI](../operations/CI.md) retains product checks, including storage tests with
`eval-support`. Published artifacts still require build and smoke checks.
