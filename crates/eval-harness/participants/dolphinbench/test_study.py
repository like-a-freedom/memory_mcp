"""Balanced preselection, bounded resume and actor/judge separation."""

import io
import tempfile
import unittest
from contextlib import redirect_stderr
from pathlib import Path
from unittest.mock import patch

from harness.runner import save

from study import cells, execute, schedule, select_tasks
from test_agent_panel import task


class Schedule(unittest.TestCase):
    def setUp(self):
        self.data = {
            name: {"tests": [task(i, "field_llm_judge") for i in range(1, 8)]}
            for name in "abc"
        }

    def test_history_and_empty_share_a_luna_actor_and_terra_judge(self):
        import sys

        from checkpoint import inventory
        from release import PIN
        from study import prepare
        from study_grade import check_plan, judge_model

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            sessions = [{"id": "message"}]
            release = {"a": {"sessions": sessions, "tests": self.data["a"]["tests"]}}
            db = root / "store/db"
            db.mkdir(parents=True)
            (db / "data").write_bytes(b"fixture")
            (root / "receipts").mkdir()
            save(root / "sessions.json", sessions)
            save(root / "mapping.json", {"src": "message"})
            save(
                root / "receipts/0.json",
                [{"index": 0, "status": "stored", "id": "src"}],
            )
            save(
                root / "freeze.json",
                {
                    "release": PIN["commit"],
                    "stored": 1,
                    "readback": 1,
                    "files": inventory(db),
                },
            )
            keys = select_tasks(release, "memory", set(), 1)
            cli = Path(sys.executable)
            plan = prepare(
                release, keys, set(), "memory", 20, cli, cli, {"a": root}, limit=8
            )
            self.assertEqual(plan["model"], "gpt-6-luna")
            self.assertEqual(plan["judge"], "gpt-6.1-terra")
            check_plan(plan, release)
            self.assertEqual(judge_model(root, plan, paid=True), "gpt-6.1-terra")

    def test_equal_persona_coverage_and_no_exposed_tasks(self):
        keys = select_tasks(self.data, "memory", {("b", "003")}, 4)
        self.assertEqual(len(keys), 12)
        self.assertEqual(len(set(keys)), 12)
        self.assertNotIn(("b", "003"), keys)
        self.assertEqual([n for n, _ in keys], list("abc" * 4))

    def test_full_run_assigns_every_task_once_to_its_history(self):
        release = {
            "b": {"tests": [{"id": 7}]},
            "a": {"tests": [{"id": 2}, {"id": 1}]},
        }
        tasks = select_tasks(release, "full", set(), None)
        plan = {"schedule": schedule(tasks, "full")}
        self.assertCountEqual(
            list(cells(plan)),
            [
                ("a-001/history", "a", "001", "history"),
                ("a-002/history", "a", "002", "history"),
                ("b-007/history", "b", "007", "history"),
            ],
        )

    def test_memory_selection_does_not_depend_on_rubrics_or_input_order(self):
        alternate = {
            name: {"tests": [{"id": i} for i in range(7, 0, -1)]} for name in "cba"
        }
        self.assertEqual(
            select_tasks(self.data, "memory", set(), 4),
            select_tasks(alternate, "memory", set(), 4),
        )

    def test_full_run_rejects_exclusions(self):
        with self.assertRaisesRegex(ValueError, "exclusions"):
            select_tasks(self.data, "full", {("b", "003")}, None)

    def test_full_run_rejects_sampling(self):
        with self.assertRaisesRegex(ValueError, "sampling"):
            select_tasks(self.data, "full", set(), 1)

    def test_insufficient_tasks_does_not_drop_a_persona(self):
        with self.assertRaises(ValueError):
            select_tasks(self.data, "memory", {("a", "001")}, 7)

    def test_only_deterministic_tasks_enter_protocol_comparison(self):
        self.data["a"]["tests"].append(task(8, "field_equals"))
        self.assertEqual(
            select_tasks(self.data, "binding", set(), None), [("a", "008")]
        )

    def test_order_is_counterbalanced_within_persona(self):
        keys = select_tasks(self.data, "memory", set(), 4)
        rows = schedule(keys, "memory")
        self.assertEqual(
            [r["order"][0] for r in rows if r["task"][0] == "b"],
            ["empty", "history"] * 2,
        )

    def test_budget_must_cover_the_worst_case_before_any_dispatch(self):
        with tempfile.TemporaryDirectory() as tmp, patch("study.run") as run:
            out = Path(tmp) / "trial"
            with self.assertRaisesRegex(ValueError, "budget"):
                execute(
                    out,
                    {
                        "max_responses": 9,
                        "schedule": schedule([("a", "001")], "memory"),
                    },
                    None,
                    None,
                    None,
                    None,
                    None,
                )
            run.assert_not_called()
            self.assertFalse(out.exists())

    def test_resume_only_dispatches_a_never_attempted_cell(self):
        with tempfile.TemporaryDirectory() as tmp, patch("study.run") as run:
            out = Path(tmp) / "trial"
            out.mkdir()
            plan = {"max_responses": 10, "schedule": schedule([("a", "001")], "memory")}
            save(out / "schedule.json", plan)
            first, second = [label for label, *_ in cells(plan)]
            save(
                out / "attempts.json",
                {first: {"status": "incomplete"}, second: {"status": "pending"}},
            )
            run.return_value = {"cases": {"a-001": {"status": "executed", "turns": 2}}}
            execute(out, plan, None, None, None, None, None, resume=True)
            run.assert_called_once()
            self.assertTrue(run.call_args.kwargs["empty"])

    def test_progress_includes_prior_reservations_without_counting_them_as_executed(
        self,
    ):
        with tempfile.TemporaryDirectory() as tmp, patch("study.run") as run:
            out = Path(tmp)
            plan = {
                "limit": 8,
                "max_responses": 20,
                "schedule": schedule([("a", "001")], "memory"),
            }
            save(out / "schedule.json", plan)
            save(
                out / "attempts.json",
                {
                    "a-001/history": {"status": "incomplete", "reason": "tool_limit"},
                    "a-001/empty": {"status": "pending"},
                },
            )
            run.return_value = {"cases": {"a-001": {"status": "executed", "turns": 2}}}
            log = io.StringIO()
            with redirect_stderr(log):
                execute(out, plan, None, None, None, None, None, resume=True)
            self.assertEqual(
                log.getvalue().splitlines(),
                [
                    "Agent 1/2 attempted | 0 executed | 1 incomplete | 1 pending | responses + reserves 8/20",
                    "Agent 2/2 attempted | 1 executed | 1 incomplete | 0 pending | responses + reserves 10/20",
                ],
            )

    def test_longer_interactions_reserve_their_full_budget_up_front(self):
        with tempfile.TemporaryDirectory() as tmp, patch("study.run") as run:
            out = Path(tmp) / "trial"
            plan = {
                "limit": 8,
                "max_responses": 15,
                "schedule": schedule([("a", "001")], "memory"),
            }
            with self.assertRaisesRegex(ValueError, "budget"):
                execute(out, plan, None, None, None, None, None)
            run.assert_not_called()
            self.assertFalse(out.exists())

    def test_both_memory_conditions_have_the_same_agent_and_limits(self):
        from study import agents

        roles = agents(8)
        self.assertIs(roles["history"], roles["empty"])
        backend = roles["history"](None, None, None)
        self.assertEqual(backend.response_limit, 8)
        self.assertIn("7 tool calls", backend.system_prompt)

    def test_cost_cannot_be_a_boolean(self):
        from study import agents

        with self.assertRaises(ValueError):
            agents(True)

    def test_native_agent_exports_only_settings_supported_by_the_pinned_runner(self):
        from harness.submission import check_settings

        from study import agents

        backend = agents(8)["history"](None, None, None)
        check_settings(backend.settings([]), "registered native agent")

    def test_server_comparison_changes_only_the_assigned_version(self):
        from study import agents

        keys = select_tasks(self.data, "server", {("b", "003")}, 3)
        self.assertEqual(keys, select_tasks(self.data, "memory", {("b", "003")}, 3))
        rows = schedule(keys, "server")
        self.assertEqual(
            [r["order"][0] for r in rows], ["baseline", "candidate"] * 4 + ["baseline"]
        )
        roles = agents(8)
        self.assertIs(roles["baseline"], roles["history"])
        self.assertIs(roles["candidate"], roles["history"])

    def test_server_arms_dispatch_their_own_pinned_binary_on_real_history(self):
        from release import sha

        with tempfile.TemporaryDirectory() as tmp, patch("study.run") as run:
            root = Path(tmp)
            old, new = root / "old", root / "new"
            old.write_bytes(b"first server")
            new.write_bytes(b"second server")
            plan = {
                "max_responses": 16,
                "limit": 8,
                "contrast": "server",
                "servers": {"baseline": sha(old), "candidate": sha(new)},
                "schedule": schedule([("a", "001")], "server"),
            }
            run.return_value = {"cases": {"a-001": {"status": "executed", "turns": 2}}}
            execute(root / "trial", plan, new, None, None, None, None, baseline=old)
            self.assertEqual([x.args[1] for x in run.call_args_list], [old, new])
            self.assertEqual(
                [x.kwargs["empty"] for x in run.call_args_list], [False, False]
            )
            self.assertIs(
                run.call_args_list[0].kwargs["agent"],
                run.call_args_list[1].kwargs["agent"],
            )
