"""Integration checks with a real, disposable stdio server."""

import os
import unittest
from pathlib import Path

BINARY = os.environ.get("MEMORY_MCP_BINARY")


@unittest.skipUnless(BINARY, "Set MEMORY_MCP_BINARY for the public readback test")
class SourceReadback(unittest.TestCase):
    def test_partial_clause_never_supplies_a_complete_citation(self):
        from attribution.evidence import capture, packets

        sources = [
            ["Только макет.", "Синий " * 64 + "утверждён."],
            ["Карточка склада."],
        ]
        archive = capture(Path(BINARY).resolve(), sources)
        views = packets(sources, archive)
        self.assertEqual(views["overview"].visible, {"A1", "B1"})
        self.assertEqual(views["overview"].texts["A2"], sources[0][1][:286])
        self.assertEqual(views["full"].visible, {"A1", "A2", "B1"})
        self.assertEqual(views["full"].texts["A2"], sources[0][1])


class Replay(unittest.TestCase):
    def setUp(self):
        page = {
            "start_index": 0,
            "source_offset": 0,
            "valid_at": "v",
            "known_at": "k",
            "snapshot": "S",
            "items": [{"id": "abc", "content": "start"}],
        }
        self.archive = {
            "receipts": [{"id": "abc", "status": "stored", "index": 0}],
            "overview": [
                {
                    "structuredContent": {
                        **page,
                        "items": [{"id": "abc", "content": "start" + " " * 295}],
                    }
                }
            ],
            "full": [
                {
                    "structuredContent": {
                        **page,
                        "items": [
                            {"id": "abc", "content": "start" + " " * 295 + "\nfinish"}
                        ],
                    }
                }
            ],
        }

    def test_cannot_compare_different_snapshots(self):
        from attribution.evidence import packets

        self.archive["full"][0]["structuredContent"]["snapshot"] = "other"
        with self.assertRaisesRegex(ValueError, "snapshot"):
            packets([["start" + " " * 295, "finish"]], self.archive)

    def test_cannot_move_a_valid_prefix_to_a_different_offset(self):
        from attribution.evidence import packets

        self.archive["overview"][0]["structuredContent"]["items"][0][
            "preview_offset"
        ] = 6
        with self.assertRaisesRegex(ValueError, "fragment"):
            packets([["start" + " " * 295, "finish"]], self.archive)

    def test_incomplete_page_chain_is_not_a_valid_preview(self):
        from attribution.evidence import packets

        self.archive["overview"][0]["structuredContent"]["cursor"] = "pending"
        with self.assertRaisesRegex(ValueError, "page"):
            packets([["start" + " " * 295, "finish"]], self.archive)

    def test_only_visible_material_and_request_reach_the_reader(self):
        from attribution.evidence import packets

        preview = packets([["start" + " " * 295, "finish"]], self.archive)["overview"]
        self.assertEqual(
            preview.request("Which one?"),
            {
                "request": "Which one?",
                "evidence": {"A1": "start" + " " * 295},
                "truncated_sources": ["A"],
            },
        )

    def test_full_source_substituted_for_overview_is_rejected(self):
        from attribution.evidence import packets

        for_view = self.archive["full"][0]["structuredContent"]
        for_view["items"][0]["content"] = "x" * 301
        self.archive["overview"] = self.archive["full"]
        with self.assertRaisesRegex(ValueError, "overview"):
            packets([["x" * 301]], self.archive)

    def test_bad_position_is_not_accepted_as_an_opening(self):
        from attribution.evidence import packets

        self.archive["overview"][0]["structuredContent"]["start_index"] = 1
        with self.assertRaisesRegex(ValueError, "page"):
            packets([["start" + " " * 295, "finish"]], self.archive)
