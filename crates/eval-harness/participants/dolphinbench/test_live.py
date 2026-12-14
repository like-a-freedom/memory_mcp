"""Private, synthetic-only integration checks with the pinned upstream Runner."""

import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from checkpoint import clone, inventory, observe
from harness.runner import ROOT, Runner
from participant import Participant
from release import sha, verify

BINARY = Path(os.environ["MEMORY_MCP_BINARY"])
SENTINEL = "PRIVATE-RUBRIC-782"


def fixture():
    data = {}
    for persona, old, new in [("morgan", "blue", "red"), ("alex", "green", "gold")]:
        prompts = [f"Atlas uses {old}.", f"Correction. Atlas uses {new}.", "No action."]
        history = [
            {
                "id": i,
                "messages": [prompt],
                "narrative_date": f"2026-03-0{i}",
                "mock_state": {},
            }
            for i, prompt in enumerate(prompts, 1)
        ]
        tests = []
        for i, prompt in enumerate(
            ["Send the corrected Atlas color.", "Check Atlas."], 1
        ):
            assertion = {
                "type": "field_equals",
                "tool": "send_sms",
                "path": "args.body",
                "value": new,
                "check_id": "color",
                "action_id": "send",
            }
            tests.append(
                {
                    "id": i,
                    "test": prompt,
                    "narrative_anchor_date": "2026-04-04",
                    "mock_state": {},
                    "private": SENTINEL,
                    "grade": {
                        "type": "tool_trace",
                        "config": {"check_version": 2, "assertions": [assertion]},
                    },
                }
            )
        data[persona] = {"sessions": history, "tests": tests}
    return data


def runner(root):
    data = fixture()
    adapter = Participant(root, BINARY, data)
    return Runner(data, root, adapter, identity=adapter.identity())


def read(path):
    return json.loads(path.read_bytes())


class Live(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        verify(ROOT)
        subprocess.run(
            [sys.executable, "-m", "construction.validate_release"],
            cwd=ROOT,
            check=True,
            timeout=180,
        )

    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name).resolve()
        self.run1 = runner(self.root)
        self.addCleanup(self.run1.adapter.close)

    def test_interruption(self):
        with (
            patch("harness.runner.save", side_effect=self.interrupt),
            self.assertRaises(InterruptedError),
        ):
            self.run1.ingest()
        self.run1.adapter.close()
        self.assertTrue(
            read(self.root / "private/ingestion/morgan/000001/controller.json")[
                "receipts"
            ]
        )
        with self.assertRaisesRegex(ValueError, "Uncertain interaction"):
            runner(self.root).ingest()

    @staticmethod
    def interrupt(path, value):
        from harness.durable_json import save_json

        if path.suffix == ".returned":
            raise InterruptedError()
        save_json(path, value)

    def test_lifecycle(self):
        root = self.root
        self.run1.ingest()
        subprocess.run(
            [sys.executable, __file__, "evaluate", str(root)], check=True, timeout=180
        )
        resumed = runner(root)
        receipts = {p: read(root / f"checkpoints/{p}.json") for p in fixture()}
        with self.assertRaises(ValueError):
            resumed.adapter.verify_checkpoint("alex", receipts["morgan"])
        for persona, receipt in receipts.items():
            base = root / "frozen" / persona / "db"
            self.assertEqual(len(receipt["ids"]), 2)
            print(
                persona,
                sum(v[0] for v in receipt["files"].values()),
                "bytes",
                len(receipt["observations"]),
                "observations",
                flush=True,
            )
            self.assertEqual(
                len(read(root / "apps" / persona / "ingestion/state.json")["sms_log"]),
                2,
            )
            log = root / "private/ingestion" / persona / "000001/calls.jsonl"
            self.assertEqual(len(log.read_text().splitlines()), 2)
            self.assertEqual(
                read(log.parent / "controller.json")["receipts"][1]["status"],
                "rejected",
            )
            self.assertEqual(
                read(log.parent.parent / "000003/controller.json")["receipts"], []
            )
            for i in ("001", "002"):
                evidence = read(root / "tests" / persona / f"{i}.json")["row"]
                self.assertEqual(len(evidence["app_calls"]), int(i == "001"))
                self.assertEqual(
                    read(root / "grades" / persona / f"{i}.json")["checks"][0][
                        "passed"
                    ],
                    i == "001",
                )
            with clone(BINARY, base, receipt["files"]) as (server, _ms):
                denied = server.rpc(
                    "tools/call",
                    {"name": "remember", "arguments": {"items": [{"content": "bad"}]}},
                )
                self.assertEqual(denied["error"]["code"], -32602)
                for source in receipt["ids"]:
                    self.assertEqual(
                        observe(
                            source,
                            server.call("recall", {"ids": [source]})[
                                "structuredContent"
                            ],
                        ),
                        "complete",
                    )
                foreign = receipts["alex" if persona == "morgan" else "morgan"]["ids"][
                    0
                ]
                self.assertEqual(
                    observe(
                        foreign,
                        server.call("recall", {"ids": [foreign]})["structuredContent"],
                    ),
                    "unavailable",
                )
            for spec in reversed(resumed.release[persona]["tests"]):
                key = str(spec["id"]).zfill(3)
                original = read(root / "tests" / persona / f"{key}.json")["row"]
                from harness.adapter import Interaction

                apps = resumed._apps("tests", persona, key, spec)
                request = Interaction(
                    persona,
                    "tests",
                    key,
                    spec["test"],
                    spec["narrative_anchor_date"],
                    apps,
                    root,
                )
                import asyncio

                from participant import converse

                with (
                    tempfile.TemporaryDirectory() as tmp,
                    clone(BINARY, base, receipt["files"]) as (server, _ms),
                ):
                    replay = asyncio.run(converse(request, server, Path(tmp)))
                    self.assertEqual(
                        [a["args"] for a in replay.app_calls],
                        [a["args"] for a in original["app_calls"]],
                    )
                    items = json.loads(replay.messages[2]["content"])
                    self.assertTrue(items["snapshot"])
                    self.assertEqual(
                        {i["id"] for i in items["items"]}, set(receipt["ids"])
                    )
            self.assertEqual(inventory(base), receipt["files"])
        for path in (root / "private").rglob("controller.json"):
            inputs = read(path)["inputs"]
            self.assertNotIn(SENTINEL, str(inputs))
            self.assertNotIn(str(root), str(inputs))
            self.assertEqual(len(json.loads(inputs[0])["messages"]), 1)
        grade = root / "grades/morgan/001.json"
        before = sha(grade)
        grade.unlink()
        with patch.object(
            resumed.adapter, "run_interaction", side_effect=AssertionError
        ):
            resumed.evaluate()
        self.assertEqual(sha(grade), before)
        (root / "frozen/morgan/db/unexpected").write_text("tamper")
        with self.assertRaises(ValueError):
            resumed.evaluate()


if __name__ == "__main__":
    if sys.argv[1:2] == ["evaluate"]:
        process = runner(Path(sys.argv[2]))
        process.evaluate()
        print(process.adapter.metrics, flush=True)
    else:
        unittest.main()
