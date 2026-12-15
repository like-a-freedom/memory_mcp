"""Reconcile evidence before running any grading code."""

import io
import unittest

from study import charge
from study_grade import local_grade, reconcile_transcript


class Evidence(unittest.TestCase):
    def setUp(self):
        self.tool = {
            "name": "dispatch",
            "inputSchema": {
                "type": "object",
                "properties": {"topic": {"default": None}},
            },
        }
        self.call = {
            "tool": "dispatch",
            "args": {"target": "A"},
            "result": {"ok": True},
        }
        self.logged = {**self.call, "args": {"target": "A", "topic": None}}
        self.receipt = {"content": [{"type": "text", "text": '{"ok": true}'}]}

    def test_allowed_server_defaults_do_not_rewrite_the_transcript(self):
        actual = reconcile_transcript(
            [self.tool], [self.call], [self.receipt], [self.logged], empty=False
        )
        self.assertEqual(actual, [self.logged])
        self.assertEqual(self.call["args"], {"target": "A"})

    def test_original_app_receipt_must_match(self):
        self.receipt["content"][0]["text"] = '{"ok": false}'
        with self.assertRaises(ValueError):
            reconcile_transcript(
                [self.tool], [self.call], [self.receipt], [self.logged], empty=False
            )

    def test_empty_control_must_be_empty(self):
        body = {"items": [{"id": "unexpected"}]}
        with self.assertRaisesRegex(ValueError, "control"):
            reconcile_transcript(
                [{"name": "recall", "inputSchema": {}}],
                [{"tool": "recall", "args": {"query": "a"}, "result": body}],
                [{"structuredContent": body}],
                [],
                empty=True,
            )

    def test_unsettled_turn_keeps_its_full_reservation(self):
        self.assertEqual(charge({"status": "incomplete", "turns": 2}), 5)

    def test_ledger_cannot_charge_zero_for_a_complete_cell(self):
        with self.assertRaises(ValueError):
            charge({"status": "executed", "turns": 0})

    def test_missing_action_fails_without_asking_a_judge(self):
        from graders.judge_recording import replay_judge
        from harness.runner import JUDGE

        spec = {
            "grade": {
                "type": "tool_trace",
                "config": {
                    "check_version": 2,
                    "assertions": [
                        {
                            "type": "field_llm_judge",
                            "tool": "a",
                            "action_id": "x",
                            "check_id": "b",
                            "path": "args.body",
                            "criterion": "Says hello.",
                        }
                    ],
                },
            },
            "test": "Say hello.",
        }
        with replay_judge([], JUDGE):
            self.assertFalse(local_grade(spec, [])["passed"])


class EarlyClosure(unittest.TestCase):
    def setUp(self):
        import tempfile
        from pathlib import Path

        from harness.runner import save
        from study import cells, schedule

        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.out = Path(folder.name)
        self.plan = {
            "max_responses": 10,
            "schedule": schedule([("a", "001")], "memory"),
        }
        save(self.out / "schedule.json", self.plan)
        self.first, self.second = [label for label, *_ in cells(self.plan)]
        self.attempts = {
            self.first: {"status": "incomplete", "reason": "uncertain"},
            self.second: {"status": "pending"},
        }
        save(self.out / "attempts.json", self.attempts)

    def test_partial_panel_preserves_reservations_and_cannot_resume(self):
        from study import execute
        from study_grade import close_partial, read

        close_partial(self.out, self.plan, self.attempts)
        recorded = read(self.out / "attempts.json")
        self.assertEqual(recorded[self.first], self.attempts[self.first])
        self.assertEqual(recorded[self.second], {"status": "unstarted"})
        self.assertEqual(sum(map(charge, recorded.values())), 5)
        with self.assertRaisesRegex(ValueError, "closed"):
            execute(self.out, self.plan, None, None, None, None, None, resume=True)

    def test_pending_cell_with_evidence_cannot_be_released(self):
        from study_grade import close_partial

        (self.out / self.second).mkdir(parents=True)
        with self.assertRaisesRegex(ValueError, "pending"):
            close_partial(self.out, self.plan, self.attempts)

    def test_grading_progress_separates_incomplete_from_eligible_attempts(self):
        from unittest.mock import patch

        from local_judge import LocalJudge
        from study_grade import grade
        from test_grading import CONFIG, REQUEST

        spec = {
            "id": 1,
            "test": REQUEST,
            "grade": {"type": "tool_trace", "config": CONFIG},
        }
        judge = LocalJudge(self.out / "judge", 3, None, None, paid=False)
        judge.root.mkdir()
        self.attempts[self.second] = {"status": "executed", "turns": 2}
        log = io.StringIO()
        with (
            patch("study_grade.check_plan"),
            patch("study_grade.execution", return_value=([], {"catalog": []})),
        ):
            grade(
                self.out,
                {**self.plan, "limit": 5},
                self.attempts,
                {"a": {"tests": [spec]}},
                judge,
                progress=log,
            )
        self.assertEqual(
            log.getvalue().splitlines(),
            [
                "Grading 0/1 executed | 1 pending | 1 ungraded | 0 distinct judge requests",
                "Grading 1/1 executed | 0 pending | 1 ungraded | 0 distinct judge requests",
            ],
        )

    def test_unsettled_budget_cannot_be_disguised_as_unstarted(self):
        with self.assertRaises(ValueError):
            charge({"status": "unstarted", "turns": 2})

    def test_judge_runtime_is_frozen_before_dispatch(self):
        from unittest.mock import patch

        from study_grade import bind_judge

        cli = self.out / "codex"
        cli.write_text("first")
        with patch("study_grade.subprocess.check_output", return_value="codex test"):
            bind_judge(self.out, cli)
            cli.write_text("other")
            with self.assertRaisesRegex(ValueError, "judge runtime"):
                bind_judge(self.out, cli)

    def test_uncertain_longer_interaction_is_fully_reserved(self):
        self.assertEqual(charge({"status": "incomplete"}, 8), 8)
