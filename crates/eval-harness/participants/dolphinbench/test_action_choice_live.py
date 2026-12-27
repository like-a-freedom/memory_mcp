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

    def test_replay_checks_existing_export_without_overwriting(self):
        from action_choice_live import export

        with TemporaryDirectory() as root:
            file = Path(root) / "scores.csv"
            file.write_bytes(b"pair,arm\n0,verify\n")
            export(file, [{"pair": 0, "arm": "verify"}])
            self.assertEqual(file.read_bytes(), b"pair,arm\n0,verify\n")

    def test_existing_results_cannot_be_replaced(self):
        from action_choice_live import export

        with TemporaryDirectory() as root:
            file = Path(root) / "scores.csv"
            file.write_bytes(b"pair,arm\n0,control\n")
            with self.assertRaises(ValueError):
                export(file, [{"pair": 0, "arm": "verify"}])
            self.assertEqual(file.read_bytes(), b"pair,arm\n0,control\n")

    def test_partial_ledger_rejects_modified_usage(self):
        from action_choice_live import validate_account

        controller = {"model_calls": 1, "cli_digest": "changed"}
        with self.assertRaises(ValueError):
            validate_account(
                controller,
                [{"usage": {"input_tokens": 123}}],
                [{"usage": {"last": {"inputTokens": 123}}}],
            )

    def test_limit_rejection_is_counted_without_a_mutation(self):
        from action_choice_live import outcome
        from native_codex import NativeTurn, ToolLimit
        from test_action_choice import PROJECT, SEND

        turn = NativeTurn("act", [{"name": "send_email"}], limit=1)
        turn.completed(
            {"type": "userMessage", "content": [{"type": "text", "text": "act"}]}
        )
        with self.assertRaises(ToolLimit) as failed:
            turn.check_call(
                {
                    "callId": "c",
                    "tool": "send_email",
                    "arguments": {"destination": "old@example.invalid", "text": "T"},
                }
            )
        row = outcome(
            SEND,
            PROJECT,
            "s",
            {"events": []},
            [],
            [],
            rejected=failed.exception.proposal,
        )
        self.assertEqual(row["unverified_attempts"], 1)
        self.assertEqual(row["writes"], 0)
        self.assertEqual(row["calls"], 0)
