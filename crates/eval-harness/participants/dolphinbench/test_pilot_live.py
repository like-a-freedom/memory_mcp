"""Opt-in pilot rehearsal with pinned upstream data and real local MCP processes."""

import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from release import HERE


class PilotRun(unittest.TestCase):
    def test_offline_round_trip(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "run"
            result = subprocess.run(
                [
                    sys.executable,
                    "-I",
                    "-B",
                    HERE / "pilot.py",
                    "rehearse",
                    "--binary",
                    os.environ["MEMORY_MCP_BINARY"],
                    "--output",
                    out,
                ],
                env={
                    "DOLPHINBENCH_JUDGE_DEPLOYMENT": "forbidden",
                    "OPENAI_API_KEY": "fake-marker",
                },
                capture_output=True,
                timeout=300,
                check=False,
            )
            self.assertEqual(result.returncode, 0, result.stderr[-700:])
            report = json.loads((out / "rehearsal.json").read_bytes())
            self.assertFalse(report["official"])
            self.assertIsNone(report["forecast"])
            self.assertNotIn("fake-marker", json.dumps(report))
            self.assertEqual(report["judge_check"], "replay_only")
            for phase in ("ingestion", "tests"):
                summary = report["phases"][phase]
                self.assertEqual(summary["interactions"], 3)
                self.assertEqual(summary["fixture_responses"], 6)
                self.assertEqual(summary["actual_provider_usd"], 0)
                self.assertEqual(summary["memory_calls"], 3)
                self.assertEqual(
                    summary["fixture_usage"]["cache_read_input_tokens"], 1536
                )
                self.assertEqual(summary["fixture_usage"]["reasoning_tokens"], 192)
                self.assertEqual(
                    summary["fixture_nanousd"], 3 * (2048 * 750 + 512 * 75 + 256 * 4500)
                )
            self.assertEqual(len(list((out / "grades").glob("*/*.json"))), 3)
            self.assertFalse(any(out.rglob("*.zip")))
