"""Integration checks with disposable authored material and reports."""

import hashlib
import json
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

from draft_check.run import run
from draft_check.test_report import KEY, LETTER


class Panel(unittest.TestCase):
    def setUp(self):
        folder = TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.out = self.root / "reports"
        for block in ("a", "b"):
            letters = [
                dict(LETTER, id=f"{block}{i:02}", language="en" if i <= 12 else "ru")
                for i in range(1, 25)
            ]
            keys = {r["id"]: KEY for r in letters}
            self.write("letters-" + block, letters)
            self.write("intent-" + block, keys)

    def write(self, name, data):
        path = self.root / (name + ".json")
        path.write_text(json.dumps(data))
        with (self.root / "inputs.sha256").open("w") as f:
            for entry in self.root.glob("*.json"):
                f.write(
                    hashlib.sha256(entry.read_bytes()).hexdigest()
                    + "  "
                    + entry.name
                    + "\n"
                )

    def test_decision_requires_two_complete_blocks_and_independent_effect_panel(self):
        decision = run(self.root, self.out)
        self.assertTrue(decision["eligible"])
        self.assertTrue(decision["effects_ok"])
        report = json.loads((self.out / "decision.json").read_bytes())
        self.assertEqual(len(report["pairs"]), 48)
        self.assertEqual(len(report["effects"]), 8)
        self.assertEqual(report["study"], decision["study"])

    def test_changed_author_material_stops_before_creating_a_report(self):
        path = self.root / "letters-b.json"
        path.write_bytes(path.read_bytes() + b" ")
        with self.assertRaisesRegex(ValueError, "digest"):
            run(self.root, self.out)
        self.assertFalse(self.out.exists())

    def test_one_improving_block_does_not_replace_replication(self):
        letters = json.loads((self.root / "letters-b.json").read_bytes())
        self.write("letters-b", [dict(r, outcome="draft") for r in letters])
        result = run(self.root, self.out)
        self.assertTrue(result["blocks"]["a"]["eligible"])
        self.assertFalse(result["eligible"])

    def test_replay_preserves_a_disagreeing_report_and_fails(self):
        run(self.root, self.out)
        decision = self.out / "decision.json"
        decision.write_bytes(b"{}")
        with self.assertRaisesRegex(ValueError, "drift"):
            run(self.root, self.out)
        self.assertEqual(decision.read_bytes(), b"{}")

    def test_signed_short_block_with_matching_keys_is_incomplete(self):
        self.write("letters-b", [dict(LETTER, id="b01")])
        self.write("intent-b", {"b01": KEY})
        with self.assertRaisesRegex(ValueError, "block"):
            run(self.root, self.out)

    def test_decision_is_traced_to_weak_labels_and_exact_manifest(self):
        result = run(self.root, self.out)
        digest = hashlib.sha256((self.root / "inputs.sha256").read_bytes()).hexdigest()
        self.assertEqual(result["study"]["manifest_sha256"], digest)
        self.assertEqual(result["study"]["label_trust"], "weak")
        self.assertEqual(result["study"]["selection"], "all")
