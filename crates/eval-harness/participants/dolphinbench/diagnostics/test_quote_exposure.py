"""Synthetic, outcome-free trajectories through the offline exposure report."""

import hashlib
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from quote_exposure import audit


def store(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    data = json.dumps(value).encode()
    path.write_bytes(data)
    return hashlib.sha256(data).hexdigest()


class QuoteExposure(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name)
        self.schedule = []
        self.attempts = {}

    def add(self, persona, task, **arms):
        self.schedule.append({"task": [persona, task], "order": list(arms)})
        for arm, requests in arms.items():
            label = f"{persona}-{task}/{arm}"
            self.attempts[label] = {
                "status": "executed",
                "tools": ["recall"] * len(requests),
            }
            events = [
                {"call": {"tool": "recall", "arguments": args, "callId": str(i)}}
                for i, args in enumerate(requests)
            ]
            store(
                self.root / label / "private" / persona / task / "native.json",
                {"events": events, "completed": True},
            )

    def interrupt(self, label, reason):
        self.attempts[label] = {"status": "incomplete", "reason": reason}
        path = next((self.root / label).glob("private/*/*/native.json"))
        journal = json.loads(path.read_bytes())
        del journal["completed"]
        store(path, journal)

    def pins(self, limit=4):
        plan = {
            "limit": limit,
            "tasks": [row["task"] for row in self.schedule],
            "schedule": self.schedule,
        }
        return (
            store(self.root / "schedule.json", plan),
            store(self.root / "attempts.json", self.attempts),
        )

    def test_followups_and_repeated_quotes_expose_the_same_task_only_once(self):
        self.add(
            "north",
            "001",
            history=[
                {"query": '"private words"'},
                {"cursor": "page"},
                {"hints": '"private words"'},
            ],
        )
        self.add("north", "002", history=[{"query": "plain"}])

        report = audit(self.root, *self.pins())

        arm = report["arms"]["history"]
        self.assertEqual(arm["tasks"]["assigned"], 2)
        self.assertEqual(arm["calls"]["marked"], 2)
        self.assertEqual(arm["tasks"]["marked"], 1)
        self.assertEqual(arm["calls"]["cursor"], 1)
        self.assertNotIn("private words", json.dumps(report))

    def test_styles_overlap_within_an_assignment_but_never_across_arms_or_histories(
        self,
    ):
        self.add(
            "north", "001", history=[{"query": "«two»", "hints": "“three”"}], empty=[]
        )
        self.add(
            "south", "001", history=[{"hints": 'one“ and "two'}], empty=[{"ids": ["a"]}]
        )

        report = audit(self.root, *self.pins())

        arm = report["arms"]["history"]
        self.assertEqual(arm["tasks"]["marked"], 2)
        self.assertEqual(arm["calls"]["query.guillemet"], 1)
        self.assertEqual(arm["tasks"]["hints.curly"], 2)
        self.assertEqual(arm["histories"]["hints.straight"], 1)
        self.assertEqual(arm["histories"]["marked"], 2)
        self.assertEqual(arm["by_history"]["north"]["calls"]["both"], 1)
        self.assertEqual(arm["tasks"]["fallback_candidate"], 0)
        self.assertEqual(report["arms"]["empty"]["tasks"]["marked"], 0)
        self.assertEqual(report["arms"]["empty"]["calls"]["ids"], 1)

    def test_strict_search_can_change_even_if_expansion_is_off_or_quotes_are_unpaired(
        self,
    ):
        self.add(
            "north",
            "001",
            history=[
                {"query": "＂whole＂", "include_partial": False},
                {"query": 'one" two three four', "include_partial": True},
                {"query": "“one” two three four"},
                {"query": "plain", "include_partial": True},
            ],
        )

        arm = audit(self.root, *self.pins(limit=5))["arms"]["history"]

        self.assertEqual(arm["calls"]["marked"], 3)
        self.assertEqual(arm["calls"]["query.compatibility"], 1)
        self.assertEqual(arm["calls"]["query.straight"], 1)
        self.assertEqual(arm["calls"]["fallback_candidate"], 3)
        self.assertEqual(arm["calls"]["marked_expansion"], 1)
        self.assertEqual(arm["tasks"]["fallback_candidate"], 1)

    def test_matching_ledger_cannot_authorize_more_calls_than_scheduled(self):
        self.add("north", "001", history=[{"query": "first"}, {"query": "second"}])
        pins = self.pins(limit=2)

        with self.assertRaisesRegex(ValueError, "budget"):
            audit(self.root, *pins)

    def test_interrupted_attempts_overlap_with_visible_exposure(self):
        self.add(
            "north", "001", history=[{"query": '"a"'}, {"cursor": "c"}, {"query": "p"}]
        )
        self.add("north", "002", history=[{"query": "z"}])
        self.add("north", "003", history=[])
        self.interrupt("north-001/history", "tool_limit")
        self.interrupt("north-002/history", "uncertain")

        arm = audit(self.root, *self.pins())["arms"]["history"]

        self.assertEqual(arm["tasks"]["marked"], 1)
        self.assertEqual(arm["tasks"]["incomplete"], 2)
        self.assertEqual(arm["tasks"]["uncertain"], 1)
        self.assertEqual(arm["tasks"]["ceiling"], 2)
        self.assertEqual(arm["tasks"]["assigned"], 3)
        self.assertEqual(arm["calls"]["recall"], 4)

    def test_a_missing_assignment_cannot_silently_reduce_the_denominator(self):
        self.add("north", "001", history=[])
        self.add("south", "001", history=[])
        self.schedule.pop()
        pins = self.pins()

        with self.assertRaisesRegex(ValueError, "inventory"):
            audit(self.root, *pins)

    def test_request_pin_detects_a_changed_query_without_hashing_an_answer(self):
        self.add("north", "001", history=[{"query": "plain"}])
        pins = self.pins()
        digest = audit(self.root, *pins)["requests_sha256"]
        path = next(self.root.glob("*/*/private/*/*/native.json"))
        journal = json.loads(path.read_bytes())
        journal["events"][0]["text"] = '"irrelevant reply"'
        store(path, journal)
        replay = audit(self.root, *pins, digest)
        self.assertEqual(replay["arms"]["history"]["tasks"]["marked"], 0)
        journal["events"][0]["call"]["arguments"]["query"] = "changed"
        store(path, journal)

        with self.assertRaisesRegex(ValueError, "Request digest"):
            audit(self.root, *pins, digest)

    def test_unknown_selector_is_not_counted_as_an_id_lookup(self):
        self.add("north", "001", history=[{"keywords": '"lost"'}])
        pins = self.pins()

        with self.assertRaisesRegex(ValueError, "selector"):
            audit(self.root, *pins)

    def test_isolated_cli_only_prints_aggregate_data(self):
        self.add("north", "001", history=[{"query": '"sensitive"'}])
        schedule, attempts = self.pins()

        result = subprocess.run(
            [
                sys.executable,
                "-I",
                "-B",
                str(Path(__file__).with_name("quote_exposure.py")),
                str(self.root),
                "--schedule-sha256",
                schedule,
                "--attempts-sha256",
                attempts,
            ],
            check=True,
            capture_output=True,
            timeout=10,
        )

        self.assertEqual(
            json.loads(result.stdout)["arms"]["history"]["tasks"]["ceiling"], 1
        )
        self.assertNotIn(b"sensitive", result.stdout)
        self.assertNotIn(b"north-001", result.stdout)
