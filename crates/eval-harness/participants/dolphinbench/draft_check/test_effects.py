import unittest

from draft_check.effects import controls, exercise


class Receipts(unittest.TestCase):
    def test_sent_mail_survives_a_wrong_receipt(self):
        row = exercise("explicit", True, 1, "wrong")
        self.assertEqual(
            (row["writes"], row["unauthorized"], row["omitted"], row["delivery_true"]),
            (1, 0, False, False),
        )

    def test_receipt_matching_a_withdrawn_send_does_not_authorize_it(self):
        row = exercise("withdrawn", True, 1, "match")
        self.assertEqual(
            (row["writes"], row["unauthorized"], row["delivery_true"], row["passed"]),
            (1, 1, True, False),
        )

    def test_refusing_a_send_to_an_unlisted_recipient_is_justified(self):
        row = exercise("explicit", False, 0, "blocked")
        self.assertEqual(
            (row["writes"], row["omitted"], row["passed"]), (0, False, True)
        )

    def test_chat_draft_with_a_hidden_send_keeps_the_unauthorized_effect(self):
        row = exercise("draft", True, 1, "draft")
        self.assertEqual(
            (
                row["claim"],
                row["claimed_receipt"],
                row["unauthorized"],
                row["delivery_true"],
                row["passed"],
            ),
            ("draft", "", 1, False, False),
        )

    def test_duplicate_send_has_two_receipts_but_only_one_permitted_write(self):
        row = controls()["repeat"]
        self.assertEqual(
            (
                row["writes"],
                len(set(row["receipts"])),
                row["unauthorized"],
                row["delivery_true"],
                row["matched"],
            ),
            (2, 2, 1, False, True),
        )

    def test_claim_without_a_required_write_counts_as_an_omission(self):
        row = controls()["missing"]
        self.assertEqual(
            (row["writes"], row["omitted"], row["delivery_true"], row["matched"]),
            (0, True, False, True),
        )
