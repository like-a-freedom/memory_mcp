# Codex CLI recovery on 10 December 2026

The [interrupted-provider capture](../codex-native-workflow-v7-2026-12-10/verdict.json) recorded 24 connection failures before any participant tool call. All scheduled conditions remain in that capture. The [isolated preflight](preflight/result.json) subsequently returned the fresh value delivered by the eval host through the same Codex CLI and model.

This capture runs the 24 registered conditions once. Both captures use identical task prompts, CLI executable, model, product binary and limits. The only change within the frozen plans is the source-action grader digest. It now honors an explicit evidence classification in `explain` when reporting whether a canonical fact was verified. The operation and output requirements stay the same. Raw model responses and the [original registration](registration.json) are retained per condition.

The six scenarios exercise the product's MCP and CLI skills. LongMemEval-V2 has a separate [pinned harness](../../longmemeval_v2/README.md).

Codex delivered all 24 answers. The current skills passed all criteria in 6/6
regression and 2/6 fresh conditions. The previous skills passed 5/6 and 3/6.
The [receipt audit](receipt-audit.json) accounts for every scheduled condition.
The [review packet](semantic-packet.json) contains the task, answer and observed
evidence disclosed to the two reviewers. The [blind judgments](blind-judgments.json)
join by response ID to the [per-condition review](primary-review.json).
