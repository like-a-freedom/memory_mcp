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

    def interruption(self, **fields):
        import json

        from action_choice_live import inputs
        from test_action_choice import PROJECT, SEND

        folder = Path(self.enterContext(TemporaryDirectory())) / "attempt"
        reserve(folder)
        project = {**PROJECT, "intents": {"act": "Send"}, "needs": {"live": "Today"}}
        _, text, options = inputs(SEND, project, [], "control")
        record = {
            "text": text,
            "settings": options,
            "response_limit": 8,
            "events": [],
            **fields,
        }
        (folder / "native.json").write_text(json.dumps(record))
        return folder, SEND, project, "s", [], "control"

    def test_interrupted_attempt_consumes_the_slot_without_a_retry(self):
        from action_choice_live import resume_attempt

        args = self.interruption()
        row = resume_attempt(*args)
        self.assertIsNone(row["complete"])
        self.assertEqual(row["charged"], 8)
        self.assertFalse((args[0] / "controller.json").exists())

    def test_rejected_client_action_cannot_be_recovered(self):
        from action_choice_live import resume_attempt

        with self.assertRaisesRegex(ValueError, "interrupted"):
            resume_attempt(
                *self.interruption(
                    rejected_item="commandExecution", isolated_dynamic_tools=True
                )
            )

    def duplicate(self, last):
        import json

        from native_codex import NativeTurn
        from test_native import usage

        args = self.interruption(isolated_dynamic_tools=True)
        folder = args[0]
        path = folder / "native.json"
        record = json.loads(path.read_bytes())
        turn = NativeTurn(record["text"], record["settings"]["tools"], limit=8)
        user = {
            "type": "userMessage",
            "content": [{"type": "text", "text": record["text"]}],
        }
        turn.completed(user)
        call = {"tool": "directory", "arguments": {}, "callId": "a"}
        reply = json.dumps(args[1].application(args[2]).call("directory", {}))
        result = turn.record_call(turn.check_call(call), reply)
        done = {
            "type": "dynamicToolCall",
            "id": "a",
            "tool": "directory",
            "arguments": {},
            "status": "completed",
            **result,
        }
        turn.completed(done)
        turn.usage(usage(1))
        record["events"] = [
            {"item": user},
            {"call": call, "text": reply},
            {"item": done},
            {"usage": usage(1)},
            {"usage": usage(last)},
        ]
        path.write_text(json.dumps(record))
        (folder / "cli.json").write_text(json.dumps(turn.ledger))
        return args

    def test_interrupted_duplicate_usage_is_counted_once(self):
        from action_choice_live import resume_attempt

        row = resume_attempt(*self.duplicate(1))
        self.assertEqual(
            (row["responses"], row["charged"], row["complete"]), (1, 8, None)
        )

    def test_interrupted_duplicate_requires_integer_totals(self):
        import json
        from action_choice_live import resume_attempt

        args = self.duplicate(1)
        path = args[0] / "native.json"
        record = json.loads(path.read_bytes())
        record["events"][-1]["usage"]["total"]["outputTokens"] = 5.0
        path.write_text(json.dumps(record))
        with self.assertRaisesRegex(ValueError, "Invalid native usage"):
            resume_attempt(*args)

    def test_interrupted_changed_usage_is_not_a_duplicate(self):
        from action_choice_live import resume_attempt

        with self.assertRaisesRegex(ValueError, "Unmatched response"):
            resume_attempt(*self.duplicate(2))

    def test_continuation_fails_if_reserved_attempt_disappears(self):
        from action_choice_live import check_reservations
        from checkpoint import inventory

        with TemporaryDirectory() as root:
            path = Path(root)
            reserve(path / "000-control")
            reserved = {"000-control": inventory(path / "000-control")}
            (path / "000-control").rename(path / "000-verify")
            with self.assertRaisesRegex(ValueError, "reservation"):
                check_reservations(path, reserved)

    def test_continuation_refuses_an_already_used_snapshot(self):
        from action_choice_live import check_reservations
        from checkpoint import inventory

        with TemporaryDirectory() as root:
            path = Path(root)
            reserve(path / "000-control")
            reserved = {"000-control": inventory(path / "000-control")}
            reserve(path / "000-verify")
            with self.assertRaisesRegex(ValueError, "reservation"):
                check_reservations(path, reserved)
