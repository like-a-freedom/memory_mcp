# Source navigation workflow

Status: implementation under the user's authorization to change the design and finish the repair; no production default or new MCP tool. This is a distinct workflow intervention, not another prompt-only reader arm.

## Decision and limits

Raw-only and observed-tree candidates both regress the old56-case development set. Actual delivered sources bind correctly, but the model chooses individual occurrences, confuses a closed end with missing evidence and flattens hierarchy. More prompt search cannot establish a reliable relation evaluator. A larger/reasoning model is an alternative with unmeasured cost; it does not provide deterministic completeness checks. Use a source-only, read-only navigation capability with an explicit structured query instead. The agent still must select the right operation, scope, roles and sources; wrong choices remain wrong workflow results.

The capability consumes only delivered context items and a query. It cannot read question IDs, natural-language questions, expected answers, support labels, corpora or evaluation artifacts. It supports named scopes, immediate children, depth-first descendants and explicitly defined list-item unwrapping; enumeration, count and successor operations; exact scope/anchor/role filters; the explicit interactive role selector is the pinned existing interactive-role union, distinct from null (all nodes). Immediate successor and next matching role are distinct relations. It inspects all matching occurrences. Equal established outcomes agree; conflicting or unresolved outcomes return unknown. Only observed scope closure without relevant opacity/virtualization supports completeness. Missing anchors do not prove absence. A present anchor at a proven closed end supports absence.

Preserve source spelling, order and multiplicity. Return known/absent/unknown and input source indices, not invented quotations. No heuristic natural-language-to-query parser, brand list, answer lookup, oracle-derived navigation, automatic query repair, retries or post-trial completion. Unknown syntax and incompatible queries fail closed.

Public deterministic seam: navigate(delivered_items, query), with independently worked source literals. Existing project_sources owns reversible decoding and raw scalar mapping. Existing prompt/classify/freeze/capture seams remain the model workflow boundary. The latter are already authorized; this explicitly documents the new capability seam under the user's instruction to proceed without further permission pauses.

## Qualification

The reviewed workflow also covers ordered `between` queries: two exact named/role boundaries in the same traversal, target nodes strictly between them, and agreement across all matching occurrences. Missing/reversed boundaries remain unknown. Prose retention/date tasks retain a direct, source-bound answer route. They are not removed from the 68-case denominator.

Before inference, new truth copies must register grader-only task intent: either the direct route or a nonempty list of complete acceptable structural queries. This checks operation, scope, traversal, target role, anchor and relation together. The executor and model prompt never receive this metadata. A coincidentally correct value from a wrong query, or a direct answer bypassing a structural task, cannot pass. Original answer and evidence labels remain unchanged; historic truth files are immutable.

Each new navigation output must retain its actual model reply and application receipt. The attempt journal records the reply SHA-256 and finish reason under the request identity; terminal and finished-event mirrors must agree, and capture accounting reconciles the retained reply against that journal. Recomputing a receipt cannot conceal an edited reply. Historical journals without these fields retain their original weaker provenance guarantee.

First prove closed end, clipped end, duplicate conflict, scope and role separation, same-level versus recursive traversal, opacity, list rows, enumeration/count, source identity, malformed input and mutation isolation. Tests do not import the oracle. Then add a separately registered workflow adapter. Preserve every previous prompt/report and old56 gold. Preserve strict68, zero lost previous49, ordered2, source/proof68, complete faults and resource accounting. A passing deterministic component is not a passing model workflow. A failed candidate is retained and rejected; no repeated runs until green. Full-history activation and C2 require their own unchanged gates. Any resource-profile change is preregistered and reported, not called an acceleration.

No generic memory-benefit claim follows a DOM-navigation capability. It qualifies only this structural-source task family; formation, retrieval, autonomous source selection, independent C1/C2 and historical-data debts remain separate.


## v2: distinct provenance and node labels

The first registered workflow failed31/68. Its32 item-handle/node-name confusions justify separating participant field namespaces. The new opt-in `source-query-labels-v2` uses `source_items` for whole delivered-item handles and `{node_label,node_role}` for node selectors, including both ordered boundaries. A literal absent node label remains valid. Participant replies still require the query/source_items or answer/source_items envelope. The executor only renames typed selector fields into the existing canonical query; it neither picks a node nor repairs an invalid reply. It preserves every original query semantic, source closure/all-occurrence rule and grader-only intent. Canonical query is retained alongside original model reply and a versioned receipt. Both variants bind reply content and finish reason to actual inference attempts; historical replay uses archived code.

The v1 result remains FAIL. v2 is a separately versioned development intervention, not an additional repetition of v1. Sources/questions/original answer/proof/task-intent labels, model, budgets,68-case denominator, zero previous49 loss and all strict gates remain unchanged. One registered native capture only after the public deterministic controls and one review/fix pass. No full7 activation on failure and no independent/general memory-benefit claim.

