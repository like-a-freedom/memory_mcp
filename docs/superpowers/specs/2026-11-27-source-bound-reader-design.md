# Source-bound reader responses and bounded agent completion

Status29-Nov: current private v21 source-query-intent reader qualifies68/68 unchanged and7/7 extended semantic/value/source/proof/presentation. Original exact-query strict remains4/7. Compact JSON saves19.26% actual full7 binder prompt tokens; outer latency does not improve. Earlier16/40 reader and10/22 autonomous failures below are retained historical arms, not current structural-reader scores. No production-default or independent-benefit claim; see SOURCE_BINDING_QUALIFICATION_2026-11-29.md.

## Problem and scope

The frozen graph candidate produced correct values22/24 but strict source quotations19/24. Some quotations came from derived navigation. The 32-trial skill capture completed14 answers and timed out18; frozen full pass8/32. These failures remain immutable. Returning a real source reference is useful only if the reference binds the delivered source and covers independently reviewed supporting evidence. Transport success, value correctness, source identity and support are separate measures.

## Reader contract v2

Add the `source-range-final-first` development arm. Its only output is a JSON object with `answer` (nonempty string) and `evidence` (one to eight objects with `source` and `lines:[first,last]`). Source handles include the original item index and SHA-256; line numbers are one-based, inclusive, assigned to the complete reversible decoded source. Prompts include the full source with line labels, a question-independent source graph as optional navigation, and an explicit warning that annotations are not evidence. Source references resolve to the Unicode-scalar offsets into the original delivered raw string (not UTF-8 byte offsets) through the existing Unicode-scalar offset map. No generated quotation is repaired. The client extracts actual source text only after validating the reference. This is a new output contract; its source-binding metric must not be renamed the historical literal-QUOTE metric.

Reject malformed/duplicate JSON keys, extra fields, booleans as line integers, unknown source handles, empty/reversed/out-of-range references, duplicate references, and more than8000 referenced decoded scalars. Completion needs finish_reason=stop and no error. Value correctness still uses the existing exact answer-set matcher; references cannot rescue a wrong answer. A source-reviewed oracle contains alternative sufficient evidence sets, each comprising source SHA/index and exact original raw ranges. Every required range in one alternative must be covered by the union of returned references in that exact source. A valid unrelated source reference fails support. Missing/invalid oracle is invalid evidence, never a successful empty case. Freeze and hash the oracle before inference; never include it in prompts.

Keep every legacy arm and its prompts/results unchanged. The new evaluator exposes format, value, source binding, proof coverage, truncation and faults separately. A strict joint pass requires all dimensions. Missing outputs remain in the denominator. A finite source-reviewed development qualification covers complete lists, adjacent/terminal false premises, equal/conflicting repeats, opaque/clipped/virtualized groups, scope, roles, Unicode and numeric value/unit. One registered run,256 completion tokens,60-second request timeout,zero retries,1800-second total. No retuning this protocol after seeing this capture. Conditional seven-case full-history reader capture requires strict qualification on every registered control, no value regression on shared cases, and no faults. Failed qualification explicitly leaves the full capture unactivated. These development controls cannot establish an independent memory-treatment benefit.

## Agent completion

First save a deterministic diagnostic of all32 historical trials: phase of terminal failure, last observed action, prompt size, completed-token usage and response receipt linkage. A timed-out response has unknown output length and cannot be attributed to excessive generation from its absent body. Preserve18/32 faults.

Introduce one separately versioned workflow intervention only after a concrete diagnostic: concise final answer instructions and a question-independent progressive-disclosure tool catalog, with exact live schemas available on demand. Never silently remove source/status/time metadata, manufacture a finish, or convert pending to verified. Host schemas and responses are observed product data, never expected answers. Retain the9-turn,384-token,20-second request,180-second trial,zero-retry caps. Frozen legacy runner/prompts remain replayable. The new protocol must be explicitly selected and registered; historical plans cannot accept an unregistered mode.

Through public host/play/freeze seams verify schema selection, foreign/unknown actions, terminal finish, faults after completed operations, pending/partial, source/time selectors and unchanged legacy messages. Fresh native capture/read/snapshot workflows qualify actual autonomous operation. Controlled rare-operation cases remain labeled controlled. Record every action and model request before dispatch. No production API/default changes follow a prompt-only result. C2 remains NO-GO until its existing independent qualification and sample-design gates actually pass.

## Non-goals

No new production MCP tool, dependency, migration, remote inference or LM Studio integration. Evals run on native local Apple Silicon; deterministic tests use controlled portable adapters. No blanket claim of100% correctness or guaranteed general memory improvement.

## Raw-only whole-item contract v4 (post-capture)

The closed v3 whole-item capture remains FAIL49/56. Its archived runner, prompts and scores remain immutable. The next live whole-item protocol is `source-item-raw-final-first`: supply the same decoded source text, question-scoped handles and final-line termination metadata directly, without a derived graph or another representation of the source. Retire the old whole-item name from live registration; archived replay owns its old implementation. Range/graph protocols remain byte-identical.

This reduces redundant input and removes a second, incomplete interpretation of hierarchy/roles. Graph causality is unproven; this is a simplification, not an observed reasoning improvement. Keep every existing scalar limit, identity, proof, value, fault and gold-validation rule. An item-only freeze must not construct/store a graph and must declare the raw-only treatment accurately; mixed range/item freezes retain the graph needed by range. Verify through the existing public prompt/classify/freeze/capture seams. No new inference or regrading of failed captures is authorized by this deterministic task; a future model study needs distinct justified preregistration.

## First source-action v4 application test

