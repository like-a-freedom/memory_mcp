"""Disposable stdio integration, separate from the registered histories."""

import os
import unittest
from pathlib import Path

from second_read import observe


class Observation(unittest.TestCase):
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
        self.assertIn("cursor", sample["paths"]["stop"][0]["page"])
        self.assertEqual(len(sample["paths"]["cursor"]), 2)
        self.assertIn(
            closing, sample["paths"]["cursor"][1]["page"]["items"][0]["content"]
        )
