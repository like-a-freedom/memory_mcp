"""Integration checks for collecting a new run without reopening old comparisons."""

import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

from release import sha
from replay_evidence import current_binary, replay_binary


class CurrentServer(unittest.TestCase):
    def setUp(self):
        self.binary = Path(self.enterContext(TemporaryDirectory())) / "server"
        self.binary.write_bytes(b"fixture")
        self.enterContext(
            patch("replay_evidence.workspace_version", return_value="3.42.1")
        )
        self.info = self.enterContext(
            patch(
                "replay_evidence.subprocess.check_output",
                return_value="memory_mcp 3.42.1\n",
            )
        )

    def test_new_capture_records_the_workspace_release_and_the_actual_executable(self):
        with current_binary(self.binary) as build:
            self.assertEqual(
                build, {"server": sha(self.binary), "server_version": "3.42.1"}
            )

    def test_other_release_does_not_enter_capture(self):
        self.info.return_value = "memory_mcp 3.5.0"
        with self.assertRaisesRegex(ValueError, "version"), current_binary(self.binary):
            self.fail("opened a store on an old build")

    def test_another_program_with_the_same_version_is_refused(self):
        self.info.return_value = "memory-agent-eval 3.42.1"
        with self.assertRaisesRegex(ValueError, "version"), current_binary(self.binary):
            self.fail("opened a store with another executable")

    def test_drift_while_collecting_prevents_sealing_results(self):
        with (
            self.assertRaisesRegex(ValueError, "binary changed"),
            current_binary(self.binary),
        ):
            self.binary.write_bytes(b"replacement")

    def test_historical_pair_can_pin_a_different_build_without_launching_it(self):
        self.info.side_effect = AssertionError("offline comparison invoked the server")
        with replay_binary(self.binary) as digest:
            self.assertEqual(digest, sha(self.binary))
