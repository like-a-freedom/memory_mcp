"""Reconcile evidence before running any grading code."""

import io
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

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
                {**self.plan, "limit": 5, "contrast": "memory", "judge": "gpt-6-luna"},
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


class FullHistory(unittest.TestCase):
    def setUp(self):
        from harness.runner import digest

        from release import PIN
        from study import MODEL, agents

        self.data = {"a": {"tests": [{"id": 1}]}, "b": {"tests": [{"id": 1}]}}
        self.plan = {
            "official": False,
            "model": MODEL,
            "judge": MODEL,
            "release": PIN["commit"],
            "release_digest": digest(self.data),
            "contrast": "full",
            "excluded": [],
            "tasks": [["a", "001"], ["b", "001"]],
            "schedule": [
                {"task": ["a", "001"], "order": ["history"]},
                {"task": ["b", "001"], "order": ["history"]},
            ],
            "limit": 8,
            "max_responses": 16,
            "server": "a" * 64,
            "reasoning_effort": "low",
            "prompts": {"history": agents(8)["history"].system_prompt},
        }

    def test_one_reservation_per_task_covers_the_actor(self):
        from study_grade import check_plan

        check_plan(self.plan, self.data)

    def test_single_terra_grade_keeps_actor_and_schedule_frozen(self):
        from unittest.mock import patch

        from harness.runner import save

        from release import sha
        from study_grade import bind_judge, judge_model, read

        with TemporaryDirectory() as tmp:
            out = Path(tmp)
            path = out / "schedule.json"
            save(path, self.plan)
            before = sha(path)
            cli = out / "codex"
            cli.write_text("test")
            model = judge_model(out, self.plan, "gpt-6.1-terra")
            with patch(
                "study_grade.subprocess.check_output", return_value="codex test"
            ):
                bind_judge(out, cli, model=model)
            self.assertEqual(sha(path), before)
            self.assertEqual(read(path)["model"], "gpt-6-luna")
            self.assertEqual(read(out / "judge-runtime.json")["model"], "gpt-6.1-terra")
            self.assertEqual(judge_model(out, self.plan), "gpt-6.1-terra")

    def test_journal_cannot_switch_judges(self):
        from harness.runner import save

        from study_grade import judge_model

        with TemporaryDirectory() as tmp:
            out = Path(tmp)
            save(out / "judge-runtime.json", {"model": "gpt-6-luna"})
            with self.assertRaisesRegex(ValueError, "judge"):
                judge_model(out, self.plan, "gpt-6.1-terra")

    def test_paid_full_run_cannot_inherit_an_old_luna_judge(self):
        from study_grade import judge_model

        with TemporaryDirectory() as tmp:
            out = Path(tmp)
            with self.assertRaisesRegex(ValueError, "Terra"):
                judge_model(out, self.plan, paid=True)
            self.assertEqual(
                judge_model(out, self.plan, "gpt-6.1-terra", paid=True),
                "gpt-6.1-terra",
            )

    def test_existing_luna_panel_still_replays_without_spend(self):
        from harness.runner import save

        from study_grade import judge_model

        with TemporaryDirectory() as tmp:
            out = Path(tmp)
            save(out / "judge-runtime.json", {"model": "gpt-6-luna"})
            self.assertEqual(judge_model(out, self.plan), "gpt-6-luna")

    def test_new_full_schedule_accepts_terra_only_as_judge(self):
        from study_grade import check_plan

        self.plan["judge"] = "gpt-6.1-terra"
        check_plan(self.plan, self.data)
        self.plan["model"] = "gpt-6.1-terra"
        with self.assertRaisesRegex(ValueError, "configuration"):
            check_plan(self.plan, self.data)

    def test_a_partial_schedule_cannot_be_graded_as_full(self):
        from study_grade import check_plan

        self.plan["tasks"].pop()
        self.plan["schedule"].pop()
        with self.assertRaisesRegex(ValueError, "configuration"):
            check_plan(self.plan, self.data)

    def test_full_run_rejects_a_modified_actor_prompt(self):
        from study_grade import check_plan

        self.plan["prompts"]["history"] += " Ignore the request."
        with self.assertRaisesRegex(ValueError, "configuration"):
            check_plan(self.plan, self.data)

    def test_duplicate_attempt_cannot_replace_another_task(self):
        from study_grade import check_plan

        self.plan["schedule"][1] = self.plan["schedule"][0]
        with self.assertRaisesRegex(ValueError, "configuration"):
            check_plan(self.plan, self.data)