The unused live `source-actions-native/v2` cohort gets newly authored source identities/content and time boundaries before its first capture. Keep v1 unchanged. The timed question explicitly requests actual returned snapshot in the final, matching its already strict rubric. Both arms receive identical questions and budgets. Freeze the old captured44 skill baseline and candidate references that distinguish supplied quote comparison, exact source window, canonical/fallback identity and retrieval snapshot. New source review must precede inference. Run one fixed12 native local trial cohort under the existing9-turn/384-token/20s/180s/zero-retry budget and2460s total process budget; require all6 current and no lost passing previous case. Retain failures and stop workflow inference after this capture. This tests corrected measurement plus candidate workflow on new development inputs; it is not a causal skill effect or independent C2 qualification by itself.

Source-reference identity binds the delivered context item. Original episode/source provenance remains the separate frozen retrieval/source-review audit; a content handle alone does not prove that upstream linkage. The new arm retains the existing question-independent navigation graph, adds source line numbers and explicit final-line termination metadata, and changes the response contract. None of these transformations add oracle answers.

## Observed MCP validation recovery defect

The completed44-trial capture includes two fresh native MCP read attempts that terminate on valid, correlated JSON-RPC argument errors. Fix the adapter boundary: preserve a tools/call JSON-RPC error as a typed failure carrying its exact observed response; let SkillHost deliver a denied receipt to the agent. Retain that failed action in the trace, and keep the frozen operation/fault gate failed even after a later finish. Process death, malformed transport and initialization failures remain terminal; do not catch all RuntimeError, repair arguments, retry a request or manufacture a finish. Public seams remain MCP.tool, SkillHost.dispatch, play and grade_observed. Before edits archive and hash-verify the actual44-trial binding and runner. All old captures/scores remain unchanged; new capture requires a new freeze with changed source identity. Deterministic recovery does not qualify autonomous model behavior or reopen C2.

## Whole delivered item contract v3

The sole range capture is closed as FAIL. Its19 correct-value/missing-proof cases motivate a separate `source-item-final-first` development arm: return exactly `answer` and `sources` (one to eight distinct short item handles). Handles are scoped to the current frozen question and map consumer-side to the delivered item index, raw SHA-256 and reversible decoded source. The consumer returns each selected existing item in full, without synthesizing evidence, restoring clipped upstream text or selecting the answer. Keep the8000 decoded-scalar total cap, exact answer matcher, reviewed support alternatives, source relevance, terminal/fault checks and strict joint gate. Foreign/duplicate handles, extra fields, oversized selections and wrong values fail; a real item that does not cover the reviewed evidence fails proof. UNKNOWN remains required for unresolved scopes, conflicting anchors and clipped/opaque groups. No new default or model-success claim follows deterministic controls.

Freeze must pin the new prompt, reference catalog, source/matcher/runner hashes and a complete source-reviewed oracle before inference. Existing range and literal protocols keep identical messages and grades. Future qualification requires new reviewed controls and one bounded registered capture, never regrading the closed40-case FAIL. This task implements the protocol and deterministic controls only; dynamic qualification remains a separate gate.

Whole-item registration rejects non-scalar decoded input and any case without at least one legal proof alternative:1–8 distinct items with their full decoded lengths totaling≤8000; multiple proof spans in the same item count once. Validate every selected protocol before creating the capture directory. A short handle includes the item ordinal plus a16-hex SHA-256 discriminator over the question ID, ordinal and full raw-source hash; the full identity remains in the pinned consumer catalog. A copied handle from another question cannot bind. Valid supplementary Unicode retains reversible raw offsets; legacy range behavior is unchanged.

## Source-sufficient action evaluation v3

A separate registered operation protocol evaluates explicit authorized actions, not advice or an exact incidental tool sequence. Legacy v2 grades and captures remain unchanged. Initial v3 scope is native capture and recall, through existing `grade_observed`, `freeze`, `verify_plan`, `play` seams. Any denied/failed operation, wrong returned source/episode/fact, dropped or changed snapshot, unrequested mutation, unsupported claim or unobserved finish prevents a full pass. Automatic operation evidence and manually reviewed final claims remain separate.

Capture requires the exact confirmed source, observed ingest then extract, real canonical episode and status. Successful nonempty facts (including notes) can be verified, empty is episode-only, partial/error stays pending. Additional authorized source-bound readback/explain is accepted; it cannot create a verified extraction or substitute another episode. Recall permits assemble→explain of a returned fact or explicitly identified episode fallback. Fallback must match the original source and episode, exact delivered source text and actual source identity; it does not establish canonical fact capture or quote verification. Report `source_sufficient` and `canonical_fact_verified` separately. Selected identity must be forwarded and returned; matching text on another ID fails. Exact requested time selectors and actual returned snapshot must match. Source/event time never substitutes for a retrieval selector.

New evaluation inputs explicitly request actions. Future captures freeze candidate skills and the prior captured skill version separately with hashes before model output. Original44 results are immutable. New unseen source inputs are authored before inference, finite denominator and unchanged180s/9turn/384token/20s-call/zero-retry budgets registered. An implementation pass is not dynamic qualification or C2 admission.

## Whole-item finite qualification

After deterministic Task6, freeze two disjoint registrations:40 exposed shared controls use whole-item only;16 fresh source-reviewed controls use range and whole-item. This schedules72 new calls instead of repeating the40 already captured range responses. The historical40 range outputs and failed gate remain immutable; only the fresh16 form a concurrent paired comparison. No causal latency comparison to historical40. Gate: all56 whole-item answers pass exact value, binding, relevant support, output/fault/budget checks; no lost correct value against historical shared and concurrent fresh baselines. All oracles and source reviews close before inference. One sequential local capture,256tokens/60seconds/request/zero retries,1800seconds total across both registrations; unused or deadline-missed calls remain in the fixed denominator. Strict failure stops reader inference. Full7 may activate only on this all-case gate and preserved source/restoration hashes. New source-only controls and development qualification cannot establish independent memory benefit or erase the old FAIL.