## Grader-only target-role diagnosis (28 November)

A separate diagnostic may compare each registered and actually executed query on the delivered source. It must validate the frozen capture, runtime completion and all actual reply journals first; a failed original reader score is allowed, damaged accounting is not. It must not mutate grades, receipts, prompts or candidate acceptance. Only immediate-successor target-role alternatives can be source-equivalent: all other query fields match, all per-scope/per-anchor observations and source-item indices agree, and every observation is known or proven absent. Missing/clipped evidence remains indeterminate even when both aggregate answers are UNKNOWN. Other operation/traversal/relation differences remain different intent. Report original strict score, diagnostic categories, zero model calls and auditor/executor hashes separately. The optional observation view does not change default executor output.

## V3 relation-contract repair and bounded development pilot

Root cause: v1/v2 say next_matching requires an explicit request to skip other roles, but frozen tasks legitimately express that by selecting a role sequence: “among links” or “next button”. An intervening other-role sibling is not part of that sequence. V3 separates scope, traversal, target role and relation in its public instruction. Immediate adjacency remains distinct; no executor operation, canonical query, truth label, source proof, output parser, model, sampling, token limit or grader acceptance is relaxed. A source handle remains distinct from a node label. Missing requested labels remain literal. JSON fences are explicitly prohibited, not stripped.

The opt-in `source-query-relations-v3` gets a new prompt and pins; v1/v2 prompts and captures stay unchanged. A single exposed 12-case diagnostic pilot precedes any full68 qualification. It contains all6 observed operation/relation defects, both invalid-JSON cases and4 prior successes (between, count and both ordered enumeration controls). Selection is failure-enriched development diagnosis, not independent accuracy estimation. One native Apple Silicon capture, same local model/temperature0/256 tokens/60s per request/no retries; outer process deadline600s includes validation/startup/cleanup. Register exact IDs and source/gold hashes before inference. Require12/12 strict,12/12 binding/proof, zero inference/accounting faults and no lost prior success to proceed. A failed pilot is retained, not repeated until green. A passing pilot only allows prospective full68 qualification; it never activates full-history7 or C2 itself.

## Verified annotation defect: next prospective qualification

The sole remaining v3 pilot failure is a valid `role:null` query for an unqualified item between adjacent list boundaries. Independent source/question review found8 overspecified `link` target-role annotations among68:7 `list_items` tasks plus the unqualified direct-child Footer task. The separate `evals/corpora/navigation-intent-v2/shared40-truth.json` appends exact whole-query alternatives: null/interactive for those7 list-item tasks, null for Footer. Scope, traversal, anchors, relation, answer labels, proof spans and other60 intents remain unchanged. List-items null/interactive equivalence follows from the executor's interactive-action row contract, not equal UNKNOWN outcomes. Explicit button/link/control/any-node questions keep their constraints.

Durable public counterfactual controls require a button between link anchors to be included, reject link-only omission, wrong anchors and wrong traversal, and retain UNKNOWN for clipped/conflicting occurrences. Old truth, pilot11/12 FAIL, v2 scores and capture receipts remain immutable. Corrected-annotation replay of the existing12 replies is12/12, explicitly post-hoc measurement calibration with0 model calls and no participant/candidate promotion.

The next candidate pairs the reviewed v3 prompt with the corrected annotation revision. Because the failed pilot exposed a verified measurement defect rather than an uncorrected participant failure, do not repeat that12-call pilot to seek a green result. Proceed only to a newly frozen full68 qualification after the model-free counterfactuals and unchanged historical replay pass. This replaces the defective pilot measurement as the admission basis for that new candidate; it does not declare the old pilot passed. Full68 still requires68 strict,68 source/proof,ordered2/2,zero faults/unknown capture accounting and no loss of previous49 successes, same model/sampling/token/request budgets. No full7 or C2 activation before that actual full qualification. Report the annotation change separately from participant improvement.

## Full-history applicability gap discovered before activation

Read-only inventory of the exact seven frozen full-history delivered contexts is retained under `evals/longmemeval_v2/results/2026-11-28-full-history-navigation-applicability/`. Five cases have no named main/navigation/list/toolbar scope; the other two only have an unrelated named Page list. The customer-action sources include incomplete main scopes while exposing a locally bounded action sequence. The existing exact nonempty-name/whole-scope-closure contract cannot directly express these tasks. Short named-scope qualification, even if green, therefore does not authorize an unexamined seven-history run.

