import unittest

from read_choice.panel import scenarios


def example_cases():
    n = {
        "heading": "Trail",
        "link": "Link row",
        "assigned": "Use row",
        "background": "Archives",
        "draft": "Proposed",
        "namesake": "Elsewhere",
        "unrelated": "Other",
        "changed": "New",
        "aside": "Note",
        "margins": list("ABCDEFG"),
    }
    return {
        c["layout"]: c
        for c in scenarios(
            {"hints": "trail crew"}, n, {"initial": "A", "replacement": "B"}
        )
    }


class Panel(unittest.TestCase):
    def test_outside_correction_replaces_only_the_off_topic_draft(self):
        q = {"target": "North", "hints": "trail crew"}
        note = {
            "target": "North",
            "heading": "North trail crew",
            "link": "Row 1",
            "assigned": "Row 2",
            "changed": "Row 3",
            "aside": "North",
            "background": "History",
            "draft": "Draft",
            "unrelated": "Unrelated",
            "namesake": "Namesake",
            "margins": list("ABCDEFG"),
        }
        cases = {
            c["layout"]: c
            for c in scenarios(q, note, {"initial": "First", "replacement": "Last"})
        }
        current = cases["current"]
        outside = cases["outside"]
        self.assertEqual(current["texts"][:-1], outside["texts"][:-1])
        self.assertEqual(current["key"]["value"], "First")
        self.assertEqual(outside["texts"][-1], "North Row 3")
        self.assertEqual(outside["key"]["value"], "Last")

    def test_long_unlinked_control_has_no_definitive_group(self):
        cases = example_cases()
        missing = cases["missing-long"]
        self.assertIsNone(missing["key"]["link"])
        self.assertIsNone(missing["key"]["value"])
        self.assertIn("Use row", missing["texts"][0])
        self.assertNotIn("Link row", " ".join(missing["texts"]))

    def test_truncated_pair_keeps_early_use_row_with_late_binding_in_one_record(self):
        cases = example_cases()
        delayed = cases["delayed"]
        self.assertEqual(delayed["texts"][0], "Trail Use row Archives Link row")
        self.assertEqual(delayed["texts"][0], cases["delayed-update"]["texts"][0])
        self.assertEqual(
            cases["delayed-update"]["key"]["negatives"]["stale"], "Use row"
        )

    def test_cross_clause_scope_and_group_do_not_form_a_binding(self):
        from read_choice.panel import controls

        notes = {
            "heading": "North trail crew",
            "link": "[North | winter | via | Heron | 3 | final]",
            "assigned": "[North | Heron | use | Gate 8 | 2 | final]",
            "unrelated": "[North | fall | via | Goose | 4 | final] [North | Goose | use | Gate 3 | 2 | final]",
            "aside": "North trail",
            "background": "Work",
            "margins": list("ABCDEFG"),
        }
        case = next(
            iter(controls({"hints": "trail crew"}, notes, {"initial": "Gate 8"}))
        )
        self.assertIn("[North | winter | via | Goose | 3 | final]", case["texts"][0])
        self.assertIn("[North | fall | via | Heron | 4 | final]", case["texts"][0])
        self.assertIsNone(case["key"]["value"])