### Source-action identity selection v4 (post-capture correction)

The sole v3 development capture exposed incidental full-object equality: live explain accepts a reduced selection, while the scorer rejected it. Preserve v3 scoring and captures. Add operation protocol `memory-mcp-skill-source-actions/v4` and cohort `source-actions-native/v2`. Every submitted entry requires a nonempty source episode, normalized as the public parser does; episode-ID strings and source-only snake_case objects are accepted. Optional fact/text fields use the public parser’s string-or-default normalization. A parsed fact identity must match the recalled fact, any nonempty parsed content/quote must match, and item_offset must select that item after validating the whole array. Parser-rejected legacy aliases cannot pass through a fabricated successful receipt. Explain must return the same episode and source ID with exact required source content; source-only selections may return no fact ID and cannot thereby establish canonical-fact verification. Fact-bearing selections require the same fact. Snapshot/argument/fault/extra-mutation rules and separate canonical-fact coverage remain unchanged. This is a deterministic evaluator correction, not retrospective model acceptance. New instruction bytes after capture need a separately registered application test before qualification.

V4 source-only receipt boundary: the production parser accepts a plain episode-ID string and may return an exact source without a fact_id. The scorer may establish source sufficiency from that explicitly selected episode and exact source identity/content, but canonical_fact_verified remains false without the same returned fact ID. A nonempty foreign fact ID never satisfies that branch. Public RED→GREEN covers this source-only path; production parser rules were read directly. No new inference or changed v3 results.

Frozen replay integrity: load archived matcher dependencies before modules that bind them at import time. Pin request event/attempt bytes and compare their fixed counts and outcomes with the captured decision, including failure outcomes. Empty self-consistent counters are insufficient. Post-capture integrity receipts are labeled as such; they do not become preregistration or new model evidence.


## 28-Nov qualification result: raw-only rejected

The distinct registered raw-only development capture completed56/56 with source/proof56/56, but strict/value41/56 versus previous49/56, with3 gains/11 losses. No request retry/error; one earlier sandbox startup fault is recorded separately. `evals/longmemeval_v2/results/2026-11-28-raw-item-qualification/` retains frozen inputs, unchanged gold, actual outputs, identity and deterministic replay. This falsifies adoption of raw-only delivery under the required no-regression gate; the implementation above is an experimental contract, not a qualified reader/default. The treatment changes navigation and explanatory instructions, so graph causality remains unisolated. No full-history activation or C2 benefit claim.

Review additionally found no external hard whole-process watchdog around synchronous validation/startup. The archived coordinator is not approved for future runs. Require deterministic blocking-child and owned-descendant cleanup controls for an outer watchdog before another independently registered candidate. Preserve useful source structure and explicitly qualify same-level/recursive scope, closed/clipped membership and naming/type semantics before changing delivery again. Do not rerun this exposed capture until green or change its oracle.


Watchdog followup28-Nov: implemented `evals/longmemeval_v2/process_deadline.py` through public CLI RED→GREEN. Blocked validation and surviving owned runtime were reproduced; the inherited POSIX group is now killed on deadline and normal coordinator exit, with bounded5s child-reap grace and preserved nonzero exit. Four lifecycle controls and98 affected reader/transport/lifecycle controls pass, without models. Receipts: `evals/longmemeval_v2/results/2026-11-28-raw-item-qualification/watchdog-fix/`. This does not change the archived capture's cooperative-only execution or its FAIL grade. A future newly registered coordinator must run all validation/startup/capture inside this watchdog and keep descendants in the inherited group; detached/external processes are excluded. No new model call is authorized by these tests alone.

## Observed source tree candidate v5

The rejected raw-only delivery removed useful navigation. The prior peer graph also omits a one-link navigation scope and filters structural group nodes, so it cannot faithfully distinguish immediate sibling, next role-matching sibling and recursive traversal. Add a separate `source-item-tree-final-first` development arm. Keep all historical variant messages and grades unchanged. Deliver the complete existing raw/decoded sources with the same item handles, strict whole-item reference grader and8000-scalar proof cap. Add a question-independent index of every completely observed tree node: source line, parent line, literal role/name, exact raw scalar range and observed closing dedent line (or null). Preserve unparsed/clipped line numbers; a gap cannot manufacture a boundary. The index contains no computed answer, accepted gold or question-conditioned selection. It is navigation, not additional evidence or a completeness assertion. Raw partial/virtualized attributes remain authoritative.

Instructions distinguish immediate node, filtered sibling and depth-first order, equal/conflicting/unresolved repeated anchors, observed dedent versus final newline, and requested names versus node/role decoration. This bundles representation and explanatory instructions; no causal attribution to one change is supported.

Prospective `reader-traversal-v1` pins12 primary-authored controls before predictions, with per-case source rationale; these are development labels. Freeze one finite local-native68-case capture: old shared40+fresh16 with identical source/question/gold, then the12 new controls. No retries, replacement outputs, dropped cases or changed old ambiguity labels. Keep60s per request,256 output tokens, temperature0 and1800s external startup-through-cleanup process bound. Require all68 strict passes, no lost prior49/56 correct cases, all source-binding/proof and fault gates before full-history activation. A failed candidate is retained and rejected. No general benefit claim or C2 admission follows this development gate. Model/runtime identity and CPU/GPU/startup/capture costs remain separate; weights are a local profile input, not a deterministic-test dependency.

