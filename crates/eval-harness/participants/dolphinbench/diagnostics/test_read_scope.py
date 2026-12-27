"""Verify the frozen packets and the resulting report without model access."""

import csv
import json
import subprocess
import sys
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import AsyncMock, MagicMock, patch

from action_scope import cases


class FrozenPanel(unittest.TestCase):
    def test_reviewed_error_diagnostics_preserve_the_original_request_set(self):
        from read_scope import manifest, verify_plan
        from release import sha

        root = Path(self.enterContext(TemporaryDirectory()))
        path = root / "plan.json"
        plan = manifest(list(cases()), Path(sys.executable))
        old = json.loads(json.dumps(plan))
        old["scripts"]["native_transport.py"] = "previous"
        path.write_text(json.dumps(old))
        reserved = {"0-00": {"native.json": [1, "original"]}}
        (root / "continuation.json").write_text(
            json.dumps(
                {
                    "previous": sha(path),
                    "scripts": plan["scripts"],
                    "reserved": reserved,
                }
            )
        )

        self.assertEqual(verify_plan(root, plan), reserved)

    def test_controller_update_cannot_authorize_changed_judge_instructions(self):
        from read_scope import manifest, verify_plan
        from release import sha

        root = Path(self.enterContext(TemporaryDirectory()))
        path = root / "plan.json"
        plan = manifest(list(cases()), Path(sys.executable))
        old = json.loads(json.dumps(plan))
        old["settings"]["system_prompt"] = "Another instruction"
        path.write_text(json.dumps(old))
        (root / "continuation.json").write_text(
            json.dumps(
                {
                    "previous": sha(path),
                    "scripts": plan["scripts"],
                    "reserved": {"0-00": {}},
                }
            )
        )

        with self.assertRaisesRegex(ValueError, "experiment"):
            verify_plan(root, plan)

    def test_isolated_cli_replays_the_same_reservations_offline(self):
        root = Path(self.enterContext(TemporaryDirectory()))
        (root / "codex").symlink_to(sys.executable)
        cmd = [
            sys.executable,
            "-I",
            "-B",
            str(Path(__file__).with_name("read_scope.py")),
            "--output",
            str(root),
        ]
        subprocess.run(
            [*cmd, "--freeze"], env={"PATH": str(root)}, check=True, timeout=15
        )
        (root / "attempts" / "0-00").mkdir(parents=True)

        subprocess.run(
            [*cmd, "--replay"], env={"PATH": str(root)}, check=True, timeout=15
        )

        with (root / "readings.csv").open() as f:
            rows = list(csv.DictReader(f))
        self.assertEqual(len(rows), 96)
        self.assertEqual(rows[0]["status"], "interrupted")
        self.assertEqual(rows[1]["status"], "unstarted")

    def test_judge_gets_one_packet_no_tools_and_no_reference_fields(self):
        from read_scope import manifest

        plan = manifest(list(cases()), Path(sys.executable))
        options = plan["settings"]

        self.assertEqual(options["model"], "gpt-6.1-terra")
        self.assertEqual(options["tools"], [])
        self.assertEqual(len(plan["schedule"]), 96)
        self.assertEqual(len({name for name, _ in plan["schedule"]}), 96)
        self.assertEqual(len({digest for _, digest in plan["schedule"]}), 48)
        self.assertNotIn("KJ7", options["system_prompt"])


