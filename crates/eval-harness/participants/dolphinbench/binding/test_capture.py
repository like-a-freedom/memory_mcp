"""Integration checks with a real isolated store and its recorded responses."""

import os
import unittest
from pathlib import Path

from binding.panel import material
from binding.test_panel import first_family


@unittest.skipUnless(os.environ.get("MEMORY_MCP_BINARY"), "requires local server")
class Stdio(unittest.TestCase):
    def test_mirrored_retraction_and_time_bounds_keep_the_same_current_assignment(self):
        from binding.capture import collect, replay

        story, _ = material(first_family(), "withdrawn")
        session = collect(
            Path(os.environ["MEMORY_MCP_BINARY"]).resolve(), story, True, True
        )
        texts, paired = replay(session, story, True, True)
        self.assertEqual(list(texts.values()), story["texts"])
        self.assertEqual(len(paired), 2)
        self.assertEqual([len(path) for path in paired[0]], [1, 2])
        self.assertEqual(paired[1][1][-1]["args"]["query"], "Dock Amber")
        self.assertEqual(len(session["reads"]), 4)

    def test_paginated_register_checks_continuation_under_the_original_window(self):
        from binding.capture import collect, replay

        family = first_family()
        family["margins"] = [
            f"Dock tickets ferries canals background note {i}." for i in range(7)
        ]
        story, _ = material(family, "next")
        session = collect(
            Path(os.environ["MEMORY_MCP_BINARY"]).resolve(), story, False, False
        )
        _, paired = replay(session, story, False, False)
        a, b = paired[0]
        self.assertIn("cursor", a[1]["args"])
        self.assertEqual(b[1]["args"]["query"], "Dock Amber")
        self.assertEqual(a[0], b[0])
        session["reads"].append(session["reads"][0])
        with self.assertRaisesRegex(ValueError, "Extra read"):
            replay(session, story, False, False)
