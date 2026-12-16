# ADR-0085. Assign memory lifecycle decisions to the server

Accepted on 2026-12-13. [ADR-0087](0087-minimal-agent-memory-interface.md)
defines the three agent operations shipped in v3. Under
[ADR-0090](0090-v3-release-boundary.md), an existing v2 deployment keeps its
eight-tool contract until its own cutover.

An agent can supply evidence without knowing every earlier claim or alias.
Requiring each client to reconstruct history before writing makes correctness
depend on what that client happened to retrieve.

## Decision

- Agents can explicitly submit [source material](../../GLOSSARY.md#memory-domain)
  with an optional agent interpretation. The server preserves the original,
  checks the interpretation against it and maintains provenance. Authorized
  automated capture follows the same rules for processing and deduplication.
  An MCP client can complete the agent workflow without hooks.
- The server owns extraction, identity resolution and reconciliation. It
  preserves competing claims when evidence is insufficient. Recency alone
  confers no authority. Changes in circumstances and corrections have
  distinct historical meanings.
- Agents can explicitly withdraw knowledge under separate authorization.
  Retraction requires a reason and preserves history.
- Ordinary recall supplies evidence, attribution and material uncertainty
  within budget so an agent can justify an answer or abstain. [ADR-0086](0086-agent-memory-write-and-read-semantics.md)
  covers deeper inspection.
- Operator maintenance, manual curation and interactive UI belong outside
  the ordinary agent interface. Preserve remote operator access.

## Acceptance

[MemoryArena (ICML)](https://proceedings.mlr.press/v306/he26am.html) and
[UTILMEM (EMNLP)](https://aclanthology.org/2026.emnlp-main.1639.pdf)
show why finding a source and using it correctly need separate grades.
Neither establishes the right division of responsibilities for this product.

The current `eval-harness` is coupled to legacy contracts. Its redesign is a separate,
deferred work package; current product implementation must not adapt that harness or
claim comparative qualification from its legacy results. Product-owned tests remain
required, and the release gate remains in force. See the [qualification criteria](../superpowers/specs/2026-12-13-agent-memory-interface-design.md#qualification).

Use the [paired evaluation design](../superpowers/specs/2026-11-09-agent-memory-outcome-evaluation-design.md#paired-experiment).
Assess memory quality, end-task success, evidence integrity, and safety and
reliability independently. Require non-regression in each, with zero tolerance
for critical integrity or isolation failures. Compare calls, tokens, latency
and cost among qualifying designs. A smaller tool count cannot offset a loss
of quality. Specifications and implementation govern subsequent skill updates.