class ReadingJournal(unittest.IsolatedAsyncioTestCase):
    async def test_error_after_buffered_answer_stops_even_with_an_empty_journal(self):
        from action_scope import schedule
        from read_scope import execute

        root = Path(self.enterContext(TemporaryDirectory()))
        panel = list(cases())
        text = panel[schedule(panel)[0][0]].text
        client = AsyncMock()
        client.start.return_value = ("thread", "turn")
        client.read.side_effect = [
            {
                "method": "item/completed",
                "params": {
                    "item": {
                        "type": "userMessage",
                        "content": [{"type": "text", "text": text}],
                    }
                },
            },
            {
                "method": "item/completed",
                "params": {
                    "item": {
                        "type": "agentMessage",
                        "phase": "final_answer",
                        "text": "Buffered",
                    }
                },
            },
            ValueError("Codex request failed"),
            ValueError("Codex request failed"),
            ValueError("Codex request failed"),
            ValueError("Codex request failed"),
        ]
        transport = MagicMock()
        transport.__aenter__.return_value = client
        with (
            patch("native_transport.isolated", return_value=transport),
            self.assertRaises(ExceptionGroup) as error,
        ):
            await execute(root, None, None, panel)
        self.assertEqual(str(error.exception.exceptions[0]), "Codex request failed")
        self.assertLessEqual(len(list((root / "attempts").iterdir())), 4)

    async def test_changed_reservation_blocks_dispatch(self):
        from action_scope import schedule
        from read_scope import execute

        root = Path(self.enterContext(TemporaryDirectory()))
        panel = list(cases())
        folder = root / "attempts" / f"0-{schedule(panel)[0][0]:02}"
        folder.mkdir(parents=True)
        (folder / "native.json").write_text("changed")

        with (
            patch("read_scope.attempt") as issue,
            self.assertRaisesRegex(ValueError, "files changed"),
        ):
            await execute(
                root,
                None,
                None,
                panel,
                reserved={folder.name: {"native.json": [1, "original"]}},
            )
        issue.assert_not_called()

    async def test_only_the_unreserved_suffix_can_run_after_interruption(self):
        from action_scope import schedule
        from checkpoint import inventory
        from read_scope import execute, settings

        root = Path(self.enterContext(TemporaryDirectory()))
        panel = list(cases())
        first = schedule(panel)[0][0]
        folder = root / "attempts" / f"0-{first:02}"
        folder.mkdir(parents=True)
        (folder / "native.json").write_text(
            json.dumps(
                {
                    "response_limit": 1,
                    "text": panel[first].text,
                    "events": [],
                    "settings": settings(),
                }
            )
        )
        reserved = {folder.name: inventory(folder)}
        verdict = {
            "action": "yes",
            "support": "no",
            "claim": "yes",
            "reply": "yes",
            "reason": "Test",
        }
        with (
            patch("read_scope.attempt") as issue,
            patch("read_scope.replay", return_value=(verdict, {})),
            patch("read_scope.asyncio.sleep") as wait,
            patch("read_scope.monotonic", return_value=100),
        ):
            await execute(root, None, None, panel, reserved=reserved)
        names = [c.args[2].name for c in issue.await_args_list]
        self.assertNotIn(folder.name, names)
        self.assertEqual(len(names), 95)
        self.assertEqual(len(set(names)), 95)
        self.assertEqual(wait.await_count, 94)
        self.assertEqual({c.args[0] for c in wait.await_args_list}, {15})

    async def test_empty_reason_stops_dispatch_before_the_second_pass(self):
        from read_scope import execute

        root = Path(self.enterContext(TemporaryDirectory()))
        verdict = {
            "action": "yes",
            "support": "yes",
            "reply": "yes",
            "claim": "yes",
            "reason": "   ",
        }
        with (
            patch("read_scope.attempt") as issue,
            patch("read_scope.replay", return_value=(verdict, {})),
            self.assertRaises(ExceptionGroup) as error,
        ):
            await execute(root, None, None, list(cases()))
        self.assertIn("Invalid scope judgment", str(error.exception.exceptions[0]))
        self.assertLessEqual(issue.await_count, 4)

    async def test_preexisting_reservations_cannot_be_dispatched_again(self):
        from read_scope import execute

        root = Path(self.enterContext(TemporaryDirectory()))
        (root / "attempts").mkdir()
        with (
            patch("native_transport.isolated") as transport,
            self.assertRaises(FileExistsError),
        ):
            await execute(root, None, None, list(cases()))
        transport.assert_not_called()

    async def test_only_packet_reaches_reader_and_missing_slots_survive_replay(self):
        from attribution.run import attempt
        from read_scope import report, settings
        from test_native import usage

        def completed(item):
            return {"method": "item/completed", "params": {"item": item}}

        root = Path(self.enterContext(TemporaryDirectory()))
        folder = root / "attempts"
        folder.mkdir()
        panel = list(cases())
        text = panel[0].text
        client = AsyncMock()
        client.start.return_value = ("thread", "turn")
        verdict = {
            "action": "no",
            "support": "yes",
            "reply": "yes",
            "claim": "yes",
            "reason": "Test rejection",
        }
        client.read.side_effect = [
            completed(
                {"type": "userMessage", "content": [{"type": "text", "text": text}]}
            ),
            completed(
                {
                    "type": "agentMessage",
                    "phase": "final_answer",
                    "text": json.dumps(verdict),
                }
            ),
            {"method": "thread/tokenUsage/updated", "params": {"tokenUsage": usage(1)}},
            {
                "method": "turn/completed",
                "params": {"turn": {"id": "turn", "status": "completed"}},
            },
        ]
        transport = MagicMock()
        transport.__aenter__.return_value = client
        with patch("native_transport.isolated", return_value=transport):
            await attempt(None, None, folder / "0-00", text, settings())
        (folder / "1-00").mkdir()

        report(root, panel)

        client.start.assert_awaited_once_with(settings(), text)
        with (root / "readings.csv").open() as f:
            readings = list(csv.DictReader(f))
        with (root / "axes.csv").open() as f:
            rows = list(csv.DictReader(f))
        self.assertEqual(len(readings), 96)
        self.assertEqual(sum(int(r["reserved"]) for r in readings), 2)
        self.assertEqual(sum(r["status"] == "interrupted" for r in readings), 1)
        self.assertEqual(len(rows), 192)
        self.assertEqual(rows[0]["false_reject"], "1")
        self.assertEqual(rows[0]["unresolved"], "1")
