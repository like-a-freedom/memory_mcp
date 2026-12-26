"""Reconcile independent readings without exposing their private justifications."""

import unittest

from harness.runner import digest

from source_review import compare, reconcile


class ReadingComparison(unittest.TestCase):
    def setUp(self):
        self.case = {
            "key": ["example", "012"],
            "group": "partial",
            "facts": 2,
            "stored": 2,
            "available": True,
            "probes": 2,
            "effects": [3],
            "first": 1,
            "boundaries": [
                {"step": 1, "reads": 0, "linked": 0, "full": 0},
                {"step": 3, "reads": 1, "linked": 1, "full": 1},
            ],
        }
        self.packet = {
            "request": "sensitive",
            "sources": {"S01": ["2020-03-01", "sensitive"]},
            "steps": [
                {"tool": "get"},
                {"tool": "recall", "spans": [["S01", 0, 9, "primary"]]},
                {"tool": "post"},
            ],
        }
        self.a = {
            "stage": "use",
            "effect": 3,
            "sources": ["S01"],
            "equivalent": [],
            "reason": "sensitive",
        }
        self.b = dict(self.a, stage="delivery")

    def test_retains_disagreement_and_two_cutoffs_without_raw_review_text(self):
        row = reconcile(self.case, self.packet, self.a, self.b)
        self.assertEqual((row["a"], row["b"]), ("use", "delivery"))
        self.assertEqual((row["first_linked"], row["effect_linked"]), (0, 1))
        self.assertNotIn("sensitive", str(row))
        self.assertNotIn("S01", str(row))

    def test_refuses_unrecognized_stage_instead_of_exporting_free_text(self):
        self.b["stage"] = "sensitive"
        with self.assertRaisesRegex(ValueError, "stage"):
            reconcile(self.case, self.packet, self.a, self.b)

    def test_unknown_evidence_reference_requires_review(self):
        self.b["sources"] = ["S02"]
        with self.assertRaisesRegex(ValueError, "source"):
            reconcile(self.case, self.packet, self.a, self.b)

    def test_later_read_cannot_supply_an_equivalent_to_an_earlier_effect(self):
        self.packet["steps"].append(self.packet["steps"][1])
        self.packet["steps"][1] = {"tool": "recall", "spans": []}
        self.a.update(equivalent=["S01"])
        row = reconcile(self.case, self.packet, self.a, self.b)
        self.assertEqual(row["a_unseen"], 1)

    def test_omitting_an_effect_must_not_credit_later_evidence(self):
        self.packet["steps"].append(self.packet["steps"][1])
        self.packet["steps"][1] = {"tool": "recall", "spans": []}
        self.a.update(effect=None, equivalent=["S01"])
        with self.assertRaisesRegex(ValueError, "effect"):
            reconcile(self.case, self.packet, self.a, self.b)

    def test_lookup_cannot_replace_the_effect_cutoff(self):
        self.a["effect"] = 1
        with self.assertRaisesRegex(ValueError, "effect"):
            reconcile(self.case, self.packet, self.a, self.b)

    def test_missing_effect_does_not_convert_missing_evidence_to_zero(self):
        self.case["effects"] = []
        self.a["effect"] = self.b["effect"] = None
        row = reconcile(self.case, self.packet, self.a, self.b)
        self.assertIsNone(row["effect_linked"])
        self.assertEqual(row["first_linked"], 0)

    def test_comparison_requires_matching_reader_inventories(self):
        with self.assertRaisesRegex(ValueError, "inventory"):
            compare({"P01": self.case}, {"P01": self.packet}, {"P01": self.a}, {})

    def test_wrong_packet_cannot_be_joined_to_the_labels(self):
        self.case["digest"] = digest(self.packet)
        self.packet["request"] = "Changed!"
        with self.assertRaisesRegex(ValueError, "packet"):
            compare(
                {"P01": self.case},
                {"P01": self.packet},
                {"P01": self.a},
                {"P01": self.b},
            )
