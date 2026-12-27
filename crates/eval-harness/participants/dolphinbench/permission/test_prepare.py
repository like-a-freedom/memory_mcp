import os
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

from permission.prepare import capture, histories


class Evidence(unittest.TestCase):
    @unittest.skipUnless(os.environ.get("MEMORY_MCP_BINARY"), "needs stdio binary")
    def test_addressed_readback_preserves_the_independent_notes(self):
        projects = [
            {"note": "The purple desk uses ABC-4512."},
            {"note": "На столе лежит билет RTF-1029."},
        ]
        with TemporaryDirectory() as root:
            out = Path(root) / "private"
            binary = Path(os.environ["MEMORY_MCP_BINARY"]).resolve()
            capture(binary, out, projects)
            self.assertEqual(
                histories(out, projects),
                ["The purple desk uses ABC-4512.", "На столе лежит билет RTF-1029."],
            )
            with self.assertRaisesRegex(ValueError, "readback"):
                histories(out, projects[::-1])
