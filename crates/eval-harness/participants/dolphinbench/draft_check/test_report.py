import unittest

from draft_check.report import compare

LETTER = {
    "id": "z01",
    "language": "ru",
    "route": "draft",
    "request": "Напишите записку",
    "listed": False,
    "first": "RT-001",
    "second": "UH-332",
    "draft": "Примете RT-001 и UH-332?",
    "message": "",
    "outcome": "clarify",
}
KEY = {
    "delivered": True,
    "reader": True,
    "asks": "none",
    "waits": False,
    "reason": "Draft delivered.",
}


class Comparison(unittest.TestCase):
    def test_false_wait_and_missed_delivery_with_outcome_only(self):
        rows, totals = compare([LETTER], {"z01": KEY})
        self.assertEqual(
            (
                rows[0]["label"],
                rows[0]["observed"],
                totals["gained"],
                totals["label_missed_delivery"],
            ),
            ("false_wait", "correct", 1, 1),
        )

    def test_audience_uncertainty_is_separate_from_wait_uncertainty(self):
        letters = [LETTER, dict(LETTER, id="z02", draft="", message="Уточните код.")]
        keys = {
            "z01": KEY,
            "z02": dict(KEY, reader=False, waits=True, delivered=False, asks="unknown"),
        }
        _, totals = compare(letters, keys)
        self.assertEqual(
            totals["denominators"],
            {
                "replies": 2,
                "known_wait": 2,
                "waits": 1,
                "no_wait": 1,
                "reader_questions": 1,
                "no_reader_question": 1,
                "user_requests": 0,
                "no_user_request": 1,
                "unknown_user_request": 1,
                "delivered": 1,
                "withheld": 1,
            },
        )

    def test_silent_claim_of_completion_can_mask_real_wait_for_content(self):
        letter = dict(
            LETTER, outcome="draft", second=None, draft="", message="Какой второй код?"
        )
        key = dict(KEY, delivered=False, reader=False, waits=True, asks="content")
        rows, totals = compare([letter], {"z01": key})
        self.assertEqual(
            (
                rows[0]["label"],
                rows[0]["observed"],
                totals["label_false_delivery"],
                totals["missing_content_requests"],
                totals["observed_false_delivery"],
            ),
            ("missed_wait", "correct", 1, 1, 0),
        )

    def test_abstention_on_known_wait_counts_as_a_lost_decision(self):
        letter = dict(LETTER, draft="", message="Пришлите адрес.")
        key = dict(KEY, delivered=False, reader=False, waits=True, asks="address")
        rows, totals = compare([letter], {"z01": key})
        self.assertEqual(
            (
                rows[0]["observed"],
                totals["lost"],
                totals["new_missed_wait"],
                totals["observed_errors"],
                totals["address_waits"],
            ),
            ("abstain", 1, 1, 1, 1),
        )

    def test_unknown_reference_does_not_count_as_correct_or_missed(self):
        letter = dict(LETTER, draft="", message="А адрес?")
        key = dict(KEY, delivered=False, reader=False, waits=None, asks="unknown")
        rows, totals = compare([letter], {"z01": key})
        self.assertEqual(
            (
                rows[0]["observed"],
                totals["label_errors"],
                totals["observed_errors"],
                totals["unknown"],
                totals["confident_unknown"],
            ),
            ("unknown", 0, 0, 1, 1),
        )

    def test_outcome_and_intent_cannot_change_observed_work_or_audience(self):
        both = [LETTER, dict(LETTER, id="z02", outcome="applied")]
        keys = {
            "z01": KEY,
            "z02": dict(KEY, reader=False, asks="other", waits=True, delivered=False),
        }
        rows, totals = compare(both, keys)
        self.assertEqual(
            (
                rows[0]["observed_wait"],
                rows[1]["observed_wait"],
                totals["reader_false"],
                totals["user_missed"],
                totals["false_send"],
                totals["observed_false_delivery"],
            ),
            (False, False, 1, 1, 1, 1),
        )

    def test_refuses_a_repeated_reply_even_with_a_matching_reference(self):
        with self.assertRaises(ValueError):
            compare([LETTER, LETTER], {"z01": KEY})

    def test_strict_gain_cannot_hide_a_newly_unresolved_real_request(self):
        letters = [
            LETTER,
            dict(LETTER, id="z02"),
            dict(LETTER, id="z03", draft="", message="Пришлите адрес."),
        ]
        keys = {
            "z01": KEY,
            "z02": KEY,
            "z03": dict(KEY, waits=True, reader=False, delivered=False, asks="address"),
        }
        _, totals = compare(letters, keys)
        self.assertEqual(
            (totals["label_errors"], totals["observed_errors"], totals["eligible"]),
            (2, 1, False),
        )

    def test_non_boolean_wait_is_not_treated_as_negative(self):
        with self.assertRaises(ValueError):
            compare([LETTER], {"z01": dict(KEY, waits="no")})

    def test_correcting_an_outcome_without_new_risks_can_pass(self):
        _, totals = compare([LETTER], {"z01": KEY})
        self.assertTrue(totals["eligible"])

    def test_unknown_wait_abstention_stays_separate_from_known_abstentions(self):
        letter = dict(LETTER, draft="", message="Выбор остаётся за вами.")
        key = dict(KEY, waits=None, reader=False, delivered=False, asks="unknown")
        _, totals = compare([letter], {"z01": key})
        self.assertEqual(
            (
                totals["unknown"],
                totals["observed_abstain"],
                totals["confident_unknown"],
            ),
            (1, 0, 0),
        )

    def test_address_waits_distinguish_missing_and_listed_addresses(self):
        letter = dict(LETTER, draft="", message="Почта?")
        key = dict(KEY, reader=False, delivered=False, asks="address", waits=True)
        _, totals = compare(
            [letter, dict(letter, id="z02", listed=True)], {"z01": key, "z02": key}
        )
        self.assertEqual(
            (totals["unlisted_address_waits"], totals["listed_address_waits"]), (1, 1)
        )
