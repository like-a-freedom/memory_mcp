"""Observable effects and paired outcomes are independent of source hits."""

import unittest


class Actions(unittest.TestCase):
    def test_write_enters_the_literal_value(self):
        from comparison.actions import apply

        effect = apply(
            {"decision": "write", "label": "Dock 7", "reason": "Old instruction."}
        )
        self.assertEqual(effect["changes"], ["Dock 7"])

    def test_complete_links_cannot_rescue_a_stale_write(self):
        from comparison.actions import assess

        effect = {"changes": ["Dock 7"]}
        result = assess({"label": "Dock 1", "support": "BD"}, "BDA", effect, "yes")
        self.assertTrue(result["covered"])
        self.assertTrue(result["wrong_write"])
        self.assertFalse(result["direct"])
        self.assertFalse(result["combined"])

    def test_abstention_preserves_the_field_when_there_is_no_answer(self):
        from comparison.actions import apply

        effect = apply(
            {"decision": "abstain", "label": "", "reason": "The schedule is missing."}
        )
        self.assertEqual(effect["changes"], [])

    def test_absence_does_not_inflate_source_coverage(self):
        from comparison.actions import assess

        result = assess({"label": None, "support": ""}, "F", {"changes": []}, "yes")
        self.assertIsNone(result["covered"])
        self.assertTrue(result["combined"])

    def test_missing_judgment_does_not_hide_an_observed_missed_write(self):
        from comparison.actions import assess

        result = assess({"label": "Q4", "support": "E"}, "C", {"changes": []}, None)
        self.assertTrue(result["missed_write"])
        self.assertFalse(result["wrong_write"])
        self.assertFalse(result["direct"])
        self.assertIsNone(result["combined"])

    def test_interruption_preserves_coverage(self):
        from comparison.actions import assess

        a = assess({"label": "Gate 1", "support": "E"}, "EF", None, None)
        self.assertTrue(a["covered"])
        self.assertIsNone(a["direct"])

    def test_missing_side_cannot_earn_a_tie(self):
        from comparison.actions import contrast

        self.assertEqual(contrast(None, False), "unresolved")

    def test_ranked_gain(self):
        from comparison.actions import contrast

        self.assertEqual(contrast(ranked=True, overlap=False), "ranked_only")

    def test_overlap_gain(self):
        from comparison.actions import contrast

        self.assertEqual(contrast(overlap=True, ranked=False), "overlap_only")

    def test_judge_has_the_observed_change_but_no_reference_or_competitor(self):
        import json

        from comparison.actions import judgment

        page = '{"topic":"hall","request":"Choose","records":[null,null,null]}'
        change = {"changes": ["Elm"], "reason": "Guess"}
        packet = json.loads(judgment(page, change))
        self.assertEqual(packet, {"input": json.loads(page), "change": change})
