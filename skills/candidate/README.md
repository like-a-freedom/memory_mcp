# Candidate guidance

This directory targets the isolated candidate in [ADR-0087](../../docs/adr/0087-minimal-agent-memory-interface.md). Keep the control artifact paired with its existing top-level skill directories. Do not install both sets under the same names.

For an MCP connection prefer the embedded manifests and resources. The binary embeds memory-recall and its temporal reference, memory-capture and memory-maintenance. Reading them needs read authority and each skill requires its corresponding tool. No separate prompt installation is required.

For clients without skill discovery, install only the relevant directories. Use memory-mcp for the general agent, memory-cli for shell use, and memory-apps and memory-identity for operators. A manual installation never grants access.

For a catalog-only comparison keep instructions and budgets identical. Measure installed guidance separately.
