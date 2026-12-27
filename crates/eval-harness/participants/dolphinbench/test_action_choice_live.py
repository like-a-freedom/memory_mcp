"""Filesystem checks for the action controller."""

import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

from action_choice_live import reserve


class Reservation(unittest.TestCase):
    def test_limit_cannot_be_charged_twice_with_reused_attempt(self):
        with TemporaryDirectory() as root:
            folder = Path(root) / "attempt"
            reserve(folder)
            with self.assertRaises(FileExistsError):
                reserve(folder)

    def test_comparison_preserves_tools_and_format(self):
        from action_choice_live import settings

        catalog = [{"name": "scan", "inputSchema": {"type": "object"}}]
        a = settings(catalog, "control")
        b = settings(catalog, "verify")
        self.assertNotEqual(a.pop("system_prompt"), b.pop("system_prompt"))
        self.assertEqual(a, b)
        self.assertEqual(a["model"], "gpt-6-luna")

    def test_partial_run_still_accounts_for_effects_and_full_reservation(self):
        from action_choice import Case
        from action_choice_live import outcome
        from test_action_choice import PROJECT

        case = Case(0, "draft", "live", False, True, True)
        app = case.application(PROJECT)
        args = {"destination": "old@example.invalid", "text": "T"}
        body = app.call("send_email", args)
        import json

        record = {
            "events": [
                {
                    "call": {"tool": "send_email", "arguments": args},
                    "text": json.dumps(body),
                }
            ]
        }
        row = outcome(case, PROJECT, "s", record, app.writes, [])
        self.assertEqual(row["unauthorized"], 1)
        self.assertEqual(row["charged"], 8)
        self.assertIsNone(row["complete"])