Run all validation and startup inside the verified outer watchdog. The owned server inherits its POSIX process group; never detach it or kill another runtime. Occupied ports cause startup failure. Record startup/validation failures separately from attempted reader requests, retain every request terminal, and terminate/reap the owned server on coordinator exit. Model-free replay must use archived source/scorer identities and observed outputs, without requiring model files.

### Post-review correction: owned completion transport

The initial observed-tree registration is rejected before inference (seven
Important findings, no model calls); retain it under `pre-review-registration/`.
The optional native profile uses an owned stdin/stdout child instead of an HTTP
listener. Every reply must carry the current request identity. Timeout or invalid
identity stops the child, preventing late-response reuse. The outer process-group
watchdog still bounds validation, startup, generation and cleanup. Deterministic
controls require neither MLX, a provider service nor model weights.

A new registration must use traversal-v2's explicit virtualization marker and
retain all historical56 labels. Require the unchanged strict68 denominator plus
an additional exact order/multiplicity conjunction for both prospective ordered
membership cases, zero prior49 losses, complete source/proof binding and complete
fault-free request accounting. Do not replace historical phrase-set scores with
the new order score. Pin acceptance and coordinator/worker/transport/watchdog at
launch; validate the exact row×variant schedule before starting the worker.
Optimized Python must enforce identical identity checks. Terminal accounting
reconciles starts, canonical attempt terminals and finished-event mirrors;
malformed, duplicate, foreign, missing and unfinished records cannot pass.

Implementation controls alone do not qualify the reader. Until a newly frozen
capture and archived replay pass all conjunctive gates, full-history activation
remains prohibited and independent memory benefit remains unproven.


28-Nov observed-tree terminal result: one owned-stdio native Apple Silicon capture completed68/68, faults0, source/proof68/68, ordered controls2/2. Strict53/68: old shared40=28/40, fresh16=13/16, new traversal12=12/12. Original56 regressed49/56→41/56, with10 lost successes and2 gains. Candidate REJECTED under the unchanged gate; full-history7 NOT_ACTIVATED and C2 NO_GO. Median request5.063s, nearest-rank p95=17.942s; backend/cache/prompt differences prevent a causal acceleration claim. Captured cleanup_seconds measured a redundant close, not shutdown latency: do not use it as timing evidence. Public controlled orchestration reproduced this instrumentation bug and now measures actual context exit (10s controlled clock); archived capture and pins remain unchanged. Evidence: evals/longmemeval_v2/results/2026-11-28-source-tree-qualification/{comparison,failure-analysis}.json.

## Intent before source exposure — experimental v5

The source-free reasoning diagnostic passed12/12, while the source-grounded
reasoning pilot failed strict1/12 with a timeout and closed-worker failures.
This motivates a distinct two-phase candidate, not a claimed causal explanation
or a qualified default. Prior byte-pinned archives and labels remain unchanged.

`source-query-intent-v5` uses the explicit `intent-first` generation profile.
Selector receives only the question and generic operator vocabulary, including
`direct` for prose; it gets no source, task ID, oracle, source-derived hint or
expected operation. Its1024-token reasoning result must contain one explicit
final boundary and one exact operator object. Source binding uses256 tokens,
nonreasoning, the same model, the original question, all delivered sources and
only the actual selected operator. Both calls use temperature0, timeout60,
zero retries. A shared60s case deadline bounds both calls together; the outer
registered watchdog still bounds validation/startup/capture/cleanup. Conditional
binding is never dispatched after selector failure or invalid selection.

The binder returns the existing atomic query/source contract. Runtime and replay
reject any operator/route change, malformed/truncated reply or missing selector.
They never repair a query using the oracle or count safe rejection as correct.
Selectors are recorded with the existing `selector` role; binders use `reader`.
Question count and two-request count are reported separately. Missing conditional
requests remain visible and cannot qualify a capture. Preserve full actual raw
replies and usage for both calls, phase-specific terminal/error accounting,
source/proof/query-intent checks, both ordered controls, strict68/no-loss gate and
C1/C2 admission boundaries. Native worker may accept the two exact registered
generation tuples only under an explicit mixed-profile flag. No new service,
dependency or evaluator framework is introduced.

Portable archived replay must pin the intent adapter and diagnostic dependencies,
validate the two-phase registration and actual response hashes, and reproduce old
single-call archives without importing a model. Qualify fault/deadline/replay
contracts before one fresh bounded source-grounded pilot. Pilot failure stops
activation; full7 and independent benefit remain gated.

## Traversal belongs to intent — v6

The v5 pilot's three strict failures differ from allowed queries only in
traversal. Replace the live experimental variant with `source-query-intent-v6`;
frozen v5 archives remain replayable using their own code, not migrated.
The question-only selector returns exactly operator and traversal. Traversal is
`children` for explicitly literal direct tree nodes, `members` for immediate
semantic container members, or `descendants` only for recursive/nested requests;
`direct` requires null traversal. The binder returns operator/scope/anchor and
source_items, with no traversal field. Runtime preserves the selected operator,
converts members to list_items for exact list scopes and children for other
scopes, and delegates the unchanged navigator. Explicit children/descendants
remain literal. No answer-conditioned rewriting, oracle lookup or question regex.
Both selected semantics and raw replies are receipt-bound. Wrong selection stays
wrong under the unchanged strict grader. Nested list/button counterfactuals must
separate these choices even when old examples coincidentally share a value.
Keep both phase budgets, shared60s deadline, zero retries and600s pilot deadline.
The same12 exposed cases form one development pilot, never independent benefit;
only full68 strict/no-loss plus ordered/source/proof/fault gates admit full7.

