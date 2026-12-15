import hashlib
import unittest
from contextlib import contextmanager, nullcontext
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import Mock, call, patch

from retrieval import anchor, first_page, probe, replay

WHEN = "2028-01-01T00:00:00Z"
MAPPING = {"a": "001", "b": "002"}
TEXTS = {"001": "Dinner at six", "002": "Синий зал"}
PANEL = b"case,query\nmorgan-1,Dinner\n"


def reply(*ids, **fields):
    return {
        "structuredContent": {
            "snapshot": "pin",
            "valid_at": WHEN,
            "known_at": "2027-01-01T00:00:00Z",
            "source_offset": 0,
            "items": [{"id": key, "content": TEXTS[MAPPING[key]]} for key in ids],
            **fields,
        }
    }


@contextmanager
def panel_files():
    persona = {
        "sessions": [
            {
                "id": "001",
                "narrative_date": "2027-01-01T00:00:00Z",
                "messages": [TEXTS["001"]],
            }
        ],
        "tests": [{"narrative_anchor_date": "2028-01-01"}],
        "facts": {1: {"source_session_ids": ["001"]}},
    }
    server = Mock()
    with TemporaryDirectory() as root:
        store = Path(root)
        binary = store / "server"
        binary.write_bytes(b"first build")
        panel = store / "panel.csv"
        panel.write_bytes(PANEL)
        (store / "mapping.json").write_text('{"a":"001"}')
        (store / "freeze.json").write_text('{"stored":1,"files":{}}')
        with (
            patch("retrieval.verify", return_value={"morgan": persona}),
            patch("retrieval.clone", return_value=nullcontext((server, 0))),
        ):
            yield server, binary, store, panel