Before activation, qualify an explicit source-only anonymous-scope/bounded-region contract against the delivered seven sources without model calls. It must keep original navigator semantics/versioned replays intact, distinguish local observed adjacency from complete enumeration/global absence, inspect all genuinely matching occurrences, and retain conflicting, missing-boundary, opacity and clipping controls. Do not manufacture a toolbar label, silently treat an incomplete main as complete, select a favorable source occurrence, or use question IDs/answer labels inside execution. This is a capability-design gap, not an extraction or memory-retrieval regression.

### First bounded capability slice: exact anonymous scope

An empty accessible scope label is valid observed data. Add opt-in `anonymous_scopes=True` to the existing public `navigate` seam; permit an empty scope name only, retain nonempty roles and exact nonempty boundary labels. The default and existing frozen variants remain unchanged. This only removes an invalid syntax restriction: every anonymous scope of that role still participates in agreement, and incomplete/conflicting scopes stay UNKNOWN. It must not pick the first anonymous scope, infer a toolbar label, relax closure, or activate a model variant. Public RED→GREEN starts with a closed mixed-role anonymous list; subsequent conflict/clipping/default-rejection controls protect the boundary. This first slice cannot yet disambiguate several anonymous lists or answer bounded customer toolbar questions, and is not full7 activation.

### Explicit observed regions

Public deterministic seam: `navigate_regions(delivered_items, query)`, separate from unchanged `navigate` defaults. Query keeps the six structural fields; scope has exactly name, role, contains and bounds. Empty scope name is allowed. `contains` is null or one exact nonempty name/role selector of a member of the chosen traversal. It selects regions by a positive observed context, not by a fuzzy role/brand rule; every matching occurrence across every delivered item participates. No matching positive discriminator means UNKNOWN. This claim is conditional on observed region identity; a fragment that never exposes its discriminator is not established as that region. Such omitted identity cannot be interpreted as global absence, and the model workflow must still satisfy independent task-intent and source/proof coverage. Unparsed potentially matching scope headers are conservatively UNKNOWN.

`bounds` is null or exact first/last selectors, inclusive. It is supported only for immediate-child traversal. Both boundaries must occur uniquely in that traversal in forward order; missing, reversed or duplicated boundaries are UNKNOWN. A fully observed bounded interval may close locally despite an incomplete enclosing main. It does not close the rest of the main. Relevant virtualization/position/opacity, inconsistent sibling indentation and unparsed evidence between boundaries prevent completeness. Without bounds, original whole-scope closure remains mandatory. All matching local region outcomes must agree; conflict or an unresolved matching region yields UNKNOWN. Successor/between/count/enumerate retain their meanings inside that explicit interval. Between excludes its own question anchors, whereas the region bounds are inclusive.

No natural-language parser or oracle enters execution. Tests and literal expected values exercise only this public source/query seam. Register model intent (including contains and bounds) and support proof separately before any future inference; model-generated context filters cannot evade source/proof or intent checks. This slice alone neither qualifies participant selection nor authorizes another full68 or full7 capture.

Observed-region review correction: list-item traversal must retain a positive discriminator exposed as an immediate interactive action in an invalid row (or malformed direct action) before rejecting the row shape. Such a region is matching but unresolved, and must contribute UNKNOWN/source identity. It must not disappear while a favorable valid region survives. One fresh scoped review found this Important defect; public regression RED→GREEN and96-test pass verify the fix. Author-written query feasibility7/7 was independently checked against literal sources, with no participant inference or promotion.

## Atomic semantic operators (implementation decision, not qualification)

The terminal v3 observation has20 correct-value/proof results with wrong task intent. Repeating instructions or increasing token budgets alone is not justified. A source-query-operators-v4 arm replaces independent operation/role/relation fields with one explicit operator. Alternatives considered: more prompt examples (does not remove contradictory combinations), a larger/reasoning participant (cost unqualified), or this deterministic syntax adapter. The user authorized design changes and continuous repair; select the adapter, without changing executor semantics or scorer acceptance.

Query has exactly operator, scope, traversal, anchor. Operators are adjacent_node/control/button/link; next_control/button/link; enumerate_nodes/controls/buttons/links; count_nodes/controls/buttons/links; between_nodes/controls/buttons/links. Adjacent means immediate in the chosen traversal; next means next_matching. Node(s) maps to null, control(s) to interactive, button(s)/link(s) to exact roles. There is deliberately no next_node synonym. Unsupported operators fail, never guess. Enumerate/count require null anchor, adjacent/next require one typed selector, between requires first/last typed selectors. The existing executor validates all canonical semantics.

