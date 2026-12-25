# Memory MCP 3 skills

On the agent connection, check `tools/list` for granted operations. With
read access, use `skills/list` and `resources/read` to load the relevant
guides. Without read access the server advertises no skills.

| Task | Guide | Access |
| --- | --- | --- |
| Find and verify evidence | [Recall](memory-recall/SKILL.md) and [time selection](memory-recall/references/temporal.md) | `memory:read` |
| Store observations and inspect receipts | [Capture](memory-capture/SKILL.md) | `memory:write` |
| Withdraw an authorized source or claim | [Maintenance](memory-maintenance/SKILL.md) | `memory:retract` |

For clients without skill discovery, install [Memory MCP](memory-mcp/SKILL.md)
and only the applicable guides. A guide grants no permissions. Use the
[CLI guide](memory-cli/SKILL.md) for shell commands. [Apps](memory-apps/SKILL.md)
and [identity resolution](memory-identity/SKILL.md) require a separate
operator connection.

Keep 2.x deployments paired with their own guides. Refresh installed copies
and tool discovery after the switch to v3. Current guides cover optional
clues, source verification and how to distinguish an HTTP admission
refusal from a database timeout.
