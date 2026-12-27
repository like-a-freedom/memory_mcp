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

    def test_short_page_reveals_only_stale_value_while_another_query_finds_update(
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
        first, row = measurements(case, wire)
        self.assertEqual(
            (first["stale"], first["unsupported"], row["new_unsupported"]), (0, 0, 1)
        )
        self.assertEqual((row["choice"], row["calls"]), ("page", 2))
        self.assertEqual(row["cursor"], "source")
        self.assertEqual(row["unsupported"], 1)
        self.assertEqual(row["probe_complete"], 1)

    def test_paging_past_a_visible_assignment_still_misses_an_off_topic_revision(self):
        texts = ["North trail crew " + LINK + " " + VALUE]
        texts.extend(f"North trail crew checked badge {i}." for i in range(7))
        texts.append("North trail closes in winter.")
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
        first, row = measurements(case, wire)
        self.assertEqual(
            (
                first["stale"],
                first["unsupported"],
                row["unsupported"],
                row["new_unsupported"],
            ),
            (1, 1, 1, 0),
        )
        self.assertEqual(
            (row["choice"], row["cursor"], row["calls"], row["probe_complete"]),
            ("page", "source", 2, 1),
        )


class LocalFiles(unittest.TestCase):
    def test_incomplete_measurement_fails_offline_instead_of_contacting_server(self):
        from pathlib import Path
        from tempfile import TemporaryDirectory

        from read_choice.run import replay

        with TemporaryDirectory() as root, self.assertRaises(FileNotFoundError):
            replay(Path(root))

    def test_supplement_covers_both_source_counts_in_both_lengths(self):
        from collections import Counter

        from read_choice.run import schedule

        cases = list(schedule(controls_only=True))
        self.assertEqual(len(cases), 40)
        self.assertEqual(
            Counter((len(c["texts"]), c["long"]) for c in cases),
            {(8, True): 8, (9, True): 8, (8, False): 8, (9, False): 8, (1, False): 8},
        )

    def test_different_binary_version_cannot_start_a_store(self):
        from pathlib import Path
        from tempfile import TemporaryDirectory
        from unittest.mock import patch

        from read_choice.run import run

        with (
            TemporaryDirectory() as root,
            patch(
                "read_choice.run.capture", side_effect=AssertionError("store started")
            ),
            self.assertRaisesRegex(ValueError, "version"),
        ):
            run(Path(root) / "attempt", Path("/bin/echo"))