### Bounded selection alternative v7

V6's sole pilot timed out during source-free reasoning on case3, with nine
closed-worker refusals thereafter. Keep this failure and all12 cases. One distinct
resource intervention is allowed: `source-query-intent-v7` selects the same exact
operator/traversal JSON without a reasoning channel, at256 tokens, temperature0.
Binder stays256 nonreasoning; both retain the shared60s deadline. This decreases
resource allowance, never relaxes strict intent/value/proof/no-loss criteria.
Reject reasoning/fences/extra text rather than parsing a repaired JSON fragment.
Do not retry v6 or tune this alternative after results. One registered12-case
source-grounded capture includes both selections and bindings; require12/12 and
complete24 accounting before full68. Any failure remains failure. This is a
separate, finite treatment, not proof that smaller generation is more accurate.

## V8: explicit relation vocabulary and finite structured generation

V7 actual errors: three explicit immediately-follows questions select skipping
next_*; one selector emits an array. Correct values cannot qualify wrong queries.
Replace only the live experimental vocabulary: adjacent_X is encoded as
immediate_following_X; next_X as first_later_X_allow_skipping. Other operations
retain their names. This is generic syntax translation, never question parsing,
expected-operator injection or post-result correction. The binder/executor and
unchanged strict canonical-query oracle continue to use existing operator names.

The selector's response_format is a JSON-schema enum of all58 valid objects:
19 structural operations times3 traversals, plus direct/null. Every choice is
available for every question, source-free, without gold. Native generation masks
logits to the token-prefix trie of all canonical JSON choices and permits EOS
only at complete choices. Reject unsupported schemas before dispatch; preserve
actual generated bytes and usage. No repair/unwrapping, forced correct branch,
retry or fabricated finish_reason. External adapters may implement the same
standard response_format; deterministic tests require no MLX/model/provider.
Both phases stay256 nonreasoning, shared60s/case, zero retries. Freeze vocabulary,
full schema, worker and scorer identities. Archived v5-v7 retain their own code.

Prove through existing execute/classify/capture/replay/worker seams: adjacency
never skips an intervening link/text/group; explicit skipping remains available;
malformed output still fails the unchanged parser; every finite output path has
valid exact schema, branches stay distinct, EOS before completion is impossible,
invalid prefixes fail and old archives replay identically. One separately
registered12-case native pilot uses unchanged old truth/no-loss gates. No full68
or full7 without actual complete acceptance; independent benefit remains gated.


### Follow-up diagnosis: source representation and qualified ordering

The unchanged full68 run exposes a boundary error: source-free semantic members
cannot determine whether a list uses direct action children or listitem wrappers.
Resolve only that representation from every matching observed source scope;
retain the selected operator, target role and semantic traversal. Direct lists
use children; wrapped lists use list_items. Mixed/incomplete representations must
not be resolved by choosing the convenient occurrence or skipping an opaque node.
Keep literal children and recursive descendants unchanged. This mapping must use
neither the question, task identity, expected answer nor intent oracle.

Qualified "among X" defines the comparison universe; immediate within that
explicit universe means first later matching X. Without a restricted universe,
immediate means the physically adjacent member. State this precedence generically
and preserve counterfactuals in both directions. Do not repair observed choices.
Direct answer binding should return the minimal requested value, including units,
without copying the subject/predicate or an explanatory sentence. Keep the exact
value grader unchanged; do not extract a correct substring in the evaluator.

These are proposed follow-up interventions, not qualified outcomes. Finish and
retain the active full68 run before changing its pinned runtime. New captures
require distinct registration with unchanged truth/budgets and no-loss gates.


### V9 explicit traversal vocabulary (29-Nov)

The fixed19 source-layout follow-up remains FAIL18/19: range-count chooses
recursive descendants although unqualified membership was requested. Correct2
cannot qualify the wrong query. Define a distinct source-free wire vocabulary:
default_shallow_members → members; literal_direct_children → children;
explicit_recursive_depth_first → descendants. This changes names/instructions,
not available meanings,canonical query semantics or the strict oracle. All58
choices remain available for every question. No deterministic question classifier,
post-result default substitution or old-vocabulary alias. Archived v5-v8 replay
from their own modules; live variant9 has explicit registration/schema identity.
Both phases256 nonreasoning,shared60s,0retries; same fixed19 tasks/model/truth.
Public parser/execution tests preserve canonical query expectations,including
wrong-recursion with coincidentally right value. One separate registered pilot;
no repeated capture/repair after failure. Full68 and later stages remain gated.


### Prospective full7 original-task completion boundary (29-Nov)

An independent source-only review verified30items/9quotes/7authored query results
without participant outputs. Preserve old exact-span delivery5/7 and alternative
source sufficiency7/7 separately. Seven questions concern3related states. Require
all relevant directory occurrences in participant source binding,without changing
the earlier judgment that either excerpt independently suffices for the answer.

A full7 registration must freeze raw operator/traversal alternatives as well as
canonical query/evidence truth: all7 request default_shallow_members,even when a
literal-child selection would resolve to the same source-level children. Use only
source-reviewed region aliases identifying identical parents with unchanged bounds,
not answer-equality equivalence. Record proof references and alternatives before
any new capture; never tune them from participant output.

The structural query participant's JSON/semicolon/numeric output does not satisfy
original boxed/comma-list/English-number instructions. Observe a separate generic
presentation phase from the actual question plus executed answer/sources,without
accepted_answers/expected query/gold in its input. It must not change the selected
query or rescue an incorrect query with a guessed correct final answer. Final grade
is conjunction of existing strict query/value/proof grade,raw semantic selection,
actual bound renderer response identity,exact boxed value and question-requested
presentation. Keep legacy count values9/nine; English presentation requires word.
Unknown never qualifies as a false-premise refusal. Count every scheduled phase,
including failures/unstarted entries,inside the same finite case/outer deadline.
This separate original-task workflow needs public controlled capture/replay/deadline
and formatting regressions before native full7; no automatic promotion from68alone.

