"""Classify native Codex events without discarding the original records."""


HOST_TOOLS = frozenset({
    'read_reference', 'describe_tool', 'run',
    'mcp__memory__ingest', 'mcp__memory__extract', 'mcp__memory__resolve',
    'mcp__memory__assemble_context', 'mcp__memory__explain',
    'mcp__memory__invalidate', 'mcp__memory__open_app', 'mcp__memory__app_command',
})


def classify_events(events, *, allowed_server='eval', allowed_tools=None):
    """Return raw outside-action events and client diagnostics.

    Unknown item types and tool names are outside actions. For an item with an
    ID, retain its completion when available, otherwise its first observation.
    Items without IDs remain separate because their identity is unknown.
    """
    tools = HOST_TOOLS if allowed_tools is None else frozenset(allowed_tools)
    outside = []
    diagnostics = []
    outside_ids = {}
    for event in events:
        event_type = event.get('type')
        if event_type in {'error', 'turn.failed'}:
            diagnostics.append(event)
            continue
        if event_type in {'thread.started', 'turn.started', 'turn.completed'}:
            continue
        item = event.get('item', {})
        item_type = item.get('type') if isinstance(item, dict) else None
        if event_type in {'item.started', 'item.updated', 'item.completed'}:
            if item_type == 'error':
                diagnostics.append(event)
                continue
            if item_type in {'agent_message', 'reasoning'}:
                continue
            if (item_type == 'mcp_tool_call' and item.get('server') == allowed_server
                    and item.get('tool') in tools):
                continue
        item_id = item.get('id') if isinstance(item, dict) else None
        if isinstance(item_id, str) and item_id in outside_ids:
            if event_type == 'item.completed':
                outside[outside_ids[item_id]] = event
            continue
        if isinstance(item_id, str):
            outside_ids[item_id] = len(outside)
        outside.append(event)
    return {'outside_host_events': outside, 'client_diagnostics': diagnostics}
