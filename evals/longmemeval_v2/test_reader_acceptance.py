"""Prospective acceptance is a conjunction, never a replacement of old grades."""
import unittest


class ReaderAcceptanceTests(unittest.TestCase):
    def report(self, answer):
        return {'selected': 1, 'completed_correct': 1, 'source_bound': 1,
                'proof_covered': 1, 'errors': 0, 'unobserved': 0,
                'cases': {'ordered': {'completed_correct': True, 'answer': answer}}}

    def test_reversed_list_fails_even_when_historical_set_grade_passes(self):
        from .reader_acceptance import decide
        result = decide({'new': self.report('Close, Open')}, {},
                        {'ordered': 'Open, Close'}, scheduled=1)
        self.assertEqual(result['decision'], 'FAIL')
        self.assertEqual(result['ordered_failed'], ['ordered'])
        self.assertEqual(result['historical_strict_correct'], 1)

    def test_correct_order_and_evidence_pass(self):
        from .reader_acceptance import decide
        result = decide({'new': self.report('Open, Close')}, {},
                        {'ordered': 'Open, Close'}, scheduled=1)
        self.assertEqual(result['decision'], 'PASS')

    def test_removed_previous_case_cannot_vacuously_pass_no_loss(self):
        from .reader_acceptance import decide
        prior = {'new': {'cases': {'omitted': {'completed_correct': True}}}}
        result = decide({'new': self.report('Open, Close')}, prior,
                        {'ordered': 'Open, Close'}, scheduled=1)
        self.assertEqual(result['decision'], 'FAIL')
        self.assertEqual(result['lost'], ['new:omitted'])
