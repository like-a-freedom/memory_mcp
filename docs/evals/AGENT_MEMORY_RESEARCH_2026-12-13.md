# Agent memory evidence review

Research cutoff 13 December 2026. Project baseline `c67953d5`. This is a
targeted review of 2026 conference research and a proposed local experiment.
No new model scores or production migration results are claimed.

The [v3 decision](../adr/0090-v3-release-boundary.md) and
[later studies](README.md) postdate this review. The proposed controlled
comparison below remains a separate experiment. See the [v3 catalog
check](AGENT_MEMORY_CATALOG_2026-12-16.md) for measurements on both
transports and the limits of the original v2 capture.

## Accepted design and open experiment

Keep the three-tool candidate. Evaluate support for a specific proposition
at read time, scoped to the caller, subject, qualifiers, valid time and
knowledge snapshot. Show traceable evidence and material objections.
Withhold a public vote count and any popularity bonus in the first candidate.
[ADR-0088](../adr/0088-agent-reasoning-and-evidence-boundaries.md) records
Q41 and Q48–Q50. The four support labels are a product choice. The papers
do not validate their exact boundaries or the utility of showing them.

## Scope and evidence quality

Searched 2026 ICLR proceedings, ICML PMLR volume 306, ACL Anthology and the
[NeurIPS program](https://neurips.cc/Downloads/2026) through the
[December meeting](https://neurips.cc/Conferences/2026/Dates). Selected
empirical studies of dependence, conflict, mutable memory, evidence use,
memory interfaces and agent evaluation. Main conference work is separated
from a regional counterexample. No workshop or unconfirmed preprint is used
as main-track evidence. For NeurIPS, venue listings establish acceptance,
and the exact source of results is identified below. This is a purposive
sample. No pooled effect estimate or global leaderboard follows from the
incompatible models, tasks, judges and budgets.

## What changes the design

### Independent support and disagreement

- [Evidence Laundering, EMNLP, Tables 1 and 7–9](https://aclanthology.org/2026.emnlp-main.509.pdf).
  On 90 matched claims the primary model published false claims in 71% of
  single-page cases and 83% of correlated-cluster cases. The direction of
  the credence change held in eight settings. On natural news, the structural
  detector reached 0.949 precision but only 0.359 recall for shared origin.
  The labels are metadata proxies. Many missed copies can survive a good
  precision score. Do not equate different URLs, different IDs, or failure
  to detect a copy with independence. The study is about web research,
  so it motivates a local replication with session summaries and tool logs.
- [Whose Facts Win?, ACL, §5 Figure 8](https://aclanthology.org/2026.acl-long.1357.pdf).
  In a synthetic conflict task across 13 models the reported preference
  gap was 30.04 for same-source repetition and 33.90 for two separate
  source tables, versus 6.17 for a merged header. These are preference
  measures. They do not measure truth. Group redundant quotations in the
  agent-visible context while retaining all supporting links for inspection.
- [Conflicting web references, ACL, Table 2](https://aclanthology.org/2026.acl-long.11.pdf).
  GPT-4.1 reason coverage was 0.157 versus 0.275 for humans in the sampled
  clustering task. Keyword matching and supplied cluster counts constrain
  transfer. Check that the agent receives reasons for competing alternatives
  as well as a dispute flag.
- [MMA, AACL-IJCNLP long paper, Table 8](https://aclanthology.org/2026.aacl-long.85.pdf)
  is a regional counterexample. On 1,542 LoCoMo questions the complete
  source/time/consensus variant scored 72.31, the variant without consensus
  75.94, and MIRIX 77.37 on raw accuracy. The latter two reverse order on
  actionable accuracy (79.64 vs 78.96). This specific scoring mechanism
  cannot establish a universal penalty for consensus. It warrants a control
  with no consensus ranking and separate denominators for abstention.

### Updating, withdrawing and reading evidence

- [Validity Is Not Visibility, EMNLP, Table 4](https://aclanthology.org/2026.emnlp-main.260.pdf).
  On VALIDMEM (466 cases) explicit lifecycle handling improved 67.0 to
  77.9. Adding the intent router gave 76.8 overall (difference versus the
  lifecycle variant not significant, p=0.32). Keep explicit historical
  selection and deterministic visibility checks. Supersession and expiry
  do not test safe retraction, authorization or transaction isolation.
- [MemContract, NeurIPS, official poster abstract](https://neurips.cc/virtual/2026/loc/sydney/poster/154728).
  Across 1,080 tasks and seven architectures the graph versus hybrid macro
  gap was 5.2 percentage points, narrowing to 2.6 after prompt/schema tuning.
  Revision, deprecation, erasure and origin tracing differentiated systems.
  Test each contract separately. No backend rewrite follows. Withdrawal
  preserves history here, so physical erasure is outside this comparison.
- [TrajWiki, NeurIPS listing](https://neurips.cc/virtual/2026/loc/atlanta/poster/155885)
  and [author version 2, Appendix B.4 Table 8](https://arxiv.org/html/2608.00967v2).
  In the matched follow-up the full system scored 42.0, latest-only 37.5,
  summaries-only 24.8 and dense RAG 40.3. The comparison with full context
  included zero in its interval. Preserve primary records and temporal links.
  Do not import the expensive generative wiki or assume a gain over simple
  retrieval. Snapshot selection and evidence delivery need separate checks.
- [UMA, EMNLP, Table 1](https://aclanthology.org/2026.emnlp-main.1299.pdf).
  Generalist average 75.86 versus 57.74 without raw-context retrieval.
  This trained agent differs substantially from our server. Test addressed
  source reads after a compressed response. Do not add a server LLM.
- [MemR³, NeurIPS, author slides](https://neurips.cc/media/neurips-2026/Slides/149691.pdf)
  and [paper, Table 2](https://arxiv.org/pdf/2512.20237).
  GPT-4o-mini LoCoMo judge scores were 81.55 with the RAG-backed loop
  versus 75.54 for RAG. Full context beat that loop with GPT-4.1-mini
  (89.00 versus 86.75). Give the outside agent coverage and source handles
  to close specific gaps. Compare total calls, latency and budget. A single
  ordinary recall should not prevent a targeted follow-up.

### Agent behavior and tool design

- [AMemGym, ICLR, Table 2](https://proceedings.iclr.cc/paper_files/paper/2026/file/0856bc553d3e3b9827e5140d0ad3bf8d-Paper-Conference.pdf).
  The leading on-policy memory configuration moved three ranks when
  evaluated from another model's traces. Run real agent-managed sessions
  in addition to deterministic replay. Simulated conversations cannot
  establish production reliability.
- [MemoryArena, ICML proceedings](https://proceedings.mlr.press/v306/he26am.html)
  tests whether earlier actions improve later decisions across four task
  settings. [UTILMEM, EMNLP](https://aclanthology.org/2026.emnlp-main.1639.pdf)
  tests evidence use across 1,717 tasks in five domains. Both motivate
  grading the final decision independently from retrieval. Neither tests
  our permissions or proves three tools optimal.
- [A-MemGuard, ICML proceedings](https://proceedings.mlr.press/v306/wei26ac.html)
  studies persistent error feedback and combines reasoning-path consensus
  with stored corrective lessons. Its defense results cannot isolate a
  benefit from document counting. Test whether a past error becomes a
  future instruction. Keep permissions outside retrieved content.
- [Tool-REX, ICLR proceedings](https://proceedings.iclr.cc/paper_files/paper/2026/hash/e54a9889f1048526365ed8fb56c8c8cd-Abstract-Conference.html)
  finds benefits from enriched documentation in tool retrieval. This is
  adjacent evidence about larger catalogs. Keep selection cues when
  shortening descriptions and evaluate tool selection separately from
  argument validity. No cited study isolates our eight versus three tools.

## Project-specific reasoning

A decision document supports “the team selected PostgreSQL”. It does not
by itself establish “production uses PostgreSQL”. The second requires
deployment evidence. A dashboard and a report copied from the same probe
are one known observation for that claim. An independent runtime check
can add support. A user's explicit preference may already have the most
appropriate authority with one statement. Different components, time
intervals or environments can explain apparent disagreement.

The [reconciler](../../crates/memory-mcp/src/knowledge/claims_policy/reconcile.rs)
compares value and qualifiers within a slot and marks equivalent propositions
as duplicates. This classification alone says nothing about shared origin.
Its source gate requires continuity for corrections. Continuity across
versions and independence across witnesses answer different questions.
Keep the [trust rules](../adr/0075-carry-the-existing-trustclass-on-claims-and-edges.md).
The [procedure ranker](../../crates/memory-mcp/src/memory/procedures_service/ranking.rs)
uses a 0.15 evidence-count weight for procedures. Do not transplant it to
factual support. The [December diagnostic](CODEX_NATIVE_WORKFLOW_2026-12-09.md)
and [alias follow-up](ALIAS_BINDING_FOLLOWUP_2026-12-09.md) illustrate why
two correct sources can still fail to justify a subject association.

Under the [accepted support rules](../superpowers/specs/2026-12-13-agent-memory-interface-design.md#support-at-read-time),
apply current authorization,
snapshot limits, withdrawal and claim scope before grouping. Preserve
distinct reasons within shared provenance. Treat missing lineage as
unknown. Use disputed for unresolved material conflict, even with multiple
supporting observations. Otherwise allow corroborated only with at least
two demonstrably independent applicable origins, supported with one
adequate basis, and unverified when none is established. Two is a semantic
minimum for corroboration, not a statistically calibrated threshold.
Attach evidence to each side. Never expose a hidden witness through counts,
status, warnings or continuation. Recompute support when visibility changes.
Do not persist a global truth score or authorize changes from a classifier.

## Local catalog diagnostic

Two isolated launches of the existing local memory_mcp 2.1.5 debug binary
returned the same compact UTF-8 catalog hash. The [capture](AGENT_MEMORY_CATALOG_2026-12-13.json)
identifies the executable by SHA-256. Its build provenance was not independently
reproduced. The protocol advertises rmcp 3.13.0 as server info. The application
version comes from the binary's --version output.

Run `python3 scripts/measure_memory_catalog.py target/debug/memory_mcp` from the
repository root. The [probe](../../scripts/measure_memory_catalog.py) starts
a temporary embedded instance with a clean environment, regex NER and
embeddings disabled. It initializes stdio and reads only tools/list.
The 2025-11-25 catalog contained eight entries totaling 36,702 bytes. Input
schema objects contributed 9,361 bytes and output schemas 20,852. The two
app entries together measured 10,606 bytes including their schemas. Those
breakdowns overlap. The digest covers the ordered array with sorted object
keys, compact separators and literal UTF-8. Transport framing is excluded.

This supports testing compact output contracts and separate app discovery.
Hosts may filter tools or omit output schemas. No model token savings,
selection improvement, task success or HTTP result follows from these bytes.
Repeat with each pinned binary, host and actual provider trace during
[local validation](#local-validation).

## Local validation

Extend the [existing paired design](../superpowers/specs/2026-11-09-agent-memory-outcome-evaluation-design.md).
Controlled ablations are required for optional enhancements. The following
test design has no execution results yet.

1. Compare deployed eight tools, the optimized existing path with equivalent
   write guarantees, and the three-tool candidate with the same retrieval
   backend. Hold model, tasks, budgets and source histories fixed. Separate
   gains from fewer steps, interface changes and backend changes.
2. Within the candidate compare evidence alone, provenance grouping, and
   grouping plus categories. Isolate optional temporal routing and each
   decision classifier in separate comparisons. Change one factor per
   comparison. Repeat on agent-managed histories. Never relax withdrawal,
   snapshot, authorization or integrity rules in a comparison.
3. Pair an original with 1, 5 and 20 copies or paraphrases, independent
   observations with identical wording, shared upstream probes, missing
   ancestry, circular summaries, one authoritative correction against stale
   copies, and two independent witnesses against one credible objection.
   Require no spurious corroboration or concealed conflict. Measure missed
   independent support, invalid attribution and unsupported definitive answers.
4. Cross current, strict historical and retrospective queries with correction,
   source withdrawal, partial claim withdrawal, stale index, re-extraction,
   hidden witnesses and reopened sessions. Include a document with valid
   unrelated claims. Verify source fallback and exact citations. Compare
   hidden-witness and absent-witness responses for unauthorized readers.
5. Score source delivery, evidence use, correct final action, appropriate
   abstention, calls, tokens, latency and failures separately per task family.
   Compare each allowed provider profile with its own baseline. Register
   non-inferiority margins and power before the holdout. A wide interval is
   inconclusive. Any critical integrity or isolation failure blocks cutover.
   Storage compatibility and rollback require independent engineering tests.

## Contract walkthrough

These are design checks for the [target contract](../superpowers/specs/2026-12-13-agent-memory-interface-design.md#tool-contract).
Run each through stdio and HTTP before release. None is a measured result.

| Workflow | Observable acceptance condition | Remaining decision or risk |
|---|---|---|
| Store a source, immediately read it in a new session | Receipt ID resolves before enrichment. Pending evidence is identifiable | Verify lexical eligibility independently from an exact ID read |
| Lose a response after one item commits, retry the same keyed batch | Same ID for committed item, remaining work resumes, no duplicate, valid items survive a bad date | Distinguish item validation from rejection of an invalid envelope |
| Explicit alias with no extracted facts | Repeat the [Observer 47 regression](ALIAS_BINDING_FOLLOWUP_2026-12-09.md#alias-and-attribute-retrieval-through-the-public-cli) with no agent-side resolve. Retrieve Mara's solar observation with binding evidence, exclude Nora's battery observation for Mara, repeat in lowercase | Supply `identity` in remember. Repeat with an ambiguous alias and a withdrawn binding |
| November decision, observed in December, recorded in January | The observation window selects December. A strict December knowledge snapshot excludes the January record | Test all three axes and February validity independently, including exact range edges |
| Refine a historical query while newer data arrives | Same snapshot preserves the temporal view. Cursor resumes the original result without recomputing offsets | Reject conflicting cutoffs and expired handles. Insert and enrich between pages |
| Withdraw a budget claim while paging a current source | No active budget on subsequent pages or in fallback. Unrelated office location survives. Replay returns already_retracted | Require `cursor_invalidated` with no page, then restart |
| Read a long Unicode source | Authorized pages reconstruct the permitted text without loss or repetition, serialized output respects limits | Measure limits using the [citation case](../adr/0084-bounded-public-explain-citations.md) |
| Time axis absent or ambiguous | A clear explicit axis wins over inferred intent. Ambiguous requests disclose an unapplied range and partial coverage | Include unknown event dates and offset boundaries |
| Repeat a procedure under changed conditions | Return the prior failure and the success with prerequisites. No implied authority to execute | Grade the final agent action independently |
| Two projects in one tenant share a name | An authorized cross-project query finds both without conflating subjects | Compare with and without a trusted hint |
| Two HTTP tenants with identical names, IDs and retry keys | Distinct receipts and results. Foreign handles reveal nothing. A write or withdrawal in A leaves B unchanged | Interleave requests, evict runtimes and restart workers. For stdio repeat in separately configured namespaces |
| Hidden ID versus nonexistent ID | Same observable response, including guidance and any continuation | Verify for read, write references and withdrawal |

The [AMemGym comparison](https://proceedings.iclr.cc/paper_files/paper/2026/file/0856bc553d3e3b9827e5140d0ad3bf8d-Paper-Conference.pdf)
motivates repeating the deterministic cases with the agent choosing actions.
The [MemContract abstract](https://neurips.cc/virtual/2026/loc/sydney/poster/154728)
motivates separate grades for updates and provenance. Neither determines
the representation of aliases or the error behavior of this API.