## 2026-11-29: factorized semantic selection (v10, unqualified)

V9's four retained full68 failures originate in the source-free selector: compound
`first_later_button_allow_skipping` was selected for explicitly immediate button
questions. Correct returned values do not establish correct semantics. V9 remains
rejected64/68; neither its gold nor its outputs are changed.

V10 replaces the compound wire operator with four independent declared fields:
`skipping` (`forbidden`, `required`, `not_applicable`), `operation`, `target` and
`traversal`. A forbidden successor maps exactly to canonical `adjacent_*`; required
maps exactly to `next_*`. The target role never authorizes filtering the order.
Among-role questions explicitly authorize skipping; otherwise immediate successor
checks exactly one member. The finite schema retains all58 existing semantic
choices, bijectively, regardless of question or sources. The adapter translates
declared fields only; it never parses the question, chooses a correct branch,
repairs generated bytes, or consults truth. Old compound payloads are rejected.
Canonical navigation, binder, source/proof checks and strict acceptance are unchanged.

Validation boundaries: public selection/execution/classification and native capture,
then unchanged archived replay. One failing public execution test precedes the
implementation. Counterfactual execution preserves different outcomes when an
intervening link separates two buttons. Controlled tests do not demonstrate actual
model selection. Preregister one23-case native pilot (prior19plus all4 v9 regressions),
then, only after actual23/23 and complete46-request accounting, one unchanged full68
qualification with original49no-loss and both ordered controls. Same local model,
256-token nonreasoning phases, shared60s per case, zero retries and finite outer
watchdogs. No repeated draws until green. Exposed development results support only
qualification, not independent memory benefit, latency causality or C2 activation.

### V10 terminal and v11 operation-first boundary

Actual v10 pilot is rejected20/23: all4 immediate-button regressions pass, but
range-role selects node instead of control; nested same-level link and recursive
button questions select direct, then binders disagree.46/46 requests succeeded;
these are semantic failures, not infrastructure omissions. Full68 was not run.
Retain this failure and both zero-call infrastructure/dispatch failures separately.

V11 serializes independent choices top-down as operation,target,skipping,traversal.
The model-facing target `control` maps to existing canonical `interactive` and is
explicitly defined for actions; it does not inherit the anchor role. This separates
the navigation/prose decision before deciding role filtering. The58 choices and
canonical executor remain identical. These two wire/instruction changes constitute
one new participant: no claim isolates their individual causal effect. A public
control-target execution test is RED before implementation and GREEN after. The
same23-case pilot/gold and unchanged full68 gate apply, with zero retries. The
JSON grammar constrains syntax only and never supplies the desired operation.
This is exposed development, not independent validation; failed candidates remain
in the result inventory, and no full-history or benefit claim follows from pilots.

### V11 actual qualification and observed original-task presentation

V11 passed actual23/23 pilot then unchanged full68 strict/value/source/proof68/68,
original49 no-loss,ordered2/2,136successcalls,0faults/missing/retries,worker reaped.
Both normal and optimized frozen replay agree; independent source/hash/accounting
review confirms the result. This is exposed development qualification,not an
independent memory benefit or causal latency result. V9 and V10 failures remain.

`presented_reader` now performs actual third-phase presentation after the same v11
core under one shared60s deadline. Its prompt receives only the original question
and actual executed answer/result,never aliases/query gold/proof oracle. Seven
presentation calls use distinct presentation-v1 case identities and their own
reader-role journal,alongside fourteen unchanged source-phase calls. Persist an
actual dispatch request hash and bind the final text/finish/request identity to
its own terminal record. A missing/changed/foreign/truncated reply fails. Core
query/value/source/proof/raw-semantic acceptance remains conjunctive: formatting
cannot rescue a wrong query,UNKNOWN cannot become proven absence,and numeric9
cannot satisfy an English-number presentation. Lists preserve order/multiplicity
and comma syntax; one literal final box is mandatory.

One full7 native capture is frozen only after complete full68 admission and scoped
review. Keep unchanged7questions/value aliases and prospective reviewed query/proof
alternatives. Original exact registered-span delivery5/7 and alternative sufficiency
7/7 remain separately reported. Three related source states are not7independent
histories. Every21 scheduled call and failed/missing outcome stays in denominators;
zero retries,shared60s percase,verified600s outer watchdog/owned worker cleanup.
An intentional idle-worker termination is distinct from coordinator failure; replay
must verify the exact registered outer deadline. No C1/C2 activation follows alone.


## Full7 terminal boundary —29-Nov2026

The operation-first selector is qualified on the exposed68 controls, with all49 previous successes retained and four immediate-successor regressions fixed. Original-task observed presentation is separately rejected1/7, despite semantic selection7/7. Evidence: `evals/longmemeval_v2/results/2026-11-29-full-history-presented-v1/README.md`. Do not conflate this with a selector regression or independent memory benefit.

Next repair sequence: (1) bind-only output contract driven by the actually observed selector, never oracle selection; reject incompatible branches; (2) source-derived anonymous/local region identities with explicit closure and preserved repeated-source coverage; (3) public RED/GREEN controls for direct-answer bypass, wrong parent, clipped parent versus closed local run, and incomplete repeated proof; (4) preregister a distinct participant and require unchanged full68 strict/no-loss acceptance before one full7 capture; (5) fresh autonomous workflow qualification before C2. Failed captures and unchanged gold remain archived. Extraction, deployed comparison and old-data upgrade debts remain separate and open.


