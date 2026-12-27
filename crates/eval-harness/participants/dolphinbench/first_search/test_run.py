"""Integration tests of frozen input and output contracts."""

import json
import unittest
from contextlib import redirect_stdout
from io import StringIO
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

from first_search.run import run
from first_search.search import View


class Frozen(unittest.TestCase):
    def setUp(self):
        root = Path(self.enterContext(TemporaryDirectory()))
        self.out = root / "report"
        self.binary = root / "server"
        self.binary.write_bytes(b"fixture")
        self.enterContext(redirect_stdout(StringIO()))
        self.enterContext(
            patch(
                "first_search.run.subprocess.check_output",
                return_value="memory_mcp 3.5.0",
            )
        )
        self.capture = self.enterContext(
            patch("first_search.run.capture", return_value={"session": "first"})
        )
        empty = View("", ("null" + " " * 252,) * 3, 0, 10, 20, 50)
        self.enterContext(
            patch("first_search.run.verify", return_value=[(empty, empty)] * 2)
        )

    def test_interruption_preserves_completed_session_without_a_verdict(self):
        self.capture.side_effect = [{"session": "first"}, TimeoutError]
        with self.assertRaises(TimeoutError):
            run(self.out, self.binary)
        self.assertEqual(list(self.out.iterdir()), [self.out / "evidence.jsonl"])
        self.assertEqual(
            json.loads((self.out / "evidence.jsonl").read_bytes()), {"session": "first"}
        )

    def test_modified_capture_stops_replay_before_grading(self):
        run(self.out, self.binary)
        evidence = self.out / "evidence.jsonl"
        evidence.write_bytes(b" " + evidence.read_bytes())
        with self.assertRaisesRegex(ValueError, "Frozen experiment drift"):
            run(self.out)
