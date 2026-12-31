# Memory MCP 3 skills

On the agent connection, check `tools/list` for granted operations. For MCP
`2026-07-28`, check `server/discover` for `resources` and the
`io.modelcontextprotocol/skills` extension. With read access, use
`skills/list` for complete manifests or `skills/get` for a known URI.
Read only the needed files via `resources/read` on the same connection.
Check each file’s byte size and SHA-256 digest against its manifest.
Without read access the server advertises no skills.

| Task | Guide | Tool grant |
| --- | --- | --- |
| Find and verify evidence | [Recall](memory-recall/SKILL.md) and [time selection](memory-recall/references/temporal.md) | `memory:read` |
| Store observations and inspect receipts | [Capture](memory-capture/SKILL.md) | `memory:write` |
| Withdraw an authorized source or claim | [Maintenance](memory-maintenance/SKILL.md) | `memory:retract` |

Remote delivery of the capture and maintenance guides also requires
`memory:read`. A write-only client can still use its granted tool.

For clients without skill discovery, install [Memory MCP](memory-mcp/SKILL.md)
and only the applicable guides. A guide grants no permissions. Use the
[CLI guide](memory-cli/SKILL.md) for shell commands. [Apps](memory-apps/SKILL.md)
and [identity resolution](memory-identity/SKILL.md) require a separate
operator connection.

Keep 2.x deployments paired with their own guides. Refresh installed copies
and tool discovery after the switch to v3. Current guides cover optional
clues, source verification and how to distinguish an HTTP admission
refusal from a database timeout.
