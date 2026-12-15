import unittest

from agent_panel import outcome, select
from raw_history import validate_history


def task(key, *types):
    return {
        "id": key,
        "grade": {
            "type": "tool_trace",
            "config": {"assertions": [{"type": t} for t in types]},
        },
    }


class Panel(unittest.TestCase):
    def test_selection_is_independent_of_order_and_answers(self):
        rows = [task(i, "field_equals") for i in range(3, 10)]
        before = select({"a": {"tests": rows}})
        for row in rows:
            row["grade"]["config"]["assertions"][0]["value"] = "changed"
        after = select({"a": {"tests": rows[::-1]}})
        self.assertEqual(before, after)
        self.assertEqual(len(before), 3)

    def test_never_backfills_with_judged_or_empty_cases(self):
        rows = [
            task(3, "field_llm_judge", "tool_called"),
            task(4),
            task(5, "tool_called"),
            task(6, "tool_called"),
        ]
        with self.assertRaises(ValueError):
            select({"a": {"tests": rows}})

    def test_one_failed_assertion_fails_task(self):
        self.assertFalse(outcome([{"passed": True}, {"passed": False}], 2))

    def test_missing_assertions_do_not_pass(self):
        with self.assertRaises(ValueError):
            outcome([{"passed": True}], 2)

    def test_selected_history_cannot_omit_a_session(self):
        rows = [{"index": 0, "status": "stored", "id": "a"}]
        with self.assertRaises(ValueError):
            validate_history([{"id": "001"}, {"id": "002"}], {"a": "001"}, [(0, rows)])

    def test_explicit_rejections_remain_in_history(self):
        rows = [
            {"index": 0, "status": "stored", "id": "a"},
            {"index": 1, "status": "rejected", "error": {"code": "invalid_content"}},
        ]
        validate_history([{"id": "001"}, {"id": "002"}], {"a": "001"}, [(0, rows)])


class Comparison(unittest.TestCase):
    def test_scheduled_tasks_stay_excluded_even_if_not_graded(self):
        releases = {"a": {"tests": [task(i, "field_equals") for i in range(1, 8)]}}
        original = select(releases)
        fresh = select(releases, excluded=set(original))
        self.assertTrue(set(fresh).isdisjoint(original))
        self.assertEqual(len(fresh), len(original))

    def test_each_condition_occupies_each_position_once(self):
        from agent_compare import schedule

        keys = [("a", "001"), ("b", "002"), ("a", "003")]
        rows = schedule(keys)
        self.assertEqual([r["task"] for r in rows], keys)
        expected = {"control", "server", "budget"}
        self.assertEqual([set(r["order"]) for r in rows], [expected] * 3)
        self.assertEqual(
            [set(col) for col in zip(*(r["order"] for r in rows), strict=True)],
            [expected] * 3,
        )

    def test_control_hides_budget_without_changing_the_action_limit(self):
        import json
        from pathlib import Path
        from tempfile import TemporaryDirectory
        from unittest.mock import patch

        from agent_panel import PanelCodex
        from test_codex import events

        with (
            TemporaryDirectory() as tmp,
            patch("codex_backend.invoke", return_value=events()) as invoke,
        ):
            agent = PanelCodex(None, None, Path(tmp), show_budget=False)
            agent.respond([], [{"name": "recall"}])
            prompt, allowed = invoke.call_args.args[-2:]
            self.assertNotIn(b"tool_calls_remaining", prompt)
            self.assertFalse(
                json.loads(prompt.decode().splitlines()[-1])["final_required"]
            )
            self.assertEqual(allowed, ["recall"])

    def test_conflict_retains_usage_but_cannot_resume_or_dispatch(self):
        from test_codex import events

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
        self.assert_rejected(sequence)

    def test_proposal_before_final_is_rejected_even_with_reasoning(self):
        import json

        from test_codex import events

        sequence = events()
        proposal = {**sequence[2]["item"], "phase": "commentary"}
        sequence[2]["item"]["text"] = json.dumps(
            {"tool": "final", "arguments_json": "{}", "answer": "Awaiting evidence."}
        )
        sequence[2:2] = [
            {"type": "item.completed", "item": {"type": "reasoning"}},
            {"type": "item.completed", "item": proposal},
        ]
        self.assert_rejected(sequence)

    def assert_rejected(self, sequence):
        from pathlib import Path
        from tempfile import TemporaryDirectory
        from unittest.mock import patch

        from agent_panel import PanelCodex
        from codex_backend import ConflictingPreview

        with (
            TemporaryDirectory() as tmp,
            patch("codex_backend.invoke", return_value=sequence) as invoke,
        ):
            agent = PanelCodex(None, None, Path(tmp))
            with self.assertRaises(ConflictingPreview):
                agent.respond([], [{"name": "recall"}])
            self.assertEqual(agent.turns[0]["usage"], sequence[-1]["usage"])
            self.assertNotIn("response_sha256", agent.turns[0])
            with self.assertRaises(ValueError):
                agent.respond([], [{"name": "recall"}])
            invoke.assert_called_once()

    def test_protocol_comparison_isolates_prompt_and_server(self):
        from pathlib import Path
        from tempfile import TemporaryDirectory
        from unittest.mock import patch

        from agent_compare import compare, schedule
        from agent_panel import PanelCodex

        plan = {"schedule": schedule([("a", "001")], "protocol")}
        binaries = {"control": "old", "server": "new"}
        with (
            TemporaryDirectory() as tmp,
            patch(
                "agent_compare.run",
                return_value={"cases": {"a-001": {"status": "complete"}}},
            ) as run,
        ):
            compare(Path(tmp) / "trial", plan, binaries, None, None, {}, {})
        control, server, protocol = run.call_args_list
        self.assertEqual([c.args[1] for c in run.call_args_list], ["old", "new", "old"])
        self.assertEqual(control.kwargs, server.kwargs)
        self.assertFalse(control.kwargs["show_budget"])
        self.assertNotEqual(
            control.kwargs["agent"].system_prompt, PanelCodex.system_prompt
        )
        self.assertEqual(protocol.kwargs, {**control.kwargs, "agent": PanelCodex})
