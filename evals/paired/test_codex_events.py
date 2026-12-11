"""Observed client failures and tool attempts retain distinct evidence."""
from copy import deepcopy
import unittest

from evals.paired.codex_events import classify_events


class CodexEventTests(unittest.TestCase):
    def test_completed_client_error_is_diagnostic_without_outside_action(self):
        event = {'type': 'item.completed', 'item': {
            'id': 'item_2', 'type': 'error',
            'message': 'Falling back from WebSockets to HTTPS transport. '
                       'stream disconnected before completion: tls handshake eof'}}

        self.assertEqual(classify_events([event]), {
            'outside_host_events': [], 'client_diagnostics': [event]})

    def test_transport_reconnect_and_turn_failure_are_diagnostics(self):
        events = [
            {'type': 'error', 'message': 'Reconnecting... 2/5 (workspace routing discovery failed)'},
            {'type': 'turn.failed', 'error': {'message': 'Connection failed'}},
        ]

        self.assertEqual(classify_events(events), {
            'outside_host_events': [], 'client_diagnostics': events})

    def test_started_foreign_call_is_an_outside_attempt(self):
        event = {'type': 'item.started', 'item': {
            'id': 'item_1', 'type': 'mcp_tool_call', 'server': 'foreign',
            'tool': 'run', 'arguments': {'command': 'read oracle'}}}

        self.assertEqual(classify_events([event])['outside_host_events'], [event])

    def test_completed_foreign_call_replaces_its_started_attempt(self):
        started = {'type': 'item.started', 'item': {
            'id': 'item_1', 'type': 'mcp_tool_call', 'server': 'foreign', 'tool': 'read'}}
        completed = {'type': 'item.completed', 'item': {
            **started['item'], 'result': {'content': []}, 'status': 'completed'}}

        self.assertEqual(classify_events([started, completed])['outside_host_events'], [completed])

    def test_repeated_completion_with_the_same_id_counts_once(self):
        event = {'type': 'item.completed', 'item': {
            'id': 'item_1', 'type': 'command_execution', 'command': 'cat oracle'}}

        self.assertEqual(classify_events([event, deepcopy(event)])['outside_host_events'], [event])

    def test_distinct_actions_without_ids_remain_observable(self):
        first = {'type': 'item.started', 'item': {'type': 'command_execution', 'command': 'first'}}
        second = {'type': 'item.started', 'item': {'type': 'command_execution', 'command': 'second'}}

        self.assertEqual(classify_events([first, second])['outside_host_events'], [first, second])

    def test_unknown_item_is_outside_even_when_only_started(self):
        event = {'type': 'item.started', 'item': {'id': 'item_1', 'type': 'future_action'}}

        self.assertEqual(classify_events([event])['outside_host_events'], [event])

    def test_unknown_eval_tool_is_an_outside_action(self):
        event = {'type': 'item.completed', 'item': {
            'id': 'item_1', 'type': 'mcp_tool_call', 'server': 'eval', 'tool': 'shell'}}

        self.assertEqual(classify_events([event])['outside_host_events'], [event])

    def test_declared_eval_call_and_client_lifecycle_are_allowed(self):
        events = [
            {'type': 'thread.started', 'thread_id': 'thread'},
            {'type': 'turn.started'},
            {'type': 'item.started', 'item': {
                'id': 'item_1', 'type': 'mcp_tool_call', 'server': 'eval',
                'tool': 'mcp__memory__explain', 'arguments': {'context_items': '[]'}}},
            {'type': 'item.completed', 'item': {
                'id': 'item_2', 'type': 'agent_message', 'text': 'Observed result'}},
            {'type': 'item.completed', 'item': {'id': 'item_3', 'type': 'reasoning', 'text': ''}},
            {'type': 'turn.completed', 'usage': {'input_tokens': 100, 'output_tokens': 10}},
        ]

        self.assertEqual(classify_events(events), {
            'outside_host_events': [], 'client_diagnostics': []})

    def test_live_catalog_can_limit_the_allowed_host_surface(self):
        event = {'type': 'item.completed', 'item': {
            'id': 'item_1', 'type': 'mcp_tool_call', 'server': 'eval', 'tool': 'run'}}

        self.assertEqual(classify_events([event], allowed_tools={'read_reference'})[
            'outside_host_events'], [event])

    def test_classification_preserves_raw_event_fields(self):
        event = {'type': 'item.completed', 'item': {
            'id': 'item_1', 'type': 'mcp_tool_call', 'server': 'foreign',
            'tool': 'run', 'arguments': {'argv': ['command']}, 'result': {'value': 'raw'}}}
        original = deepcopy(event)

        classified = classify_events([event])

        self.assertEqual(event, original)
        self.assertIs(classified['outside_host_events'][0], event)


if __name__ == '__main__':
    unittest.main()