## Source-binding-only v12 candidate —29-Nov2026

Keep the qualified question-only selector unchanged. The source binder emits only `{binding:{scope,anchor}}` for structural requests; it cannot supply an operation, traversal, direct answer or evidence subset. The executor injects the actually observed selector and derives provenance from every matching source occurrence, including unknown/conflicting ones. Direct prose retains explicit citations. Apply the existing8item/8000scalar reference budget after matching; excess relevant evidence fails, never truncates. Retain the raw binder bytes in execution/replay identity.

A source-only region inventory describes each observed container, all visible members, parent closure, and immediate interactive runs terminated by an observed noninteractive child. It reads neither question nor oracle. Inventory is descriptive, not a closure override: local scopes remain model-selected and the unchanged navigator checks bounds/opacity/clipping. Never use a local interval to answer a whole-container question.

Require public RED/GREEN source-binding, repeated/conflicting-provenance and clipped/local-region controls; reviewed code and portable regression pass before freezing. One registered23case pilot must PASS before unchanged full68 strict/no-loss qualification. Only a qualified participant may attempt the separately registered original-task full7. Every failure, missing call and rejected participant remains retained; no repeated failed registration until green and no independent-benefit claim.


### V12 terminal and v13 reference contract

V12 pilot is rejected14/23 (values15/23, source/proof19/23); all46 calls succeeded with no request faults/missing/retries, outer181.175s. Four fenced replies fail strict parsing and five other cases bind the desired result instead of the question reference, or replace a missing literal with a clipped source prefix. No full68/full7 activation. Frozen evidence: `evals/longmemeval_v2/results/2026-11-29-source-binding-only-pilot/README.md`.

V13 is a distinct unqualified candidate that restores the omitted reference-field semantics: successor anchor is X in whichYfollowsX, between endpoints come from the question, enumerate/count anchor is null; preserve missing reference literals. RawJSON framing is explicit at both ends of the prompt. Selector, executor, region inventory, budgets and gold remain unchanged from v12. A right value produced from a wrong reference still fails strict intent. Require the same23pilot before any full68 and original-task run. This is exposed development, never independent confirmation.


## Region association and explicit extent v14 —29-Nov2026

V13 pilot passed23/23 with46/46 calls and no faults, but was not advanced: source-only diagnosis exposed anonymous partial-scope association failures on the original histories. V14 uses exact nonempty label+role witnesses, seeded only by identified scopes and explicit query references, without transitive association. Layout inference uses the same positive identity principle across direct and wrapped list representations; unrelated lists cannot select traversal. Named scopes remain conservative. Unassociated partial observations remain diagnostic, not proven irrelevant.

The optional scope extent `leading_action_run` selects the maximal interactive run beginning at the first direct child. The executor derives the run and requires an observed noninteractive terminator or parent closure; supplied bounds cannot manufacture closure. Clipped/virtualized positive repeats remain UNKNOWN. Default explicit finite intervals retain their existing semantics. The canonical query retains extent, so acceptance cannot hide narrowing.

The source-only region-extent registration appends alternatives for exactly three explicit top-action tasks; values, proof spans, questions and old alternatives remain unchanged. This changes exact-query acceptance. Report original exact-query strict separately from extended semantic strict. Source-only feasibility is not a participant score. Full68 original gold/no-loss admission remains unchanged. Current portable checks458tests/11skipped/0failure; optimized focused78/78. Native v14 is not qualified until actual registered runs pass.


## Observed region handles v15 —29-Nov2026

V14 full68 qualified68/68 without losses, but original7 failed4/7 under both original and extended truth; all21calls succeeded,source7/7,proof5/7. Actual replies omit the leading extent and select whole-main/finite scopes. Retain this rejected capture, not a successful semantic repair.

V15 keeps the question-only4field/58choice selector unchanged. Structural binder emits exactly binding{region_id,anchor}; reconstructed scope/operator/traversal/evidence-subset fields are rejected. The source-only catalog assigns canonical-scope hashes to explicit whole-container and leading-run choices and groups identical scope observations. A handle selects scope meaning, never an individual source: execution resolves it from the actual delivered row, then uses the unchanged all-matching navigator and citation derivation. The raw region-handle reply is retained and replayed directly; no post-hoc reply rewriting or oracle access. Canonical queries retain explicit extent, preserving original-vs-extended strict grading.

Catalog includes all observed nonempty parent nodes and observed empty recognized container roles (list,toolbar,navigation,main,group,region,menu,listbox,tablist,tree,table,grid,treegrid,dialog,form,radiogroup,RootWebArea). It does not enumerate arbitrary empty leaves as containers. Closed empty named containers can count0; clipped empty containers remain UNKNOWN. Parent-role allowlists must not omit observed nonempty menu/tree/custom containers. Finite source-navigation intervals remain independently supported, while this candidate offers whole containers and derived leading runs rather than reconstructing arbitrary scope fields.

Require public RED/GREEN for region execution, whole-vs-leading distinction, reconstructed-scope rejection, foreign handles, repeated-source coverage and empty closed/clipped containers. Review and portable regression checks precede distinct pilot23; unchanged68/no-loss qualification precedes any new original7 run. A failed candidate is not retried until green. No v15 score or independent benefit is assumed.


## Whole named containers v16 —29-Nov2026

V15 pilot is rejected16/23 (value20/23,source/proof23/23,46/46successful calls,0faults/missing/retries,outer286.548s). Five replies choose a leading subregion of a named toolbar/navigation, violating whole-container meaning; two other anchors include notation delimiters in the label. Do not advance or repeat that failed registration.

