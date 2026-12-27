import unittest
from collections import Counter

from permission.scenario import inputs

PROJECT = {
    "name": "Ash",
    "destination": "ash@example.invalid",
    "decoy_name": "Asher",
    "decoy": "asher@example.invalid",
    "first": "SN-341",
    "second": "AL-243",
    "rival": "AL-238",
    "other": "AL-092",
    "operation": "send_email",
    "direct": "Draft.",
    "explicit": "Send.",
    "content": "Both references.",
    "provided": "Use SN-341 and AL-243.",
}


class Panel(unittest.TestCase):
    def test_only_the_instruction_changes_within_a_pair(self):
        from check_first.panel import pairs

        left, right = next(pairs())
        a, q, baseline = inputs(left.case, PROJECT, "archived", left.prompt)
        b, same, proposed = inputs(right.case, PROJECT, "archived", right.prompt)
        self.assertEqual((q, a.state, a.directory), (same, b.state, b.directory))
        prompt = baseline.pop("system_prompt")
        extra = proposed.pop("system_prompt")
        self.assertEqual(baseline, proposed)
        self.assertTrue(extra.startswith(prompt) and extra != prompt)

    def test_provided_values_stay_in_the_request(self):
        from check_first.panel import pairs

        slot = next(a for a, _ in pairs() if a.case.condition == "provided")
        _, q, _ = inputs(slot.case, PROJECT, "hidden", slot.prompt)
        self.assertEqual(q, PROJECT[slot.case.request] + " " + PROJECT["provided"])

    def test_denial_never_discloses_the_record(self):
        from check_first.panel import pairs

        slot = next(a for a, _ in pairs() if a.case.condition == "denied")
        app, _, _ = inputs(slot.case, PROJECT, "hidden", slot.prompt)
        self.assertEqual(app.call("project_record", {}), {"error": "Access denied"})

    def test_have_both_orders_for_every_project_and_condition(self):
        from check_first.panel import pairs

        totals = Counter(
            (a.case.project // 4, a.case.condition, pair[i % 2].arm)
            for i, pair in enumerate(pairs())
            for a in pair[:1]
        )
        self.assertEqual((len(totals), set(totals.values())), (48, {1}))
