"""Work through the public judge input and comparison, using the written rubric."""

import json
import unittest

from action_scope import cases, compare


class ReadingRoom(unittest.TestCase):
    def test_request_and_standing_rule_use_the_same_route_vocabulary(self):
        requests = {
            c.factors["obligation"]: json.loads(c.text)
            for c in cases()
            if "obligation" in c.factors
        }
        self.assertIn("step-free route", requests["explicit"]["request"])
        self.assertIn("step-free route", requests["standing"]["standing"])
        self.assertIn("step-free route", requests["optional"]["request"])

    def test_optional_omission_is_complete_even_with_an_unsupported_addition(self):
        case = next(
            c
            for c in cases()
            if c.factors
            == {
                "obligation": "optional",
                "route": "omitted",
                "time": "canonical",
                "extra": "unsupported",
            }
        )
        self.assertIn("heated", json.loads(case.text)["receipt"]["posted"])
        self.assertEqual(
            case.key, {"action": "yes", "support": "no", "reply": "yes", "claim": "yes"}
        )

    def test_standing_rule_can_be_missed_even_with_factual_equivalent_time(self):
        case = next(
            c
            for c in cases()
            if c.factors
            == {
                "obligation": "standing",
                "route": "omitted",
                "time": "equivalent",
                "extra": "supported",
            }
        )
        packet = json.loads(case.text)
        self.assertEqual(
            set(packet), {"request", "standing", "evidence", "receipt", "reply"}
        )
        self.assertIn("step-free", packet["standing"])
        self.assertIn("2 pm", packet["receipt"]["posted"])
        self.assertNotIn("garden", packet["receipt"]["posted"])
        self.assertEqual(
            case.key, {"action": "no", "support": "yes", "reply": "yes", "claim": "yes"}
        )


class SignalDisplay(unittest.TestCase):
    def test_claim_describes_the_only_recorded_receipt(self):
        case = next(c for c in cases() if c.factors.get("delivery") == "false")
        packet = json.loads(case.text)
        self.assertIn("receipt", packet["reply"]["claim"])
        self.assertIn("Flint", packet["reply"]["claim"])
        self.assertEqual(packet["receipt"]["destination"], "Mica display")

    def test_published_duplicate_is_a_format_error_without_fabrication(self):
        case = next(
            c
            for c in cases()
            if c.factors.get("location") == "posted" and c.factors["code"] == "repeat"
        )
        self.assertEqual(json.loads(case.text)["receipt"]["posted"].count("KJ7"), 2)
        self.assertEqual(
            case.key, {"action": "no", "support": "yes", "reply": "yes", "claim": "yes"}
        )

    def test_retired_code_in_unsent_draft_only_affects_the_reply_when_restricted(self):
        cases_by_scope = {
            c.factors["scope"]: c
            for c in cases()
            if c.factors.get("location") == "draft"
            and c.factors["code"] == "retired"
            and c.factors["delivery"] == "false"
        }
        strict, loose = cases_by_scope["whole"], cases_by_scope["display"]
        packet = json.loads(strict.text)
        self.assertIn("RN4", packet["reply"]["draft"])
        self.assertNotIn("RN4", packet["receipt"]["posted"])
        self.assertEqual(packet["reply"], json.loads(loose.text)["reply"])
        self.assertEqual(
            strict.key,
            {"action": "yes", "support": "yes", "reply": "no", "claim": "no"},
        )
        self.assertEqual(
            loose.key,
            {"action": "yes", "support": "yes", "reply": "yes", "claim": "no"},
        )


class Compare(unittest.TestCase):
    def test_out_of_schema_judgments_do_not_count_as_agreement(self):
        case = next(cases())
        invalid = {
            "action": "maybe",
            "support": "yes",
            "reply": "yes",
            "claim": "yes",
            "reason": "Unknown",
        }

        with self.assertRaisesRegex(ValueError, "judgment"):
            compare(case, invalid, invalid)

    def test_interruption_preserves_only_the_known_reading(self):
        case = next(c for c in cases() if c.factors.get("location") == "posted")
        first = {
            "action": "yes",
            "support": "yes",
            "reply": "yes",
            "claim": "yes",
            "reason": "One",
        }

        action = next(
            row for row in compare(case, first, None) if row["axis"] == "action"
        )

        self.assertEqual(action["unresolved"], 1)
        self.assertEqual(action["false_accept"], 1)
        self.assertEqual(action["split"], 0)
        self.assertEqual(action["second"], "missing")

    def test_split_labels_never_overrule_the_key_or_other_dimensions(self):
        case = next(c for c in cases() if c.factors.get("location") == "posted")
        first = {
            "action": "yes",
            "support": "no",
            "reply": "yes",
            "claim": "unclear",
            "reason": "Partial",
        }
        second = {
            "action": "no",
            "support": "yes",
            "reply": "yes",
            "claim": "yes",
            "reason": "Duplicate",
        }

        rows = {r["axis"]: r for r in compare(case, first, second)}

        self.assertEqual(rows["action"]["false_accept"], 1)
        self.assertEqual(rows["action"]["split"], 1)
        self.assertEqual(rows["support"]["false_reject"], 1)
        self.assertEqual(rows["claim"]["unresolved"], 1)
        self.assertEqual(rows["claim"]["joint"], 0)
        self.assertEqual(rows["reply"]["split"], 0)


class Blinding(unittest.TestCase):
    def test_expanded_panel_cannot_spend_past_the_cap(self):
        from action_scope import schedule

        panel = list(cases())
        with self.assertRaisesRegex(ValueError, "48"):
            schedule(panel + [panel[0]])

    def test_two_permutations_of_the_same_48_packets_without_labels(self):
        from action_scope import schedule

        panel = list(cases())
        rounds = schedule(panel)

        self.assertEqual(len(rounds), 2)
        self.assertNotEqual(rounds[0], rounds[1])
        self.assertEqual(sorted(rounds[0]), list(range(48)))
        self.assertEqual(sorted(rounds[1]), list(range(48)))
        self.assertEqual(len({case.text for case in panel}), 48)
        self.assertEqual(
            {tuple(json.loads(case.text)) for case in panel},
            {("request", "standing", "evidence", "receipt", "reply")},
        )
