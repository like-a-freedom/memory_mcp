---
name: memory-apps
description: Open and operate Memory MCP app sessions when an interactive workflow is needed.
---

# Memory apps

Use a session only when a canonical memory tool does not fit the task. Call `open_app` and follow its returned resource URI, fallback, and guidance. The HTML resource is a snapshot, not an interactive MCP Apps UI. Use `app_command` for supported actions and reread the resource when indicated. Sessions require the server's `mcp-apps` feature; follow the live tool schemas for app-specific arguments.

If the session limit is reached, close an unneeded session before opening another.
