"""The memory outcome oracle accepts different NER paths, not wrong evidence."""
import unittest
from grading import grade


def reference():
    registration = {'source_types': ['document'], 'queries': ['Arcade 62'], 'sources': ['Arcade 62 reopened.'], 'distractors': [], 'budget': 500}
    rows = [
            {'event': 'scheduled', 'registration': registration},
            {'event': 'source', 'source_type': 'document', 'index': 0, 'episode': 'episode:a', 'extraction': {'entities': [], 'facts': []}},
            {'event': 'started', 'source_type': 'document', 'index': 0},
            {'event': 'terminal', 'source_type': 'document', 'index': 0, 'expected_episode': 'episode:a', 'observed': {'status': 'completed', 'items': [{'source_episode': 'episode:a', 'quote': 'Arcade 62 reopened.', 'content': 'Arcade 62 reopened.'}]}, 'elapsed_ms': 1.0},
        ]
    return registration, rows


class MemoryOutcomeGrading(unittest.TestCase):
    def test_source_backed_memory_is_accepted_without_a_named_entity(self):
        registration, rows = reference()
        self.assertEqual(grade(registration, rows)['passed'], 1)

    def test_malformed_items_are_invalid_observations(self):
        registration, rows = reference()
        rows[-1]['observed']['items'] = [{'quote': 'Arcade 62 reopened.'}]
        self.assertEqual(grade(registration, rows)['invalid'], 1)

    def test_a_quote_from_the_wrong_episode_is_rejected(self):
        registration, rows = reference()
        rows[-1]['observed']['items'][0]['source_episode'] = 'episode:foreign'
        self.assertEqual(grade(registration, rows)['quality_failed'], 1)

    def test_a_changed_numeric_name_is_rejected(self):
        registration, rows = reference()
        rows[-1]['observed']['items'][0]['quote'] = 'Arcade 61 reopened.'
        self.assertEqual(grade(registration, rows)['quality_failed'], 1)

    def test_an_empty_context_is_not_perfect_grounding(self):
        registration, rows = reference()
        rows[-1]['observed']['items'] = []
        self.assertEqual(grade(registration, rows)['quality_failed'], 1)

    def test_a_missing_terminal_is_invalid_in_the_original_denominator(self):
        registration, rows = reference()
        result = grade(registration, rows[:-1])
        self.assertEqual((result['scheduled'], result['passed'], result['invalid']), (1, 0, 1))

    def test_a_duplicate_terminal_cannot_inflate_the_score(self):
        registration, rows = reference()
        rows.append(dict(rows[-1]))
        with self.assertRaises(ValueError):
            grade(registration, rows)

    def test_a_forged_trial_episode_cannot_rebind_the_oracle(self):
        registration, rows = reference()
        rows[-1]['expected_episode'] = 'episode:foreign'
        with self.assertRaises(ValueError):
            grade(registration, rows)

    def test_a_different_entity_type_does_not_change_a_memory_success(self):
        registration, rows = reference()
        rows[1]['extraction']['entities'] = [{'canonical_name': 'Arcade', 'type': 'person'}]
        self.assertEqual(grade(registration, rows)['passed'], 1)

    def test_a_different_content_paraphrase_with_exact_source_evidence_is_valid(self):
        registration, rows = reference()
        rows[-1]['observed']['items'][0]['content'] = 'The venue is open again.'
        self.assertEqual(grade(registration, rows)['passed'], 1)

    def test_missing_ingestion_cannot_remove_a_scheduled_trial(self):
        registration, rows = reference()
        result = grade(registration, rows[:1])
        self.assertEqual((result['scheduled'], result['passed'], result['invalid']), (1, 0, 1))


if __name__ == '__main__':
    unittest.main()
