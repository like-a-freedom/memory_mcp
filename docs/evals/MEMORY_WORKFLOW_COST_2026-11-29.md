# Compact explain and autonomous completion — 29 November 2026

## Scope and design

This is a prospective development qualification of the shipped MCP/CLI skills and a registered completion transport. It is not an independent memory-benefit study. The preceding 12-condition capture is preserved as rejected and confounded by concurrent compilation. No causal latency comparison to that capture is justified.

The public explain API already accepts source episode IDs or minimal `{source_episode, fact_id}` selections. The previous skill instructions encouraged forwarding complete context objects, regenerating content, provenance and ranking fields. Both shipped skills now request IDs only, explicit quotes only when quote verification is requested, and concise completion after the requested evidence is obtained. Source-only inspection remains distinct from canonical fact verification. Historical reads must still report the actual snapshot and material limitations.

Buffered local HTTP inference could continue generating after a timed-out client disconnected; the retained old runtime records a broken pipe after generation. A registered `streamed/v1` OpenAI-compatible transport closes the response on cancellation. It accepts only a complete terminal choice and preserves actual usage; incomplete streams do not become final answers. This is an adapter property, not proof that arbitrary backends cancel GPU work promptly. The archived buffered mode remains available for historical reproduction.

## Model-free verification

- 16 public memory-source regressions pass, including exact source/fact preservation with minimal selections, source-only status, and rejection of a false supplied quote.
- Eval harness: 999 passed, 28 ignored, zero failures. Required workspace clippy and fmt pass; product binary built before scored inference.
- Portable workflow/grader/stream controls: 89 passed, zero failures. Streaming RED→GREEN covers complete reply, missing terminal, cancellation/close, unregistered transport and frozen registration.
- Both shipped skills pass the installed skill-creator validator that supports their existing `compatibility` frontmatter. The bundled system validator rejects that frontmatter; it is not reported as passing.
- Fresh fixture feasibility: 6/6 public preparations and manually requested source reads bind all registered required sources. This is not autonomous task success. A CLI setup defect (`--alias` rather than public `--aliases`) was found before model capture, corrected, and both registrations frozen again. Original unexecuted registrations remain as preflight records.

## Prospective native capture

Artifacts: `evals/paired/compact-explain-workflow-2026-11-29/`. Two frozen blocks, each previous/current skills × MCP/CLI × three task families. The regression block retains the unchanged v3 cases. The new block adds alias-linked multiple episodes, numeric false-premise correction, and an explicit temporal boundary; fixture contents are inaccessible to the participant. Model-selected queries, actual public reads and every required source are evaluated. Valid refinements and batched explain are accepted in the new versioned source grader.

Native Apple Silicon only, offline cached MLX model, owned loopback runtime, no LM Studio service, no remote inference and no project builds during scored inference. Compiler snapshots are taken at block boundaries and once per second while a block is active; events between samples remain outside this attestation. Limits remain 20 seconds/call, 60 seconds/case, 9 turns, 384 tokens, temperature zero and no retries. Every scheduled failure/missing observation stays in the denominator. Each block requires current 6/6 grounded final answers with no matched previous pass lost. Operation correctness alone is insufficient.

On the six manually retrieved fixture reads, serializing minimal selections reduces explain input from 1138→240, 984→100 and 637→100 UTF-8 bytes per binding (78.9%, 89.8%, 84.3%). These are actual selection sizes, not generated token counts or a latency improvement. Exact receipts are retained in `selection-size.json`.

The first execution admission stopped before any scored calls because an unrelated `cargo test --workspace --lib --bins --tests --locked` was active in `/private/tmp/memory_mcp-reembed-release-20261128`. The owned runtime was terminated and all startup/admission receipts retained under `admission-blocked/`; no external process was stopped.

**Current status: WAITING_FOR_QUIET_EXECUTION.** After the initial zero-call admission stop, a first scored execution started in a quiet window. New external cargo activity appeared at monitor sample 384 (403.83 seconds into the regression block). The coordinator stopped the capture and owned runtime; the process-group watchdog confirms cleanup. This execution is INVALID_EXTERNAL_BUILD_INTERFERENCE: 9 complete trial records, 15 conditions without a complete record out of scheduled 24, 45 inference-attempt records, no fresh block. It is not used for candidate acceptance or latency claims. See `interrupted-execution.json` and the exact interference receipt.

A complete replacement is registered under `qualified-run/` with byte-identical frozen plans, unchanged candidate/model/budgets/criteria and no best-answer selection. It waits for 180 seconds without external compiler activity; one-second monitoring remains active during both blocks. The external task was identified as repeated cargo tests in `kaspersky-osmp-mcp`; the user explicitly requested waiting for it to finish. No foreign process was stopped. The portable workflow suite was rerun: 89 passed, zero failures. Earlier 42/42 integrity verification is a pre-capture snapshot, not a seal of these newer execution artifacts.

Primary source review of an interrupted-attempt answer already demonstrates why automatic operations cannot replace final grading: a returned canonical fact was described by the previous skill as episode fallback. This is a diagnostic observation from an invalid execution, not a qualified comparison.

Next exact steps: obtain a quiet local window, run the registered two-block coordinator once, retain every scheduled observation, review each final answer against raw source/value/status/time receipts, then calculate costs from actual usage using `measure.py`. If a gate fails, localize the failure before another candidate; never repeat unchanged code to select a pass.

## Remaining goal boundaries

D2 still needs attested comparable deployment windows and the persisted identity inventory. Synthetic fixtures cannot supply those data. Independent benefit/C2 remains NO_GO until autonomous qualification and an independently reviewed study are admitted. Passing development scenarios would not close either gate.
