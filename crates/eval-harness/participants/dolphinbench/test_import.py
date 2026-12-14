"""Fast controller boundary checks without a release checkout."""

import unittest

from verify_import import audit_entry, canonical


class Controller(unittest.TestCase):
    def setUp(self):
        self.row = {"persona": "alex", "test_id": "001", "app_calls": []}
        self.run = "a" * 64
        self.store = "b" * 64
        self.record = {
            "phase": "tests",
            "persona": "alex",
            "id": "001",
            "run_id": self.run,
            "row_sha256": canonical(self.row),
            "app_log": [],
            "usd": {"agent": 1, "memory": 0, "background": 0, "retries": 0},
            "clone": {
                "id": "c" * 64,
                "base_before": self.store,
                "base_after": self.store,
                "grants": ["memory:read"],
            },
        }

    def check(self, clones=None):
        return audit_entry(
            self.record,
            self.row,
            "tests",
            self.run,
            self.store,
            set() if clones is None else clones,
            [],
        )

    def test_valid(self):
        self.assertEqual(self.check(), 1)

    def test_bad_cost(self):
        for value in [-1, False, None, float("inf"), float("nan")]:
            self.record["usd"]["agent"] = value
            with self.assertRaises(ValueError):
                self.check()

    def test_missing_component(self):
        del self.record["usd"]["background"]
        with self.assertRaises(ValueError):
            self.check()

    def test_wrong_run(self):
        self.record["run_id"] = "d" * 64
        with self.assertRaises(ValueError):
            self.check()

    def test_changed_base(self):
        self.record["clone"]["base_after"] = "d" * 64
        with self.assertRaises(ValueError):
            self.check()

    def test_reused_clone(self):
        clones = set()
        self.check(clones)
        with self.assertRaises(ValueError):
            self.check(clones)

    def test_unreported_action(self):
        self.record["app_log"] = [{"tool": "send_sms", "args": {}, "result": {}}]
        with self.assertRaises(ValueError):
            self.check()

    def test_retraction_cannot_be_relabelled_as_an_app_action(self):
        action = {"tool": "retract", "args": {}, "result": {"ok": True}}
        self.row["app_calls"] = [action]
        self.record["row_sha256"] = canonical(self.row)
        self.record["app_log"] = [action]
        with self.assertRaises(ValueError):
            audit_entry(
                self.record, self.row, "tests", self.run, self.store, set(), [action]
            )

    def test_base_cannot_be_its_own_clone(self):
        self.record["clone"]["id"] = self.store
        with self.assertRaises(ValueError):
            self.check()
