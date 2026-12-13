# ADR-0086. Make observations searchable on acknowledgement and return evidence on recall

Accepted on 2026-12-13 for the target design under [ADR-0085](0085-agent-memory-responsibilities.md).
[ADR-0087](0087-minimal-agent-memory-interface.md) assigns capabilities
to tools. The [target contract](../superpowers/specs/2026-12-13-agent-memory-interface-design.md#tool-contract)
defines the accepted arguments and response rules.

## Capture

An agent submits an array of [observations](../../GLOSSARY.md#memory-domain),
including for a single observation. Each has independent provenance, identity
and outcome. A coherent source can contain several claims.

Acknowledging an observation as stored guarantees persistence and immediate
eligibility for authorized search, including in a new session. Extraction,
linking and embeddings may finish later. Recall discloses material coverage
limitations. Acknowledgement guarantees neither a particular ranking nor
successful fact extraction. Waiting for all enrichment would tie availability
to its slowest stage.

The server assigns record identity. A known external source identifier and a
stable client or integration retry key serve separate purposes. Without a
stable operation identity, strict retry deduplication is not promised.
Identical text can describe two incidents. Semantic matching must preserve
independent corroboration.

An observation can explicitly reference an earlier record to correct it.
The server checks authority, meaning and scope. Preserve unrelated claims
and the history of what was known. An ordinary write requires no prior read.

## Recall and withdrawal

Recall selects by query or explicit identifiers. It supplies ranked,
attributed evidence, material conflicts and limitations within budget.
The agent draws the final conclusion. Addressed reads support deeper source
inspection through the same capability, without requiring MCP Resources.
Current knowledge is the default. Independent valid and knowledge times
support historical questions. An opaque snapshot preserves the temporal
boundaries for a refined query. A cursor resumes the original result.

Retraction requires explicit identifiers, a reason and separate authority.
Return an outcome for each target and preserve history. Resolve natural
language to candidate targets before withdrawal and clarify ambiguous intent.
Physical erasure is a separate concern.

## Rationale

The [UMA raw-context ablation (EMNLP, Table 1)](https://aclanthology.org/2026.emnlp-main.1299.pdf)
and [TrajWiki snapshot and summary ablations (NeurIPS, Table 8)](https://arxiv.org/html/2608.00967v2)
motivate retaining primary sources and historical links. Both use model
pipelines that differ from this server. Immediate visibility and safe retry
are local reliability requirements to verify with interruption tests.
