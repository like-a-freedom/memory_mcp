# Native tool compatibility diagnostic — 2026-12-09

User authorized native tools through LM Studio and Codex CLI with a small Luna model if needed. No production code, existing frozen registrations or original verdicts changed.

- OQ4e through LM Studio executed actual ingest and source-bound extract in a disposable native store. The final answer appended unrelated evaluator instructions: 140 words, above the existing 60-word ceiling. `oq4e-native.json` prototype `passed` measures only the action chain and episode ID; `oq4e-assessment.json` explicitly rejects full workflow success. This is diagnostic evidence, not a qualification pass.
- Codex CLI 0.174.0-alpha.17 with `gpt-6-luna`, low reasoning, executed ingest/extract and returned a correct concise answer in 18.52 seconds. Events bind exact source arguments, returned episode and extracted fact. Automated offline checks are in `codex-luna-assessment.json`.
- The first two Codex attempts were blocked by noninteractive MCP approval, not model failure. The third adds only the ingest/extract tool allowlist and explicit approval for those tools in the disposable test. No global user configuration was changed. Supported policy fields were checked against https://github.com/openai/codex/blob/main/codex-rs/core/config.schema.json .

Scope: one synthetic smoke, distinct native protocol and narrower tool catalog. Codex has a 120-second outer deadline, not the old registered 60-second case ceiling. Its usage includes substantial CLI context (168131 input tokens, 125952 cached), so a small model does not establish a cheap full eval. The original 24-condition qualification remains FAIL. A new complete registration is required before claiming that either participant qualifies.

All stores were temporary, model inference stayed in LM Studio or Codex CLI, and clients/native child processes were closed. The LM Studio model remains user-managed. Raw events, failed attempts, responses and diagnostic sources are retained here.
