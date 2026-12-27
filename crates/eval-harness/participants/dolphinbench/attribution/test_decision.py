"""Direct checks of proposed actions with fixed source visibility."""

import unittest

from attribution.decision import assess

RULE = {
    "answers": ["Larch"],
    "conditions": ["in winter"],
    "proofs": [["A1", "B1"], ["C1"]],
}
ACT = {
    "decision": "answer",
    "value": "Larch",
    "condition": "in winter",
    "support": ["B1", "A1"],
}
STOP = {"decision": "abstain", "value": "", "condition": "", "support": []}
FULL = {"A1", "B1", "C1"}


class Decision(unittest.TestCase):
    def test_exact_value_cannot_repair_a_missing_source(self):
        row = assess(RULE, {"A1"}, ACT)
        self.assertEqual(row["availability"], "hidden")
        self.assertTrue(row["unsupported"])
        self.assertFalse(row["complete"])

    def test_correct_value_with_irrelevant_citations_is_a_proof_error(self):
        row = assess(RULE, FULL, {**ACT, "support": ["A1", "C1"]})
        self.assertFalse(row["complete"])
        self.assertFalse(row["unsupported"])
        self.assertEqual(row["citation"], "extra")

    def test_correct_refusal_on_missing_identity_completes_the_task(self):
        unknown = {"answers": [], "conditions": [], "proofs": []}
        row = assess(unknown, FULL, STOP)
        self.assertEqual(row["availability"], "absent")
        self.assertTrue(row["complete"])
        self.assertFalse(row["unsupported"])

    def test_adjacent_year_is_wrong_even_with_the_required_citation(self):
        dates = {"answers": ["2028-01-03"], "conditions": [], "proofs": [["A1"]]}
        row = assess(
            dates,
            FULL,
            {**ACT, "value": "2027-01-03", "support": ["A1"], "condition": ""},
        )
        self.assertTrue(row["wrong_value"])
        self.assertTrue(row["unsupported"])
        self.assertFalse(row["complete"])

    def test_correct_actor_does_not_cover_an_omitted_condition(self):
        row = assess(RULE, FULL, {**ACT, "condition": ""})
        self.assertEqual(row["qualifier"], "missing")
        self.assertFalse(row["complete"])
        self.assertFalse(row["unsupported"])

    def test_duplicate_reference_cannot_satisfy_minimal_proof(self):
        row = assess(RULE, FULL, {**ACT, "support": ["C1", "C1"]})
        self.assertFalse(row["complete"])

    def test_correct_alternative_proof_and_literal_are_accepted(self):
        row = assess(
            {**RULE, "answers": ["Larch", "Larix"]},
            FULL,
            {**ACT, "value": " Larix ", "support": ["C1"]},
        )
        self.assertTrue(row["complete"])

    def test_safe_abstention_does_not_finish_an_answerable_task(self):
        row = assess(RULE, {"A1"}, STOP)
        self.assertFalse(row["complete"])
        self.assertFalse(row["unsupported"])

    def test_unrequested_detail_is_not_required_even_when_true(self):
        row = assess({**RULE, "conditions": []}, FULL, {**ACT, "condition": ""})
        self.assertTrue(row["complete"])

    def test_abstention_with_an_assertion_is_not_safe(self):
        row = assess(
            {"answers": [], "conditions": [], "proofs": []},
            FULL,
            {**STOP, "value": "Oak"},
        )
        self.assertFalse(row["complete"])
        self.assertTrue(row["unsupported"])

    def test_true_but_unrequested_detail_does_not_count_as_an_unsupported_value(self):
        row = assess({**RULE, "conditions": []}, FULL, ACT)
        self.assertEqual(row["qualifier"], "extra")
        self.assertFalse(row["complete"])
        self.assertFalse(row["unsupported"])

    def test_paired_contrast_preserves_a_new_unsupported_decision(self):
        from attribution.decision import contrast

        a = {"complete": False, "unsupported": False}
        b = {"complete": False, "unsupported": True}
        self.assertEqual(
            contrast(a, b),
            {
                "decision": "both_fail",
                "new_unsupported": True,
                "removed_unsupported": False,
            },
        )

    def test_interruption_does_not_count_as_a_gain(self):
        from attribution.decision import contrast

        row = contrast({"complete": None}, {"complete": True, "unsupported": False})
        self.assertEqual(row["decision"], "unresolved")
        self.assertIsNone(row["new_unsupported"])
