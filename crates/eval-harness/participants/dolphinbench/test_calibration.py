"""Outcome-free assignment and accounting for paired history controls."""

import csv
import hashlib
import unittest

from harness.runner import digest

from calibration import check_assignment, manifest
from release import PIN
from study import MODEL, TERRA, actor_prompts, schedule, select_tasks
from study_grade import check_plan


def release():
    return {
        "demo": {
            "tests": [
                {"id": i, "load_bearing_facts": ["a", "b"]} for i in range(1, 41)
            ],
            "facts": {
                "a": {"source_session_ids": ["one", "two"]},
                "b": {"source_session_ids": ["three"]},
            },
        }
    }


class Assignment(unittest.TestCase):
    def test_extra_choice_and_rubric_changes_do_not_affect_assignment(self):
        data = release()
        tests = data["demo"]["tests"]
        tests.append({"id": 41, "load_bearing_facts": ["b"]})
        original = manifest(data)
        tests.reverse()
        tests[0]["grade"] = {"type": "unavailable"}
        self.assertEqual(original, manifest(data))

    def test_assignment_alone_cannot_authorize_extra_spend(self):
        data = release()
        plan = {
            "contrast": "memory",
            "excluded": [],
            "judge": TERRA,
            "limit": 8,
            "max_responses": 2401,
            "schedule": schedule(select_tasks(data, "memory", set(), 40), "memory"),
            "calibration_sha256": hashlib.sha256(manifest(data)).hexdigest(),
        }
        with self.assertRaisesRegex(ValueError, "ceiling"):
            check_assignment(plan, data)

    def test_valid_but_shorter_memory_study_cannot_claim_frozen_assignment(self):
        data = release()
        tasks = [list(pair) for pair in select_tasks(data, "memory", set(), 39)]
        rows = schedule(tasks, "memory")
        plan = {
            "contrast": "memory",
            "release": PIN["commit"],
            "release_digest": digest(data),
            "official": False,
            "tasks": tasks,
            "schedule": rows,
            "excluded": [],
            "judge": TERRA,
            "model": MODEL,
            "limit": 8,
            "max_responses": 1000,
            "reasoning_effort": "low",
            "prompts": actor_prompts(rows, 8),
        }
        check_plan(plan, data)
        plan["calibration_sha256"] = hashlib.sha256(manifest(data)).hexdigest()
        with self.assertRaisesRegex(ValueError, "calibration"):
            check_plan(plan, data)

    def test_freeze_uses_only_keys_then_describes_source_overlap(self):
        data = release()
        data["demo"]["tests"][0]["load_bearing_facts"] = ["a"]
        rows = list(csv.DictReader(manifest(data).decode().splitlines()))
        self.assertEqual(len(rows), 40)
        self.assertEqual([r["first"] for r in rows], ["history", "empty"] * 20)
        by_key = {r["task"]: r["layout"] for r in rows}
        self.assertEqual(by_key["001"], "single")
        self.assertEqual(by_key["002"], "distributed")
        data["demo"]["facts"]["b"]["source_session_ids"].append("two")
        changed = list(csv.DictReader(manifest(data).decode().splitlines()))
        self.assertEqual([r["task"] for r in rows], [r["task"] for r in changed])
        self.assertEqual({r["layout"] for r in changed}, {"single", "shared"})
        self.assertEqual({r["prior_exposure"] for r in rows}, {"full_run"})