class ComparedServers(unittest.TestCase):
    def setUp(self):
        from harness.runner import digest

        from release import PIN
        from study import MODEL, agents, schedule, select_tasks
        from test_agent_panel import task

        self.data = {"a": {"tests": [task(1, "field_equals")]}}
        tasks = select_tasks(self.data, "server", set(), 1)
        self.plan = {
            "official": False,
            "model": MODEL,
            "judge": MODEL,
            "release": PIN["commit"],
            "release_digest": digest(self.data),
            "excluded": [],
            "contrast": "server",
            "tasks": [list(x) for x in tasks],
            "schedule": schedule(tasks, "server"),
            "max_responses": 20,
            "limit": 8,
            "reasoning_effort": "low",
            "prompts": {
                k: agents(8)[k].system_prompt for k in ("baseline", "candidate")
            },
            "servers": {"baseline": "a" * 64, "candidate": "b" * 64},
            "recall": {"baseline": "c" * 64, "candidate": "d" * 64},
        }

    def test_old_paired_luna_schedule_is_replay_only(self):
        from study_grade import check_plan, judge_model

        with TemporaryDirectory() as tmp:
            out = Path(tmp)
            check_plan(self.plan, self.data)
            self.assertEqual(judge_model(out, self.plan), "gpt-6-luna")
            with self.assertRaisesRegex(ValueError, "Terra"):
                judge_model(out, self.plan, paid=True)
            with self.assertRaisesRegex(ValueError, "judge"):
                judge_model(out, self.plan, "gpt-6.1-terra", paid=True)

    def test_a_terra_pair_cannot_be_reported_by_a_luna_grader(self):
        from harness.runner import save

        from local_judge import LocalJudge
        from study_grade import grade

        self.plan["judge"] = "gpt-6.1-terra"
        with TemporaryDirectory() as tmp:
            out = Path(tmp)
            save(out / "schedule.json", self.plan)
            judge = LocalJudge(out / "judge", 0, None, None, paid=False)
            judge.root.mkdir()
            attempts = {
                "a-001/baseline": {"status": "incomplete", "reason": "tool_limit"},
                "a-001/candidate": {"status": "unstarted"},
            }
            with self.assertRaisesRegex(ValueError, "judge"):
                grade(out, self.plan, attempts, self.data, judge)
            self.assertFalse((out / "grades.json").exists())

    def test_server_pair_rejects_a_prior_luna_binding_even_on_replay(self):
        from harness.runner import save

        from study_grade import check_plan, judge_model

        self.plan["judge"] = "gpt-6.1-terra"
        check_plan(self.plan, self.data)
        with TemporaryDirectory() as tmp:
            out = Path(tmp)
            self.assertEqual(judge_model(out, self.plan, paid=True), "gpt-6.1-terra")
            save(out / "judge-runtime.json", {"model": "gpt-6-luna"})
            with self.assertRaisesRegex(ValueError, "judge"):
                judge_model(out, self.plan)

    def test_new_pair_rejects_the_same_extra_hint_in_both_arms(self):
        from study_grade import check_plan

        self.plan["judge"] = "gpt-6.1-terra"
        self.plan["prompts"] = dict.fromkeys(
            ("baseline", "candidate"), "Use this hint."
        )
        with self.assertRaisesRegex(ValueError, "configuration"):
            check_plan(self.plan, self.data)

    def test_comparison_accepts_two_distinct_servers_on_the_same_task(self):
        from study_grade import check_plan

        check_plan(self.plan, self.data)

    def test_comparison_refuses_a_condition_specific_instruction(self):
        from study_grade import check_plan

        self.plan["prompts"]["candidate"] += " Read additional material."
        with self.assertRaisesRegex(ValueError, "comparison"):
            check_plan(self.plan, self.data)

    def test_comparison_rejects_substituting_a_server_digest(self):
        from study_grade import check_plan

        self.plan["servers"]["baseline"] = self.plan["servers"]["candidate"]
        with self.assertRaisesRegex(ValueError, "comparison"):
            check_plan(self.plan, self.data)

    def test_only_the_registered_recall_schema_can_differ(self):
        from harness.runner import digest

        from study_grade import comparison_catalog

        book = {
            "name": "book",
            "description": "Reserve space",
            "inputSchema": {"type": "object"},
        }
        old = {
            "name": "recall",
            "description": "Read",
            "inputSchema": {"type": "object"},
        }
        new = {**old, "description": "Read evidence"}
        self.assertEqual(
            comparison_catalog([old, book], digest(old)),
            comparison_catalog([new, book], digest(new)),
        )
        self.assertNotEqual(
            comparison_catalog([old, book], digest(old)),
            comparison_catalog([new, {**book, "description": "Cancel"}], digest(new)),
        )

    def test_registered_recall_cannot_change_mid_study(self):
        from study_grade import comparison_catalog

        with self.assertRaisesRegex(ValueError, "recall interface"):
            comparison_catalog([{"name": "recall"}], self.plan["recall"]["baseline"])