Scope is a typed node selector for named whole scopes, or the explicit region selector with exactly node_label,node_role,contains,bounds. Region contains and both bounds use typed selectors with the existing observed-region semantics. No automatic context, bound, traversal, target or source selection. Preserve one-to-eight participant source handles; receipt stores exact model bytes plus canonical query and executor result. Direct prose route remains available and requires grader-only direct intent. Canonical named queries retain old intent labels; region intent requires complete explicit region queries validated using navigate_regions. Legacy arms cannot accept region syntax. Replay must use the arm that produced the receipt. No question parser or evaluator metadata enters translation.

Public seams remain protocol_messages/freeze/capture/classify/execute. Deterministic tests establish filtered next versus adjacency, malformed extra fields, local regions, intent/proof refusal, and replay mutation. Old prompt bytes and accepted canonical queries remain unchanged. Pin the adapter module in future registrations. No inference is authorized by a passing syntax slice: a prospective exposed diagnostic with independently reviewed tasks and a preregistered resource envelope must establish cost and semantic selection before another full68; full68 strict/no-loss, full7 and C1/C2 gates remain unchanged.

V4 diagnostic registration: twelve original source-reviewed cases (eight v3 failures covering envelope/role/relation/traversal, four prior successes including both ordered controls) are frozen in 2026-11-28-atomic-operator-pilot before one native capture. Same model/temperature0/256 tokens/60s request/no retries,600s outer watchdog; inference estimate12×8.923≈107s plus validation/startup based on v3, not a causal speed claim. Require12/12 strict/proof/source, both ordered, all four prior successes and complete journals/cleanup. On failure stop candidate; a pass only admits new full68 registration, never full7/C1/C2 directly. Exact selection and unchanged source/gold/intent archive retained. This named-scope diagnostic does not qualify new anonymous-region selection.

## Question-only operator diagnostic (completed, rejected)

The initial operator+traversal design was rejected before inference (zero task calls). Source-free questions cannot establish source-specific traversal, and generic item questions cannot inherit source-derived link/control roles. Preserve its original registration under question-intent-diagnostic as rejected evidence.

The corrected diagnostic supplies only the question and a public operator contract. Bare item means generic node; unqualified follows means immediate adjacency. Original source-aware gold and strict68 gates are unchanged. Separate question-only labels were reviewed before capture; source/answer/task IDs are not model inputs. Public seams are intent_messages(question) and classify_selection(allowed_operators, terminal_output). No source-derived traversal output is requested or graded.

One frozen native local12-question capture used the same model, temperature0,256-token ceiling,60s/request,zero retries,600s watchdog and5s cleanup grace. Actual replies, usage, terminal mirrors, watchdog limits and intentional owned-worker SIGTERM are reconciled. Eighteen deterministic diagnostic controls pass. Result10/12,0faults,33.905s outer: FAIL. Two adjacent/next-matching errors persist without sources. This does not causally prove source bias or improved memory quality, since both source delivery and output task changed. Evidence: evals/longmemeval_v2/results/2026-11-28-question-operator-diagnostic/.

The diagnostic hypothesis is stopped, not repeated until green. No two-stage model workflow, full68/full7/C1/C2 activation or reader qualification follows. Any materially new reader design must verify requested relations against source-grounded proof and independently reviewed counterfactuals, retain positive-task success separately from safe abstention, and satisfy unchanged qualification/no-loss gates. No question regex parser, task-ID lookup, oracle-derived execution or automatic expected-intent repair.

## Reasoning-enabled participant profile: bounded diagnostic

The existing local worker explicitly disables thinking. A distinct participant
profile may test whether reasoning repairs the two source-free relation errors;
this changes inference behavior and resource allowance, not the operator prompt,
labels or executor. Under the user's opt-out from further design questions,
choose one exposed12-question diagnostic with the identical reviewed tasks and
prompt, the identical local weight bundle, temperature0, zero retries,
60s/request,1024 completion tokens including reasoning,600s outer watchdog and5s
cleanup. Do not screen multiple budgets or models. The alternatives are another
prompt rewrite (unsupported by prior failures) and question heuristics (excluded
by the execution contract). Reasoning has an explicit cost tradeoff; no speed
or independent accuracy claim follows.

The worker's old256-token/nonreasoning profile remains the default. The opt-in
profile must be chosen before requests and reject mismatched generation. Retain
the complete generated content and charge all tokens in the existing journals.
The pinned tokenizer places the opening think marker in its generation prompt;
its generated output must contain exactly one closing think marker followed by
the JSON final answer. A separately named classifier may parse that protocol
boundary, never recover malformed JSON, strip fences, pick among answers, or
accept truncation. The old classifier and archived outputs remain unchanged.
Source-free intent12/12, zero faults and verified resource/cleanup accounting
are required; any failure rejects this profile. Even a pass does not qualify a
reader, a two-stage workflow, full68/full7, C1 or C2. A source-grounded workflow
and all their original gates remain required independently.
