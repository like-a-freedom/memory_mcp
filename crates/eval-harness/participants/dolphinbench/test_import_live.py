"""Opt-in full-release round trip through the real CLI and pinned offline grader."""

import json
import subprocess
import tempfile
import unittest
import zipfile
from pathlib import Path

from import_fixture import fixture
from release import HERE, sha


class FullImport(unittest.TestCase):
    def invoke(self, output, expected):
        result = subprocess.run(
            [
                HERE.parents[3] / "target/debug/memory-agent-eval",
                "import",
                "--suite",
                "dolphinbench",
                "--input",
                self.source,
                "--output",
                output,
            ],
            env={"DOLPHINBENCH_RECEIPT_SHA256": self.pin},
            capture_output=True,
            check=False,
            timeout=620,
        )
        self.assertEqual(result.returncode, expected, result.stderr)
        if expected and output.name != "first":
            self.assertFalse(output.exists())

    def test_round_trip(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            self.source = root / "source"
            self.pin = fixture(self.source)
            first = root / "first"
            self.invoke(first, 0)
            report = json.loads((first / "result.json").read_bytes())
            self.assertEqual(report["controller"]["kind"], "synthetic")
            self.assertEqual(report["passes"], 1)
            self.assertEqual(len(report["rows"]), 600)
            self.assertIsNone(report["verdict"])
            self.invoke(first, 2)
            self.invoke(root / "repeat", 0)
            self.assertEqual(
                (first / "result.json").read_bytes(),
                (root / "repeat/result.json").read_bytes(),
            )
            receipt = self.source / "receipt.json"
            original = receipt.read_bytes()
            receipt.write_bytes(original + b" ")
            self.invoke(root / "changed", 2)
            receipt.write_bytes(original)
            ledger = self.source / "ledger.jsonl"
            original_ledger = ledger.read_bytes()
            ledger.write_bytes(original_ledger + b"\n")
            self.invoke(root / "corrupt-ledger", 2)
            ledger.write_bytes(original_ledger)
            archive = self.source / "submission.zip"
            with zipfile.ZipFile(archive) as source:
                history = source.read("ingestion.json")
                tests = json.loads(source.read("tests.json"))
            del tests["tests"][0]["grading"][1]["messages"]
            with zipfile.ZipFile(archive, "w") as dest:
                dest.writestr("ingestion.json", history)
                dest.writestr("tests.json", json.dumps(tests))
            self.invoke(root / "corrupt-archive", 2)
            # Even a trusted controller cannot replace missing judge evidence.
            updated = json.loads(original)
            updated["archive_sha256"] = sha(archive)
            receipt.write_text(json.dumps(updated))
            self.pin = sha(receipt)
            self.invoke(root / "missing-judge", 2)
