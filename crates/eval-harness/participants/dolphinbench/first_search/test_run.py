"""Integration tests of frozen input and output contracts."""

import json
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory


class Frozen(unittest.TestCase):
    def test_modified_capture_stops_replay_before_grading(self):
        from first_search.run import run

        with TemporaryDirectory() as root:
            out = Path(root)
            (out / "evidence.json").write_text("[]")
            (out / "manifest.json").write_text(json.dumps({"evidence": "old"}))
            with self.assertRaisesRegex(ValueError, "drift"):
                run(out)
            self.assertFalse((out / "pairs.csv").exists())
