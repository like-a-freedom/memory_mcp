"""Replay synthetic CLI journals without invoking a model."""

import json
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

from agent_panel import PanelCodex
from agent_trace import summarize
from codex_backend import ConflictingPreview
from test_codex import events


class Trace(unittest.TestCase):
    def setUp(self):
        tmp = TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.folder = Path(tmp.name)
        self.agent = PanelCodex(None, None, self.folder)
        self.tools = [{"name": "recall"}, {"name": "write"}]
        self.messages = [{"role": "user", "content": "Private question"}]

    def turn(self, sequence):
        with patch("codex_backend.invoke", return_value=sequence):
            return self.agent.respond(self.messages, self.tools)

    def finish(self):
        sequence = events()
        sequence[2]["item"]["text"] = json.dumps(
            {"tool": "final", "arguments_json": "{}", "answer": "Private answer"}
        )
        self.turn(sequence)

    def recall(self, body):
        message = self.turn(events())
        self.messages.extend(
            [
                message,
                {
                    "role": "tool",
                    "tool_call_id": message["tool_calls"][0]["id"],
                    "content": json.dumps(body),
                },
            ]
        )

    def test_voluntary_stop_without_lookup(self):
        self.finish()
        result = summarize(self.folder)
        self.assertEqual(result["remaining_calls"], 4)
        self.assertTrue(result["recall_available"])
        self.assertEqual(result["calls"], [])
        self.assertNotIn("Private", json.dumps(result))

    def test_repeated_page_is_not_new_evidence(self):
        page = {"items": [{"id": "a", "content": "private"}], "cursor": "secret"}
        self.recall(page)
        self.recall(page)
        self.finish()
        result = summarize(self.folder)
        self.assertEqual(result["new_ids"], [1, 0])
        self.assertEqual(result["unfollowed_pages"], 2)
        self.assertNotIn("secret", json.dumps(result))

    def test_conflicting_call_is_not_counted(self):
        self.recall({"items": []})
        sequence = events()
        sequence.insert(
            2,
            {
                "type": "item.completed",
                "item": {
                    "type": "agent_message",
                    "phase": "commentary",
                    "text": "different",
                },
            },
        )
        with self.assertRaises(ConflictingPreview):
            self.turn(sequence)
        result = summarize(self.folder)
        self.assertEqual(result["stop"], "conflicting_preview")
        self.assertEqual(result["calls"], ["recall"])
        self.assertEqual(result["empty_pages"], 1)

    def test_prompt_tampering_is_rejected(self):
        self.finish()
        (self.folder / "prompt-1.json").write_text('"edited"')
        with self.assertRaisesRegex(ValueError, "prompt"):
            summarize(self.folder)

    def test_limit_has_no_remaining_actions(self):
        from codex_backend import LIMIT

        for _ in range(LIMIT - 1):
            self.recall({"items": []})
        self.finish()
        self.assertEqual(summarize(self.folder)["remaining_calls"], 0)

    def test_result_must_match_previous_decision(self):
        self.recall({"items": []})
        self.messages[-1]["tool_call_id"] = "other"
        self.finish()
        with self.assertRaisesRegex(ValueError, "Interaction drift"):
            summarize(self.folder)

    def test_cursor_continuation_can_supply_text_without_new_ids(self):
        self.recall({"items": [{"id": "a"}], "cursor": "more"})
        sequence = events()
        decision = json.loads(sequence[2]["item"]["text"])
        decision["arguments_json"] = json.dumps({"cursor": "more"})
        sequence[2]["item"]["text"] = json.dumps(decision)
        message = self.turn(sequence)
        self.messages.extend(
            [
                message,
                {
                    "role": "tool",
                    "tool_call_id": message["tool_calls"][0]["id"],
                    "content": json.dumps({"items": [{"id": "a"}]}),
                },
            ]
        )
        self.finish()
        result = summarize(self.folder)
        self.assertEqual(result["new_ids"], [1, 0])
        self.assertEqual(result["unfollowed_pages"], 0)
