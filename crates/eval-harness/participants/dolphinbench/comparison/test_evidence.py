"""Check both views of the same raw history at the client boundary."""

import json
import os
import unittest
from pathlib import Path


@unittest.skipUnless(os.environ.get("MEMORY_MCP_BINARY"), "requires disposable MCP")
class PairedViews(unittest.TestCase):
    def test_only_eligible_notes_reach_either_page_under_one_byte_budget(self):
        from comparison.evidence import capture, packets

        history = {
            "topic": "Amber lantern",
            "request": "Which colour?",
            "messages": [
                "Amber lantern for the trip is 青.",
                "Choose a spare.",
                "Use gloves.",
                "Handle with care.",
                "Trip is scheduled.",
                "Bring matches.",
            ],
        }
        wire = capture(Path(os.environ["MEMORY_MCP_BINARY"]).resolve(), history)
        views = packets(history, wire)
        ranked, overlap = views["ranked"], views["overlap"]
        self.assertEqual(len(ranked.text.encode()), len(overlap.text.encode()))
        self.assertEqual(ranked.text, overlap.text)
        self.assertEqual(
            json.loads(ranked.text)["records"],
            [
                {
                    "id": "A",
                    "date": "2025-02-01",
                    "text": "Amber lantern for the trip is 青.",
                },
                None,
                None,
            ],
        )
        self.assertEqual((ranked.calls, overlap.calls), (1, 1))


class Scope(unittest.TestCase):
    def setUp(self):
        from comparison.evidence import packets

        self.history = {
            "topic": "Pier ferry",
            "request": "Where?",
            "messages": list("ABCDEF"),
        }
        self.history["messages"][0] = "Pier ferry"
        self.ids = list("123456789")
        notes = [
            {"id": key, "content": text, "observed_at": f"2025-02-0{key}T00:00:00Z"}
            for key, text in zip(self.ids[:6], self.history["messages"], strict=True)
        ]
        self.reference = {
            "snapshot": "s",
            "valid_at": "2025-02-28T00:00:00Z",
            "known_at": "2026-03-01T00:00:00Z",
            "window": {
                "axis": "observation",
                "from": "2025-02-01T00:00:00Z",
                "before": "2025-04-01T00:00:00Z",
                "inferred": False,
            },
            "source_offset": 0,
            "start_index": 0,
            "items": notes + [{"status": "unavailable"}] * 3,
        }
        self.ranked = {**self.reference, "items": notes[:1]}
        self.overlap = {**self.reference}
        request = {
            "snapshot": "s",
            "window": {
                "axis": "observation",
                "from": "2025-02-01T00:00:00Z",
                "before": "2025-04-01T00:00:00Z",
            },
            "detail": "full",
        }
        self.wire = {
            "receipts": [
                {"id": key, "index": i, "status": "stored"}
                for i, key in enumerate(self.ids)
            ],
            "withdrawal": [{"id": "9", "status": "retracted"}],
            "reference": self.reference,
            "searches": {
                "ranked": {
                    "request": {**request, "hints": "Pier ferry"},
                    "pages": [self.ranked],
                    "order": ["1"],
                    "search_us": 4,
                },
                "overlap": {
                    "request": {**request, "ids": self.ids},
                    "pages": [self.overlap],
                    "order": ["1"],
                    "search_us": 5,
                },
            },
        }
        self.views = lambda: packets(self.history, self.wire)

    def test_recording_clock_cannot_change_across_arms(self):
        self.ranked["known_at"] = "2026-03-02T00:00:00Z"
        with self.assertRaisesRegex(ValueError, "clock"):
            self.views()

    def test_incomplete_pagination_invalidates_the_comparison(self):
        self.ranked["cursor"] = "page2"
        with self.assertRaisesRegex(ValueError, "page"):
            self.views()

    def test_lost_eligible_message_invalidates_even_a_non_match(self):
        self.overlap["items"] = [*self.reference["items"]]
        self.overlap["items"][4] = {"status": "unavailable"}
        with self.assertRaisesRegex(ValueError, "visibility"):
            self.views()

    def test_withdrawn_tail_invalidates_even_a_full_top_three(self):
        self.ranked["items"] = self.reference["items"][:3] + [
            {"id": "9", "content": "draft"}
        ]
        with self.assertRaisesRegex(ValueError, "visibility"):
            self.views()

    def test_swapping_two_ranks_cannot_change_the_frozen_view(self):
        self.ranked["items"] = self.reference["items"][:2]
        self.wire["searches"]["ranked"]["order"] = ["2", "1"]
        with self.assertRaisesRegex(ValueError, "order"):
            self.views()

    def test_record_budget_counts_utf8_bytes(self):
        message = "Pier ferry " + "杉" * 85
        self.history["messages"][0] = message
        self.reference["items"][0]["content"] = message
        with self.assertRaisesRegex(ValueError, "budget"):
            self.views()

    def test_returned_distractors_use_the_same_three_slots(self):
        self.ranked["items"] = list(reversed(self.reference["items"][:5]))
        self.wire["searches"]["ranked"]["order"] = ["5", "4", "3", "2", "1"]
        views = self.views()
        self.assertEqual(views["ranked"].visible, "EDC")
        self.assertEqual(views["overlap"].visible, "A")
        self.assertEqual(
            len(views["ranked"].text.encode()), len(views["overlap"].text.encode())
        )
        self.assertGreater(views["ranked"].record_bytes, views["overlap"].record_bytes)

    def test_declined_window_cannot_be_substituted_on_both_reads(self):
        self.reference["window"]["inferred"] = True
        with self.assertRaisesRegex(ValueError, "window"):
            self.views()

    def test_record_timestamp_changed_on_an_otherwise_identical_note_stops_replay(self):
        self.ranked["items"] = [
            {**self.ranked["items"][0], "recorded_at": "2027-01-01T10:00:00Z"}
        ]
        with self.assertRaisesRegex(ValueError, "metadata"):
            self.views()

    def test_request_from_a_different_topic_invalidates_unchanged_results(self):
        self.wire["searches"]["ranked"]["request"]["hints"] = "Unrelated"
        with self.assertRaisesRegex(ValueError, "request"):
            self.views()

    def test_inferred_window_cannot_replace_the_explicit_window_on_one_arm(self):
        self.ranked["window"] = {**self.reference["window"], "inferred": True}
        with self.assertRaisesRegex(ValueError, "window"):
            self.views()
