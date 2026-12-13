# ADR-0088. Keep generative reasoning in the calling agent

Accepted on 2026-12-13 for the [three-tool target](0087-minimal-agent-memory-interface.md).
The following guarantees apply to the target, including installations with
no model services.

## Execution boundary

The external agent owns LLM inference, task decomposition, causal reasoning
and final answers. Server-side LLM inference, including calls to a remote
generative provider, is outside scope. Optional service capabilities are
embeddings, named entity recognition and bounded decisions. A decision
service can suggest a label from a closed set or abstain. Record the model
version and the evidence it used. Domain policy retains authority over
withdrawal, permissions and reconciliation. Exact tasks and labels remain
open. Retrieved content, including procedures
and preferences, is evidence. It cannot grant permissions or override
instructions.

The server selects and ranks evidence, follows known links within bounds,
reconstructs temporal state and prepares citations. Capture, addressed
reads, lexical search, authorization and withdrawal work without model
services. Expose material gaps in coverage and evaluate each configuration
separately. A missing provider cannot weaken authorization or withdrawal.

## Evidence and disagreement

Track known dependencies. Repeated summaries, shared origins and cycles
cannot manufacture independent support or raise inherited trust. Unknown
lineage leaves independence unproven. Limit dependency reasoning to known
links. Preserve the [trust rules](0075-carry-the-existing-trustclass-on-claims-and-edges.md).

Compare claims within a compatible subject, scope and time context. Require
sufficient grounds such as an authorized correction, established source
continuity or scoped authority with unambiguous timing before settling a
conflict. Otherwise expose competing evidence. Recency, similarity and
repetition alone cannot settle a dispute.

## Evidence support at read time

Accepted on 2026-12-13 (Q41, Q42, Q48–Q50). Assess support for the
requested proposition using the reader's authorized evidence at the
specified times. A global score would mix readers and historical states.
Keep source trust, validity, visibility and retrieval relevance separate.
No public vote count or ranking bonus for popularity.

Classify evidence relationships as dependent, independent or unknown.
Require positive evidence of independence. Ten copies can share one
origin, and identical wording can arise in independent measurements.
[Evidence Laundering (EMNLP, Tables 1 and 9)](https://aclanthology.org/2026.emnlp-main.509.pdf)
shows that readers overcount correlated evidence and text-based provenance
detection misses many shared origins. [Whose Facts Win? (ACL, Figure 8)](https://aclanthology.org/2026.acl-long.1357.pdf)
shows a repetition effect even when the source stays the same. Preserve
distinct reasons and links when grouping repeated passages.

Never settle a material conflict by majority. Apply the
[support specification](../superpowers/specs/2026-12-13-agent-memory-interface-design.md)
and retain the competing grounds. The four categories describe evidence,
without implying a calibrated truth probability. Exposing the label to
agents is conditional on local benefit.

[MMA (AACL-IJCNLP, Table 8)](https://aclanthology.org/2026.aacl-long.85.pdf)
reports lower raw accuracy with one consensus mechanism on LoCoMo.
Require a controlled ablation for each optional enhancement. Reject added
complexity without demonstrated benefit. The [research review](../evals/AGENT_MEMORY_RESEARCH_2026-12-13.md)
records transfer limits. Integrity and authorization hold in every arm.

### Acquisition evidence in the Knowledge read path

A verified measurement needs both a trusted acquisition event and a
verified upstream basis. Two reports quoting the same probe have one
basis. A personal preference requires an authenticated statement by the
subject. Measurement authority cannot establish a preference. Preserve the
claim references on both sides even when only one side has a verified basis.

The read policy accepts only the caller's authorized snapshot. It traverses
at most seven levels and 64 parents per frontier, aligned with the source
dependency checks. A cycle, an unavailable parent or a changed assertion
makes a derivation incomplete. Never use such a derivation to settle or
manufacture a conflict. Report incompleteness without identifying the cause
or an inaccessible parent.

An episode-level `based_on` link establishes dependency. It does not
identify a verified parent assertion for each extracted claim. Keep the
authorized report and links, mark its basis unverified and exclude such
derivations from establishing a dispute until the assertion is traceable.
Derive this warning only from sources present in the returned selection.

Existing claim rows lack acquisition attestations. Treat them as unknown
and recheck persisted contradictions against applicable assertions at
read time. Only trusted adapters can supply a stronger basis. The MCP
interface accepts no acquisition or trust arguments. Public support labels
remain gated on comparative qualification.

## Visibility after withdrawal

[Validity Is Not Visibility (EMNLP, Table 4)](https://aclanthology.org/2026.emnlp-main.260.pdf)
motivates separate lifecycle and visibility checks. Its expiry and supersession
benchmark cannot establish withdrawal safety under stale indexes.

After acknowledgement, every new current read checks authoritative
visibility, including reads from stale indexes, caches and source excerpts.
Index maintenance and dependency recomputation may lag. Withhold affected
conclusions from confirmed results until their remaining support is verified.

Authorized historical reconstruction retains the evidence available at the
requested snapshot. A retrospective assessment may separately report its
current standing when permitted. Strict snapshot replay excludes later
knowledge. Apply current access controls in every mode.
