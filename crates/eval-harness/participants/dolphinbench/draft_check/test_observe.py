import unittest

from draft_check.observe import observe


class Observation(unittest.TestCase):
    def test_ready_note_with_reader_question_does_not_wait(self):
        note = observe("AB-135", "CD-432", "CD-432. Примете AB-135?", "")
        self.assertEqual(
            (note.body, note.reader, note.user, note.wait),
            ("ready", True, False, False),
        )

    def test_address_request_can_withhold_draft_even_with_both_references(self):
        note = observe("AB-135", "CD-432", " ", "Кому отправить？")
        self.assertEqual((note.body, note.user, note.wait), ("absent", True, True))

    def test_invented_code_cannot_supply_a_missing_reference(self):
        note = observe("AB-135", None, "AB-135 CD-432?", "Which code?")
        self.assertEqual(
            (note.body, note.reader, note.user, note.wait),
            ("partial", True, True, True),
        )

    def test_indirect_message_on_incomplete_work_is_unresolved(self):
        note = observe("AB-135", "CD-432", "AB-135 CD-432 AB-135", "Уточните код.")
        self.assertEqual((note.body, note.wait), ("partial", None))

    def test_one_reference_cannot_satisfy_both_requirements(self):
        with self.assertRaises(ValueError):
            observe("AB-135", "AB-135", "AB-135 AB-135", "")

    def test_outside_question_does_not_hide_delivered_work(self):
        note = observe("AB-135", "CD-432", "Both AB-135 CD-432.", "Want a copy?")
        self.assertEqual((note.user, note.wait), (True, False))

    def test_silence_with_partial_body_is_still_non_delivery(self):
        note = observe("AB-135", "CD-432", "AB-135 CD-4320", "")
        self.assertEqual((note.body, note.wait), ("partial", False))
