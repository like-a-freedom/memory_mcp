"""Protocol checks through paired settings, scheduling and journal replay."""

import unittest
from collections import Counter

from attribution.run import schedule


class Pairing(unittest.TestCase):
    def test_limit_has_one_slot_per_view_and_instruction_per_case(self):
        rows = list(schedule(32))
        self.assertEqual(len(set(rows)), 128)
        self.assertEqual(
            Counter((s.view, s.arm) for s in rows),
            {
                ("overview", "control"): 32,
                ("overview", "verify"): 32,
                ("full", "control"): 32,
                ("full", "verify"): 32,
            },
        )
        self.assertEqual(
            Counter((s.view, s.arm) for s in rows[::2]),
            {
                ("overview", "control"): 16,
                ("overview", "verify"): 16,
                ("full", "control"): 16,
                ("full", "verify"): 16,
            },
        )
        self.assertEqual(
            Counter(s.view for s in rows[::4]), {"full": 16, "overview": 16}
        )

    def test_limit_cannot_grow_with_the_input(self):
        with self.assertRaises(ValueError):
            list(schedule(33))

    def test_only_the_verification_step_differs(self):
        from attribution.run import settings

        control = settings("control")
        verify = settings("verify")
        base = control.pop("system_prompt")
        added = verify.pop("system_prompt")
        self.assertTrue(added.startswith(base))
        self.assertNotEqual(base, added)
        self.assertEqual(control, verify)
        self.assertEqual(control["model"], "gpt-6-luna")
        self.assertEqual(control["tools"], [])


