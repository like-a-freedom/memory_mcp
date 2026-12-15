import unittest

from agent_panel import outcome, select, validate_history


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
