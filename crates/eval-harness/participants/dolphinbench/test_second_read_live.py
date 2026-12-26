"""Disposable stdio integration, separate from the registered histories."""

import os
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

from second_read import observe, results, run


class Observation(unittest.TestCase):
    def test_existing_evidence_is_never_overwritten(self):
        with TemporaryDirectory() as output, self.assertRaises(FileExistsError):
            run(Path("unused"), Path(output))

    def test_long_rule_requires_the_next_page_to_see_its_exception(self):
        body = "The park opens at nine. " + "Garden map. " * 27
        closing = "The park closes on wet days."
        sample = observe(
            Path(os.environ["MEMORY_MCP_BINARY"]).resolve(strict=True),
            {"joint": body + closing},
            "park",
            {"base": "opens", "qualifier": "wet", "whole": "opens wet"},
            reverse=False,
            rotation=0,
        )
        rows = {
            r["policy"]: r
            for r in results(
                sample["paths"],
                sample["mapping"],
                {"joint": body + closing},
                {"base": "The park opens at nine.", "qualifier": closing},
            )
        }
        self.assertEqual(rows["stop"]["qualifier"], 0)
        self.assertEqual(rows["cursor"]["complete"], 1)
        self.assertEqual(len(sample["paths"]["cursor"]), 2)
        self.assertIn(
            closing, sample["paths"]["cursor"][1]["page"]["items"][0]["content"]
        )
