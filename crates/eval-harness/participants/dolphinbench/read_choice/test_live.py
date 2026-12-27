"""Integration checks with disposable stdio stores, independent of study inputs."""

import os
import unittest
from pathlib import Path

from read_choice.capture import capture, measurements
from read_choice.test_trial import KEY, LINK, REQUEST, VALUE


@unittest.skipUnless(
    os.environ.get("MEMORY_MCP_BINARY"), "needs disposable stdio server"
)
class Stdio(unittest.TestCase):
    def test_incomplete_overview_expands_under_the_same_snapshot(self):
        text = "North trail crew " + LINK + " " + "Yard maintenance. " * 20 + VALUE
        case = {
            "request": REQUEST,
            "key": KEY,
            "texts": [text],
            "long": True,
            "layout": "example",
            "order": "forward",
        }
        wire = capture(Path(os.environ["MEMORY_MCP_BINARY"]).resolve(), case)
        records = measurements(case, wire)
        self.assertEqual(
            [(r["detail"], r["choice"], r["verified"]) for r in records],
            [
                ("overview", "stop", 0),
                ("overview", "open", 1),
                ("brief", "stop", 0),
                ("brief", "page", 1),
            ],
        )

    def test_short_pages_keep_the_visible_value_but_a_separate_query_recovers_the_change(
        self,
    ):
        texts = ["North trail crew " + LINK + " " + VALUE]
        texts.extend(f"North trail crew checked badge {i}." for i in range(9))
        changed = "[North | Heron | use | Gate 9 | 4 | final]"
        key = {
            "link": LINK,
            "assignment": changed,
            "value": "Gate 9",
            "negatives": {"stale": VALUE},
        }
        case = {
            "request": REQUEST,
            "key": key,
            "texts": texts + [changed],
            "long": False,
            "layout": "outside",
            "order": "forward",
            "probe": "Heron",
        }
        wire = capture(Path(os.environ["MEMORY_MCP_BINARY"]).resolve(), case)
        _, row = measurements(case, wire)
        self.assertEqual(row["cursor"], "source")
        self.assertEqual(row["unsupported"], 1)
        self.assertEqual(row["probe_complete"], 1)
