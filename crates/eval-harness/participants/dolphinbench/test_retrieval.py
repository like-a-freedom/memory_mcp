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

    def test_short_result_retries_once_on_original_snapshot(self):
        peer = Mock()
        when = "2028-01-01T00:00:00Z"
        page = {"items": [{"id": "a"}], "valid_at": when, "snapshot": "pin"}
        peer.call.side_effect = [
            {"structuredContent": page},
            {"structuredContent": {**page, "cursor": "more"}},
            {"structuredContent": {**page, "items": [{"id": "b"}]}},
        ]
        hits = probe(peer, {"a": "001", "b": "002"}, "Dinner", when, retry_partial=True)
        self.assertEqual(hits, ["001", "002"])
        self.assertEqual(
            peer.call.call_args_list,
            [
                call("recall", {"query": "Dinner", "valid_at": when}),
                call(
                    "recall",
                    {"query": "Dinner", "snapshot": "pin", "include_partial": True},
                ),
                call("recall", {"cursor": "more"}),
            ],
        )

    def test_retry_rejects_replaced_strict_prefix(self):
        peer = Mock()
        when = "2028-01-01T00:00:00Z"
        page = {"valid_at": when, "snapshot": "pin"}
        peer.call.side_effect = [
            {"structuredContent": {**page, "items": [{"id": key}]}}
            for key in ("a", "b")
        ]
        with self.assertRaisesRegex(ValueError, "prefix"):
            probe(peer, {"a": "001", "b": "002"}, "Dinner", when, retry_partial=True)

    def test_empty_query_results_do_not_retry(self):
        peer = Mock()
        when = "2028-01-01T00:00:00Z"
        peer.call.return_value = {"structuredContent": {"valid_at": when, "items": []}}
        self.assertEqual(probe(peer, {}, "Dinner", when, retry_partial=True), [])
        peer.call.assert_called_once()

    def test_receipt_hashes_the_panel_actually_read(self):
        import hashlib
        from contextlib import nullcontext
        from pathlib import Path
        from tempfile import TemporaryDirectory
        from unittest.mock import patch

        from retrieval import replay

        original = b"case,query\nmorgan-1,Dinner\n"
        persona = {
            "sessions": [{"id": "001", "narrative_date": "2027-01-01T00:00:00Z"}],
            "tests": [{"narrative_anchor_date": "2028-01-01"}],
            "facts": {1: {"source_session_ids": ["001"]}},
        }
        with TemporaryDirectory() as root:
            store = Path(root)
            panel = store / "panel.csv"
            panel.write_bytes(original)
            (store / "mapping.json").write_text('{"a":"001"}')
            (store / "freeze.json").write_text('{"stored":1,"files":{}}')

            def replace_panel(*args, **kwargs):
                panel.with_suffix(".tmp").write_text("case,query\nmorgan-1,Lunch\n")
                panel.with_suffix(".tmp").replace(panel)
                return ["001"]

            with (
                patch("retrieval.verify", return_value={"morgan": persona}),
                patch("retrieval.clone", return_value=nullcontext((Mock(), 0))),
                patch("retrieval.probe", side_effect=replace_panel),
            ):
                result = replay(Path(__file__), store, panel, "morgan")
            self.assertEqual(result["panel"], hashlib.sha256(original).hexdigest())

    def test_first_page_includes_no_continuations_or_retry(self):
        from retrieval import first_page

        peer = Mock()
        when = "2028-01-01T00:00:00Z"
        page = {
            "items": [{"id": "a"}],
            "valid_at": when,
            "cursor": "next",
            "next_source_offset": 50,
        }
        peer.call.return_value = {"structuredContent": page}
        result = first_page(peer, {"a": "001"}, "Dinner", when, "full", {"002"})
        self.assertIsNone(result["rank"])
        self.assertTrue(result["continued_source"])
        peer.call.assert_called_once_with(
            "recall", {"query": "Dinner", "valid_at": when, "detail": "full"}
        )

    def test_first_page_can_see_beyond_five_without_claiming_a_top_five_hit(self):
        from retrieval import first_page

        peer = Mock()
        when = "2028-01-01T00:00:00Z"
        mapping = {str(i): str(i) for i in range(6)}
        peer.call.return_value = {
            "structuredContent": {
                "valid_at": when,
                "items": [{"id": key} for key in mapping],
            }
        }
        result = first_page(peer, mapping, "Dinner", when, "standard", {"5"})
        self.assertEqual(result["first_page_rank"], 6)
        self.assertIsNone(result["rank"])
        self.assertEqual(result["sources"], 6)
