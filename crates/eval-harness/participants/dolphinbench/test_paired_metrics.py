"""Attempt costs, denominators and missing evidence for paired controls."""

import json
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

from paired_metrics import measurement_digest, paired_report, partial_usage, summarize
from release import sha
from study import schedule
from study_timing import measure


def attempt(key, arm, outcome, duration):
    return {
        "persona": "demo",
        "task": key,
        "arm": arm,
        "outcome": outcome,
        "interaction_ms": duration,
        "grading_ms": 5 if outcome in ("pass", "fail") else None,
    }


def usage():
    return {
        "inputTokens": 12,
        "cachedInputTokens": 7,
        "outputTokens": 4,
        "reasoningOutputTokens": 2,
        "totalTokens": 16,
    }


class Comparisons(unittest.TestCase):
    def test_partial_journal_cannot_disappear_after_grading(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            plan = {"schedule": schedule([("demo", "001")], "memory")}
            journal = root / "demo-001/history/private/demo/001/native.json"
            journal.parent.mkdir(parents=True)
            journal.write_text('{"events":[]}')
            original = measurement_digest(root, plan)
            journal.unlink()
            self.assertNotEqual(measurement_digest(root, plan), original)

    def test_partial_drift_is_not_accepted_as_zero_usage(self):
        events = [{"usage": {"last": usage(), "total": {**usage(), "inputTokens": 10}}}]
        with self.assertRaisesRegex(ValueError, "drift"):
            partial_usage(events, limit=8)

    def test_shared_judge_receipt_counts_once_across_both_arms(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            store = root / "stores/demo"
            store.mkdir(parents=True)
            (store / "freeze.json").write_text("{}")
            plan = {
                "schedule": schedule([("demo", "001")], "memory"),
                "histories": {"demo": {"freeze_sha256": sha(store / "freeze.json")}},
                "limit": 8,
            }
            counters = {
                "input_tokens": 12,
                "cached_input_tokens": 7,
                "output_tokens": 4,
                "reasoning_output_tokens": 2,
                "cache_write_input_tokens": 0,
            }
            receipt = root / "judge/receipt"
            receipt.mkdir(parents=True)
            (receipt / "cli.json").write_text(json.dumps([{"usage": counters}]))
            case = {
                "status": "complete",
                "passed": True,
                "usage": counters,
                "turns": 1,
                "judge_requests": ["receipt"],
            }
            cases = {"demo-001/history": case, "demo-001/empty": case}
            for label in cases:
                folder = root / label / "tests/demo"
                folder.mkdir(parents=True)
                (folder / "001.json").write_text('{"row":{"duration_ms":42}}')
            verified = {"cases": cases, "judge_responses": 1, "accounted": 3}
            result = paired_report(root, plan, verified, root / "stores")
            self.assertEqual(result["judge"]["total_tokens"], 16)
            self.assertEqual(result["actor"]["total_tokens"], 32)
            self.assertEqual(result["attempts"][1]["judge_reused"], 1)
            self.assertEqual(result["summary"]["demo"]["pairs"], {"both_pass": 1})
            self.assertIsNone(result["import_ms"]["demo"])
            self.assertEqual(result["attempts"][0]["interaction_ms"], 42)

    def test_partial_usage_includes_event_before_unsettled_turn(self):
        events = [{"usage": {"last": usage(), "total": usage()}}]
        totals = partial_usage(events, limit=8)
        self.assertEqual(totals["responses"], 1)
        self.assertEqual(totals["input_tokens"], 12)
        self.assertEqual(totals["cached_input_tokens"], 7)
        self.assertEqual(totals["reasoning_output_tokens"], 2)
        self.assertEqual(totals["total_tokens"], 16)

    def test_interrupted_phase_keeps_timeout_on_retry(self):
        ticks = iter([1, 1.5, 3, 5])
        with TemporaryDirectory() as tmp:
            path = Path(tmp) / "grading.json"
            with self.assertRaises(TimeoutError), measure(path, clock=ticks.__next__):
                raise TimeoutError("private message")
            with measure(path, clock=ticks.__next__):
                pass
            self.assertEqual(
                json.loads(path.read_bytes()),
                [
                    {"state": "timeout", "ms": 500},
                    {"state": "complete", "ms": 2000},
                ],
            )

    def test_timeout_and_unstarted_do_not_become_losses_or_zero_latencies(self):
        rows = [
            attempt("a", "empty", "fail", 10),
            attempt("a", "history", "pass", 100),
            attempt("b", "history", "fail", 200),
            attempt("b", "empty", "pass", 20),
            attempt("c", "empty", "timeout", 300),
            attempt("c", "history", "pass", 300),
            attempt("d", "history", "pass", 400),
            attempt("d", "empty", "unstarted", None),
        ]
        result = summarize(rows)["demo"]
        self.assertEqual(result["pairs"], {"win": 1, "loss": 1, "unresolved": 2})
        self.assertEqual(
            result["empty"]["completed"]["interaction_ms"],
            {"n": 2, "median": 15, "p95": 20},
        )
        self.assertEqual(result["empty"]["timeout"]["interaction_ms"]["median"], 300)
        self.assertEqual(result["empty"]["unstarted"]["interaction_ms"]["n"], 0)