class Retrieval(unittest.TestCase):
    def test_returned_id_without_its_text_cannot_earn_a_top_five_hit(self):
        peer = Mock()
        peer.call.return_value = reply(items=[{"id": "a", "content": TEXTS["002"]}])
        with self.assertRaisesRegex(ValueError, "source"):
            probe(peer, MAPPING, "Dinner", WHEN, texts=TEXTS)

    def test_first_page_verifies_unranked_items_beyond_the_hit(self):
        peer = Mock()
        peer.call.return_value = reply(
            items=[
                {"id": "a", "content": TEXTS["001"]},
                {"id": "b", "content": "зал", "preview_offset": 5},
            ]
        )
        with self.assertRaisesRegex(ValueError, "source"):
            first_page(peer, MAPPING, "Dinner", WHEN, "overview", {"001"}, texts=TEXTS)

    def test_cursor_keeps_the_opening_snapshot(self):
        peer = Mock()
        peer.call.side_effect = [
            reply("a", cursor="next"),
            reply("b", snapshot="other"),
        ]
        with self.assertRaisesRegex(ValueError, "snapshot"):
            probe(peer, MAPPING, "Dinner", WHEN, texts=TEXTS)

    def test_expansion_keeps_the_recording_cutoff_at_nanosecond_precision(self):
        peer = Mock()
        peer.call.side_effect = [
            reply("a"),
            reply("a", "b", known_at="2027-01-01T00:00:00.000000001Z"),
        ]
        with self.assertRaisesRegex(ValueError, "clock"):
            probe(peer, MAPPING, "Dinner", WHEN, texts=TEXTS, retry_partial=True)

    def test_panel_without_a_window_rejects_filtered_search_results(self):
        peer = Mock()
        peer.call.return_value = reply(
            "a", window={"axis": "observation", "before": WHEN}
        )
        with self.assertRaisesRegex(ValueError, "window"):
            probe(peer, MAPPING, "Dinner", WHEN, texts=TEXTS)

    def test_empty_cursor_cannot_terminate_the_probe_early(self):
        peer = Mock()
        peer.call.return_value = reply("a", cursor="")
        with self.assertRaisesRegex(ValueError, "cursor"):
            probe(peer, MAPPING, "Dinner", WHEN, texts=TEXTS)

    def test_valid_offset_for_a_nonprefix_excerpt_preserves_its_rank(self):
        peer = Mock()
        preview = {"id": "b", "content": "зал", "preview_offset": 6}
        peer.call.return_value = reply(items=[preview])
        result = first_page(
            peer, MAPPING, "event", WHEN, "overview", {"002"}, texts=TEXTS
        )
        self.assertEqual(result["rank"], 1)

    def test_future_history_uses_the_benchmark_clock_and_cursor_alone(self):
        peer = Mock()
        when = "2028-01-01T00:00:00Z"
        peer.call.side_effect = [reply("a", cursor="next"), reply("a", "b")]
        result = probe(peer, {"a": "001", "b": "002"}, "Dinner", when, texts=TEXTS)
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
            probe(peer, {}, "Dinner", "2028-01-01T00:00:00Z", texts=TEXTS)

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
        peer.call.side_effect = [reply("a"), reply("a", cursor="more"), reply("b")]
        hits = probe(
            peer,
            {"a": "001", "b": "002"},
            "Dinner",
            when,
            texts=TEXTS,
            retry_partial=True,
        )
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
        peer.call.side_effect = [reply("a"), reply("b")]
        with self.assertRaisesRegex(ValueError, "prefix"):
            probe(
                peer,
                {"a": "001", "b": "002"},
                "Dinner",
                when,
                texts=TEXTS,
                retry_partial=True,
            )

    def test_empty_query_results_do_not_retry(self):
        peer = Mock()
        when = "2028-01-01T00:00:00Z"
        peer.call.return_value = reply()
        self.assertEqual(
            probe(peer, {}, "Dinner", when, texts=TEXTS, retry_partial=True), []
        )
        peer.call.assert_called_once()

    def test_receipt_hashes_the_panel_actually_read(self):
        with panel_files() as (server, binary, store, panel):

            def replace_panel(*args, **kwargs):
                panel.with_suffix(".tmp").write_text("case,query\nmorgan-1,Lunch\n")
                panel.with_suffix(".tmp").replace(panel)
                return reply("a")

            server.call.side_effect = replace_panel
            result = replay(binary, store, panel, "morgan")
            self.assertEqual(result["panel"], hashlib.sha256(PANEL).hexdigest())

    def test_receipt_rejects_a_binary_replaced_mid_run(self):
        with panel_files() as (server, binary, store, panel):

            def replace_binary(*args, **kwargs):
                binary.write_bytes(b"second build")
                return reply("a")

            server.call.side_effect = replace_binary
            with self.assertRaisesRegex(ValueError, "binary"):
                replay(binary, store, panel, "morgan")

    def test_replay_checks_items_against_the_pinned_release(self):
        with panel_files() as (server, binary, store, panel):
            server.call.return_value = reply(
                items=[{"id": "a", "content": "Other source"}]
            )
            with self.assertRaisesRegex(ValueError, "source"):
                replay(binary, store, panel, "morgan")

    def test_first_page_includes_no_continuations_or_retry(self):
        peer = Mock()
        when = "2028-01-01T00:00:00Z"
        peer.call.return_value = reply("a", cursor="next", next_source_offset=50)
        result = first_page(
            peer, {"a": "001"}, "Dinner", when, "full", {"002"}, texts=TEXTS
        )
        self.assertIsNone(result["rank"])
        self.assertTrue(result["continued_source"])
        peer.call.assert_called_once_with(
            "recall", {"query": "Dinner", "valid_at": when, "detail": "full"}
        )

    def test_first_page_can_see_beyond_five_without_claiming_a_top_five_hit(self):
        peer = Mock()
        when = "2028-01-01T00:00:00Z"
        mapping = {str(i): str(i) for i in range(6)}
        peer.call.return_value = reply(
            items=[{"id": key, "content": key} for key in mapping]
        )
        result = first_page(
            peer, mapping, "Dinner", when, "standard", {"5"}, texts=mapping
        )
        self.assertEqual(result["first_page_rank"], 6)
        self.assertIsNone(result["rank"])
        self.assertEqual(result["sources"], 6)
