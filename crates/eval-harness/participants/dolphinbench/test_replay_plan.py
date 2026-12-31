"""Offline controller replay across server release changes."""

import json
import sys
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

from action_choice_live import main, plan
from checkpoint import inventory
from release import PIN


class ReplayPlan(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(TemporaryDirectory())).resolve()
        self.binary = self.root / "memory_mcp"
        self.binary.write_bytes(b"registered server")
        cli = self.root / "codex"
        cli.write_bytes(b"registered actor")
        db = self.root / "db"
        db.mkdir()
        (db / "fixture").write_bytes(b"history")

        self.version = "3.5.0"
        self.enterContext(patch("subprocess.check_output", side_effect=self.identity))
        self.enterContext(
            patch("action_choice_live.isolated_env", return_value=(cli, None))
        )
        self.enterContext(patch.object(sys, "path", sys.path.copy()))
        self.enterContext(
            patch.object(
                sys,
                "argv",
                [
                    "action_choice_live",
                    "--replay",
                    "--binary",
                    str(self.binary),
                    "--output",
                    str(self.root),
                ],
            )
        )
        self.replay = self.enterContext(patch("action_choice_live.replay"))
        with patch("replay_evidence.workspace_version", return_value=self.version):
            self.design = plan(self.binary, cli)
        self.enterContext(
            patch("replay_evidence.workspace_version", return_value="3.42.1")
        )
        self.design.update(files=inventory(db), ids=["source"], tools=[])
        for name in ("ids", "tools"):
            (self.root / f"{name}.json").write_text(json.dumps(self.design[name]))

    def identity(self, command, **_):
        if command[0] == "git":
            return PIN["commit"] if "rev-parse" in command else ""
        self.assertEqual(command, [self.binary, "--version"])
        return f"memory_mcp {self.version}"

    def save_plan(self):
        (self.root / "plan.json").write_text(json.dumps(self.design))

    def test_original_plan_without_a_version_reaches_offline_replay(self):
        del self.design["server_version"]
        self.save_plan()
        main()
        self.replay.assert_called_once_with(self.root, {})

    def test_versioned_plan_replays_against_its_registered_release(self):
        self.save_plan()
        main()
        self.replay.assert_called_once_with(self.root, {})

    def test_replay_rejects_a_replacement_with_the_same_version(self):
        self.save_plan()
        self.binary.write_bytes(b"different server")
        with self.assertRaisesRegex(ValueError, "Unexpected server binary"):
            main()
        self.replay.assert_not_called()

    def test_replay_rejects_a_changed_release_in_the_manifest(self):
        self.design["server_version"] = "3.6.1"
        self.save_plan()
        with self.assertRaisesRegex(ValueError, "Unexpected server version"):
            main()
        self.replay.assert_not_called()

    def test_historical_replay_still_checks_the_controller_inputs(self):
        del self.design["server_version"]
        self.design["scripts"]["replay_evidence.py"] = "changed"
        self.save_plan()
        with self.assertRaisesRegex(ValueError, "Non-transport scripts changed"):
            main()
        self.replay.assert_not_called()
