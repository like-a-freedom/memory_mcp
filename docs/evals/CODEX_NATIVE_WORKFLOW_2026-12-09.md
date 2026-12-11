# Codex CLI native workflow diagnostic — 9 December 2026

Codex CLI `gpt-6-luna` can operate the real Memory MCP and CLI adapters. It removes
the action-format compatibility blocker observed with the local JSON-action
reader. The full task gate still **FAILS**. This is diagnostic evidence, not
qualification under the original inference limits or proof of a skill benefit.

## Capture and outcome

The user authorized trying Codex CLI after the LM Studio checks. A private eval
MCP bridge exposes the existing bounded `SkillHost`, frozen references and actual
Memory operations. It adds no production MCP tool, dependency or inference runtime.
Codex CLI 0.174.0-alpha.17 used `gpt-6-luna`, low reasoning, an ephemeral session,
ignored user configuration, read-only sandbox and explicit approval of only the
bound eval server's tools. Each trial has a disposable store and working directory.

The completed v2 registration scheduled 24 conditions: two six-task blocks, each
with the previous and current skill. Every condition answered; none is missing.
All 24 operation grades replay. Actor requests and delivered results match the
host traces; underlying MCP calls match raw public MCP receipts. No built-in
shell, file or web call was observed. Four answers exceeded the 60-word ceiling.

The unchanged operation grader passes 14/24. Hash-bound primary manual review
of the final answers gives regression previous **4/6**, current **4/6**;
fresh previous **0/6**, current **0/6**. Both blocks require current 6/6 and no
previous pass lost. The current CLI capture loses a previous pass by changing
the supplied source type from `conversation` to `chat`. These are descriptive
matched task outcomes, not population accuracy or a causal treatment estimate.

Concrete failures include:

- Invalid MCP source-window arguments (`source_limit_scalars` without
  `source_offset`), guessed CLI flags, and missing or misbound explanations.
  Later recovery does not erase errors under the frozen operation criterion.
- Correct historical answers that omit the required explicit distinction
  between a canonical fact and episode fallback. Quote verification alone
  does not supply that classification.
- The alias task returns and explains both expected Elena Vale sources, but
  every answer refuses to attribute Oslo/Rust to Transit 82. The frozen oracle
  therefore fails. Attribution remains unresolved: the delivered context has
  no explicit Transit 82 → Elena Vale binding and reports zero grounding and
  relevance. Availability of the expected sources does not prove that the
  reader received the identity evidence needed to use them. This is a concrete
  evidence-contract investigation, not grounds to loosen the oracle or tell a
  model to trust unrelated zero-grounding text.

The first attempt is preserved separately as **INVALID**: 10 observed and 14
missing after a missing-tools condition exposed optional MCP startup readiness.
V2 requires the eval server and connection readiness. No v1 answer was pooled
into v2, and no v2 condition was retried to obtain a pass.

## Limits and cost

The coordinator enforces 60 seconds per case and nine host actions. The existing
host bounds individual CLI actions to 20 seconds and MCP actions to at most
30 seconds. All children owned by the coordinator are cleaned up. The admission
log records a 180-second build-free window; post-case samples found no compiler
activity. Those samples do not establish continuous between-sample monitoring.

Codex CLI does **not** attest the original 384-token inference ceiling,
20-second inference-call ceiling, temperature zero or zero provider retries.
Provider-internal request counts and retry behavior remain unknown. Native tool
schemas are available up front, unlike the old JSON action protocol. Results
cannot replace that frozen qualification or isolate model/skill improvements.

CLI usage totals are 5,265,105 input tokens, including 4,620,800 cached input
tokens, and 11,511 output tokens. These are aggregate CLI-reported counts across
24 cases, not a transport-level request audit or billed cost. A small model does
not by itself make this host/context configuration inexpensive.

## Delivery and next boundary

The native adapter and seven focused boundary/integration tests are implemented.
The final selected workflow/admission suite passed 94 tests; the source grader
passed 11. Required workspace clippy completed with zero warnings, Cargo format
and diff whitespace checks passed. This continuation changes no production Rust
code; earlier production changes in the dirty checkout remain outside its scope.

The compatibility question is settled positively for Codex CLI. The task gate is
settled negatively for this fixed registration. No further model search or
prompt tuning is included. The smallest next implementation investigation is
whether the public recall evidence should expose an already-known alias binding;
it needs a public regression before any production change. Production D2 and
independent-benefit C2 retain their previous unqualified/NO_GO status.

Receipts: [v2 registration and full capture](../../evals/results/codex-native-workflow-v2-2026-12-09/),
[hash-bound primary review](../../evals/results/codex-native-workflow-v2-2026-12-09/primary-review.json),
[offline receipt audit](../../evals/results/codex-native-workflow-v2-2026-12-09/receipt-audit.json),
and [separate invalid first attempt](../../evals/results/codex-native-workflow-2026-12-09/execution-exit.json).