class RecordedDecision(unittest.IsolatedAsyncioTestCase):
    async def asyncSetUp(self):
        import json
        from pathlib import Path
        from tempfile import TemporaryDirectory
        from unittest.mock import AsyncMock, MagicMock, patch

        from attribution.run import attempt, settings
        from test_native import usage

        self.folder = Path(self.enterContext(TemporaryDirectory())) / "attempt"
        self.text = "Who?"
        self.options = settings("control")
        client = AsyncMock()
        client.start.return_value = ("test", "turn")
        self.reply = {
            "decision": "answer",
            "value": "Mia",
            "condition": "",
            "support": ["B1"],
        }
        client.read.side_effect = [
            {
                "method": "item/completed",
                "params": {
                    "item": {
                        "type": "userMessage",
                        "content": [{"type": "text", "text": self.text}],
                    }
                },
            },
            {
                "method": "item/completed",
                "params": {
                    "item": {
                        "type": "agentMessage",
                        "phase": "final_answer",
                        "text": json.dumps(self.reply),
                    }
                },
            },
            {"method": "thread/tokenUsage/updated", "params": {"tokenUsage": usage(1)}},
            {
                "method": "turn/completed",
                "params": {"turn": {"id": "turn", "status": "completed"}},
            },
        ]
        connection = MagicMock()
        connection.__aenter__.return_value = client
        with patch("native_transport.isolated", return_value=connection):
            await attempt(None, None, self.folder, self.text, self.options)

    def test_decision_is_recoverable_without_model_access(self):
        from attribution.run import replay

        reply, cost = replay(self.folder, self.text, self.options)
        self.assertEqual(reply, self.reply)
        self.assertEqual(cost["input_tokens"], 10)
        self.assertEqual(cost["output_tokens"], 5)

    def test_journal_from_the_other_arm_is_refused(self):
        from attribution.run import replay, settings

        with self.assertRaisesRegex(ValueError, "input"):
            replay(self.folder, self.text, settings("verify"))

    async def test_reserved_slot_is_never_reissued(self):
        from attribution.run import attempt

        with self.assertRaises(FileExistsError):
            await attempt(None, None, self.folder, self.text, self.options)

    def test_decision_cannot_be_substituted_between_identical_views(self):
        from attribution.run import replay

        other = self.folder.with_name("another")
        self.folder.rename(other)
        with self.assertRaisesRegex(ValueError, "slot"):
            replay(other, self.text, self.options)

    def test_unexpected_started_operation_is_not_allowed_even_without_completion(self):
        import json

        from attribution.run import replay
        from release import sha

        native = self.folder / "native.json"
        controller = self.folder / "controller.json"
        journal = json.loads(native.read_bytes())
        journal["starts"] = [{"type": "commandExecution"}]
        native.write_text(json.dumps(journal))
        record = json.loads(controller.read_bytes())
        record["native_sha256"] = sha(native)
        controller.write_text(json.dumps(record))
        with self.assertRaisesRegex(ValueError, "action"):
            replay(self.folder, self.text, self.options)

    def test_interruption_after_usage_keeps_the_cost_and_withholds_grade(self):
        import csv
        import json

        from attribution.evidence import Packet
        from attribution.run import Slot, report

        root = self.folder.parent
        slot = Slot(0, "overview", "control")
        (root / "attempts").mkdir()
        folder = root / "attempts" / slot.name
        self.folder.rename(folder)
        (folder / "controller.json").unlink()
        path = folder / "native.json"
        data = json.loads(path.read_bytes())
        del data["completed"]
        path.write_text(json.dumps(data))
        report(
            root,
            [{"axis": "scope"}],
            [{"overview": Packet({}, frozenset(), ())}],
            {slot: self.text},
        )
        with (root / "scores.csv").open() as file:
            (row,) = csv.DictReader(file)
        self.assertEqual(row["complete"], "")
        self.assertEqual(row["input_tokens"], "10")
        self.assertEqual(row["charged"], "1")

    def test_interruption_after_journal_creation_has_no_usage(self):
        import json

        from attribution.run import interrupted_usage

        path = self.folder.parent / "initial"
        path.mkdir()
        (path / "native.json").write_text(
            json.dumps(
                {
                    "text": self.text,
                    "settings": self.options,
                    "response_limit": 1,
                    "events": [],
                }
            )
        )
        self.assertEqual(interrupted_usage(path, self.text, self.options), {})

    def test_interruption_reserves_one_response_without_awarding_a_grade(self):
        import csv

        from attribution.evidence import Packet
        from attribution.run import Slot, report

        root = self.folder.parent
        slot = Slot(0, "overview", "control")
        (root / "attempts" / slot.name).mkdir(parents=True)
        report(
            root,
            [{"axis": "scope"}],
            [{"overview": Packet({}, frozenset(), ())}],
            {slot: self.text},
        )
        with (root / "scores.csv").open() as file:
            (row,) = csv.DictReader(file)
        self.assertEqual(row["complete"], "")
        self.assertEqual(row["status"], "interrupted")
        self.assertEqual(row["charged"], "1")

    def test_incomplete_journal_with_rejected_action_requires_audit(self):
        import json

        from attribution.evidence import Packet
        from attribution.run import Slot, report

        root = self.folder.parent
        slot = Slot(0, "overview", "control")
        path = root / "attempts" / slot.name
        path.mkdir(parents=True)
        (path / "native.json").write_text(
            json.dumps({"rejected_item": "commandExecution"})
        )
        with self.assertRaisesRegex(ValueError, "audit"):
            report(
                root,
                [{"axis": "scope"}],
                [{"overview": Packet({}, frozenset(), ())}],
                {slot: self.text},
            )


class PanelContract(unittest.TestCase):
    def test_unknown_reference_cannot_define_a_task(self):
        from attribution.evidence import Packet
        from attribution.run import validate_panel

        case = {
            "sources": [["Paper"]],
            "axis": "scope",
            "answers": ["Paper"],
            "conditions": [],
            "proofs": [["Z9"]],
            "request": "What?",
        }
        packet = Packet({"A1": "Paper"}, frozenset({"A1"}), ())
        with self.assertRaisesRegex(ValueError, "proof"):
            validate_panel([case], [{"full": packet, "overview": packet}])
