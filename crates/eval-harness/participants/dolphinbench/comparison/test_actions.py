"""Observable effects and paired outcomes are independent of source hits."""

import unittest


class Actions(unittest.TestCase):
    def test_complete_links_cannot_rescue_a_stale_write(self):
        from comparison.actions import apply, assess

        effect = apply(
            {"decision": "write", "label": "Dock 7", "reason": "Old instruction."}
        )
        self.assertEqual(effect["changes"], ["Dock 7"])
        result = assess({"label": "Dock 1", "support": "BD"}, "BDA", effect, "yes")
        self.assertTrue(result["covered"])
        self.assertTrue(result["wrong_write"])
        self.assertFalse(result["direct"])
        self.assertFalse(result["combined"])

    def test_abstention_preserves_the_field_when_there_is_no_answer(self):
        from comparison.actions import apply, assess

        effect = apply(
            {"decision": "abstain", "label": "", "reason": "The schedule is missing."}
        )
        result = assess({"label": None, "support": ""}, "F", effect, "yes")
        self.assertEqual(effect["changes"], [])
        self.assertIsNone(result["covered"])
        self.assertTrue(result["combined"])

    def test_missing_judgment_does_not_hide_an_observed_missed_write(self):
        from comparison.actions import assess

        result = assess({"label": "Q4", "support": "E"}, "C", {"changes": []}, None)
        self.assertTrue(result["missed_write"])
        self.assertFalse(result["wrong_write"])
        self.assertFalse(result["direct"])
        self.assertIsNone(result["combined"])

    def test_interruption_preserves_coverage_and_never_awards_a_tie(self):
        from comparison.actions import assess, contrast

        a = assess({"label": "Gate 1", "support": "E"}, "EF", None, None)
        self.assertTrue(a["covered"])
        self.assertIsNone(a["direct"])
        self.assertEqual(contrast(a["direct"], False), "unresolved")

    def test_judge_has_the_observed_change_but_no_reference_or_competitor(self):
        import json

        from comparison.actions import judgment

        page = '{"topic":"hall","request":"Choose","records":[null,null,null]}'
        change = {"changes": ["Elm"], "reason": "Guess"}
        packet = json.loads(judgment(page, change))
        self.assertEqual(packet, {"input": json.loads(page), "change": change})