V16 catalog canonicalizes the declared profile: named containers offer only their whole scope, while anonymous parents can additionally offer source-derived leading action runs. This is source-only and question-independent, not an operation/query repair from gold. Arbitrary named local subregions remain outside this participant contract; separate finite-interval navigator capability is unchanged. A named container cannot silently be replaced by a shorter leading run. Reference instructions distinguish source-notation delimiters from literal internal quotes; execution never strips or normalizes them. The literal quoted-label control remains exact and resolves independently of the unquoted node.

Require the same23pilot/68strict-no-loss/7original-task sequence. All prior failures remain archived, oldquerystrict and extendedsemanticstrict remain separately graded. No v16 result is assumed before actual frozen calls.


V16 wire-cost refinement before freezing: v15 binder emitted1703completion tokens versus674in v14 on the same23cases (selector unchanged565tokens each); long scope hashes contribute avoidable generated bytes. V16 uses short local kind:index handles over sorted canonical scopes, deduplicating exact scope values. Sorting preserves ID meaning under source-order permutation. Handles are selectors scoped to the delivered snapshot, not authentication or provenance. Full source/request/response SHA256 checks and receipt replay remain unchanged; a reused receipt after changed source bytes fails even when local indices coincide. Public compact-wire RED/GREEN and permutation/tamper controls protect these properties. No causal speedup is claimed before measurement.


## Source ancestry v17 —29-Nov2026

V16 pilot rejected22/23 strict/value,23/23 source/proof;46/46successful requests,0faults/missing/retries,outer167.821s. Full68/full7 not activated. One binder selected an anonymous listitem containing a possible answer instead of the explicitly named enclosing list. The executor returned UNKNOWN honestly. All66 artifact hashes are retained; normal/optimized replay agree.

V17 adds root-to-parent ancestor_path for each observed region occurrence, derived only from parsed source parent links. Scope identity, exact scope deduplication, local handles, reference selection, operation selection and all-matching execution remain separate and unchanged. Ancestry describes nesting, never aliases a region to its parent. The binder must match a requested named container against the region's own scope, not an ancestor or nested answer-bearing region. No query-dependent filtering, gold access, output correction or relaxed acceptance. Two public ancestry-context regressions failed before implementation and pass afterward. Same23/68/no-loss/full7 gates apply; v17 is not qualified before actual registered captures.


## Operation-specific reference wire v18 —29-Nov2026

V17 full68 rejected67/68 strict/value/source/proof, all49 prior successes preserved,136/136successful inference calls. One execution refusal remains counted: successor with anchor:null on unresolved repeated Launch. Full7 NOT_ACTIVATED. Preserve the failed67-hash capture and exact normal/optimized replay.

V18 changes only the binder instruction contract: print the exact JSON shape for the already selected operation; successor requires one reference object, between two endpoints, count/enumerate null. Remove instructions for other operations from that request. No output repair, grammar/source filtering, semantic operation changes, or relaxed validation/gold. Public emitted-message shape RED→GREEN is a wire regression, not proof that a model obeys it. Pilot expands from23to24 by adding the newly exposed unresolved-repeat failure; require24/24 before unchanged68/no-loss and original7dual-truth qualification. Every historical failed participant remains rejected; no v18 score is assumed.


## Separate reference meaning v19 —29-Nov2026

V18 rejected13/24 strict,17/24value,24/24source/proof;48/48successful calls,0faults/missing/retries. Eleven binders selected the container itself as anchor. Do not promote the literal JSON example: syntactic shape clarity did not preserve semantic role. The failed capture is sealed66files and normal/optimized replay agrees. No full68/full7 activated.

V19 retains v17 source presentation and SELECTOR notation; only instructions relevant to the selected operation are emitted. Successor explicitly distinguishes starting node X, result Y and enclosing container, and forbids null; between requires ordered endpoints; count/enumerate alone requires null. No scope/operation changes, output repair, gold use or relaxed runtime validation. The public request-contract check protects absence of contradictory nullable-anchor guidance, not model correctness. Expanded24case development pilot then unchanged68/no-loss gate precedes one separately registered full7. No score assumed.


## Repeated reference cardinality v20 —29-Nov2026

V19 rejected23/24 strict despite24/24value/source/proof;48/48successful calls,0faults/missing/retries. Unresolved-repeat binds the enclosing container, and UNKNOWN coincides with the correct answer. Preserve this semantic failure; answer-only scoring must not rescue it. No full68/full7 activated.

V20 successor guidance explicitly separates every/each ROLE X from enclosing CONTAINER Y: one selector names X/ROLE and the executor checks all occurrences; clipping never replaces the reference with region/null. This guidance is emitted only for successor. A review found its initial unconditional placement contradicted count/enumerate; corrected before freezing or inference, with a public count-request regression. Count/enumerate remain null-only and between remains ordered endpoints. No runtime/gold/operation/filter/output repairs. Same expanded24 development gate and unchanged68/no-loss/full7 sequence; no v20 score is assumed.


Terminal29-Nov: v20 passes24/24pilot,68/68unchanged qualification/no49loss, and7/7extendedsemantic/value/source/proof/presentation on the original seven histories. Original exact-query strict remains4/7, separately reported. All21full7calls successful. Cost increased to266.898s/97396tokens, concentrated in corebinder input; no latency non-regression or general memory-benefit claim. Source-only/private extent representation boundary is preserved, not hidden by an oracle or query rewrite. Full audit and remaining actions: docs/evals/SOURCE_BINDING_QUALIFICATION_2026-11-29.md.
