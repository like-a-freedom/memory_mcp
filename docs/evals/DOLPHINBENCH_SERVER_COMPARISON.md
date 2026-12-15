# Paired server comparison · 15 December 2026

Registered before running either arm or inspecting the new task messages.
The question is whether changing the Memory MCP server, including its
published tool guidance, helps one fixed agent complete requests. This
local development sample cannot support a leaderboard or release claim.

## Fixed design

* Start from the [closed paired study](DOLPHINBENCH_RESULTS.md). Keep
  the three frozen raw histories, pinned upstream release and original
  dated native participant. Compare the archived `bbcb3314` binary used
  in memory-4 and memory-5 with one final candidate. The baseline SHA-256
  is `c6ccc56f52de67f28b75d7eefde5e010de1b85c9168a21cf80eecd983219e9e0`.
  Freeze both executable hashes, their recall interfaces, code, prompt,
  CLI and store identities before the first turn.
* Exclude all 76 prior tasks in the cumulative memory-5 schedule. Take
  the next three per persona by the [existing hash rule](DOLPHINBENCH_LOCAL.md).
  The assigned tasks, in order, are Alex 118, Morgan 096, Riley 009,
  Alex 155, Morgan 158, Riley 174, Alex 141, Morgan 091 and Riley 010.
  Alternate the first server within each persona. Start Alex and Riley
  with baseline and Morgan with candidate. Keep every attempted task and
  never replace failures or rerun exposed cells.
* Use GPT-6 Luna at low effort through the same isolated Codex CLI for
  both arms and in separate tool-free judge sessions. Each trial starts
  with a new conversation, application workspace and read-only history
  clone. The application catalogs must agree. Only recall can differ.
  Never inject reference facts, condition names, scripted reads or
  task-specific instructions. Use the same eight-response limit and
  seven tool calls. No additional skills are loaded by the native runner.
* Stop at nine pairs or 180 additional responses including reservations
  and judging. Reserve up to 144 for the actor, charging interrupted
  cells in full. Grade with the remaining allowance. Reuse an identical
  judge request only by exact recorded digest. No external submissions.
* Primary outcome is confirmed all-check passes out of nine per arm.
  Show incomplete attempts separately. Compare discordant pairs only
  where both grades exist. Secondary diagnostics cover individual checks,
  use of memory, source visibility and actions. Count a fact once per
  task when any listed source was shown. Report complete text separately.
  Use an exact two-sided paired sign test on discordant pairs as a
  descriptive check. The sample is too small to establish equivalence.
* Keep development replays and new paired outcomes separate. Freeze the
  candidate before viewing new outcomes. Any subsequent implementation
  changes need a new independent test for an end-to-end claim.
