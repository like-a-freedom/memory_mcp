"""Offline fusion must not change who is eligible to appear in the pool."""

import unittest

from passage_ranking import compare_ranks


class PassageRanking(unittest.TestCase):
    def test_strict_hits_stay_ahead_of_stronger_partial_hits(self):
        items = [{"id": "A"}, {"id": "B", "partial_match": True}]
        self.assertEqual(compare_ranks(items, [0.2, 0.9]), ["A", "B"])

    def test_fusion_can_move_a_stronger_match_within_the_same_tier(self):
        items = [{"id": k} for k in "ABC"]
        self.assertEqual(compare_ranks(items, [0.1, 0.9, 0.3]), ["B", "A", "C"])

    def test_incomplete_embeddings_are_an_error(self):
        with self.assertRaises(ValueError):
            compare_ranks([{"id": "A"}], [])

    def test_numeric_replay_scores_only_after_ranking(self):
        from passage_ranking import measure

        record = {"strict": 3, "scores": [0.1, 0.9, 0.3], "targets": [2]}
        self.assertEqual(measure(record), (2, 1))
