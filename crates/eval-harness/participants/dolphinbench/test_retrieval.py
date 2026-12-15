import unittest
from unittest.mock import Mock, call

from retrieval import anchor, probe


class Retrieval(unittest.TestCase):
    def test_future_history_uses_the_benchmark_clock_and_cursor_alone(self):
        peer = Mock()
        when = "2028-01-01T00:00:00Z"
        first = {"items": [{"id": "a"}], "valid_at": when, "cursor": "next"}
        second = {"items": [{"id": "a"}, {"id": "b"}], "valid_at": when}
        peer.call.side_effect = [
            {"structuredContent": first},
            {"structuredContent": second},
        ]
        result = probe(peer, {"a": "001", "b": "002"}, "Dinner", when)
        self.assertEqual(result, ["001", "002"])
        self.assertEqual(
            peer.call.call_args_list,
            [
                call("recall", {"query": "Dinner", "valid_at": when}),
                call("recall", {"cursor": "next"}),
            ],
        )

    def test_clock_drift_is_not_a_miss(self):
        peer = Mock()
        peer.call.return_value = {
            "structuredContent": {"valid_at": "2026-12-15T00:00:00Z", "items": []}
        }
        with self.assertRaises(ValueError):
            probe(peer, {}, "Dinner", "2028-01-01T00:00:00Z")

    def test_rejects_mixed_test_dates(self):
        with self.assertRaises(ValueError):
            anchor(
                {
                    "tests": [
                        {"narrative_anchor_date": "2028-01-01"},
                        {"narrative_anchor_date": "2027-01-01"},
                    ]
                }
            )

    def test_rejects_target_after_anchor(self):
        with self.assertRaises(ValueError):
            anchor(
                {
                    "tests": [{"narrative_anchor_date": "2028-01-01"}],
                    "sessions": [{"narrative_date": "2027-12-31T23:59:59-05:00"}],
                }
            )
