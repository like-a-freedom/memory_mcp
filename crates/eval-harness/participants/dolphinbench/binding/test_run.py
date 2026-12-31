"""Integration checks of interrupted and modified local captures."""

import json
import unittest
from contextlib import redirect_stdout
from io import StringIO
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

from replay_evidence import workspace_version


def empty_openings(binary, story, mirror, first):
    """A valid addressed read followed by two empty searches."""
    from binding.capture import observations
    from comparison.evidence import VALID, WINDOW

    notes = observations(story, False)
    receipts = [{"id": str(i), "status": "stored"} for i in range(len(notes))]
    if mirror:
        receipts.reverse()
    receipts = [dict(r, index=i) for i, r in enumerate(receipts)]
    items = [
        {"id": str(i), "observed_at": n["observed_at"], "content": n["content"]}
        for i, n in enumerate(notes[:-3])
    ]
    page = {
        "items": [],
        "start_index": 0,
        "source_offset": 0,
        "valid_at": VALID,
        "known_at": "2026-03-16T00:00:00Z",
        "snapshot": "held",
        "window": dict(WINDOW, inferred=False),
    }
    reads = [
        {
            "us": 11,
            "page": page,
            "args": {
                "query": q["target"],
                "hints": q["hints"],
                "detail": "overview",
                "window": WINDOW,
                "snapshot": "held",
            },
        }
        for q in story["requests"]
    ]
    return {
        "receipts": receipts,
        "withdrawn": [{"id": str(len(notes) - 1), "status": "retracted"}],
        "reference": dict(page, items=items + [{"status": "unavailable"}] * 3),
        "reads": reads[::-1] if mirror else reads,
    }


class Journal(unittest.TestCase):
    def setUp(self):
        root = Path(self.enterContext(TemporaryDirectory()))
        self.out = root / "report"
        self.server = root / "server"
        self.server.write_text("test")
        self.enterContext(redirect_stdout(StringIO()))
        self.enterContext(
            patch(
                "replay_evidence.subprocess.check_output",
                return_value=f"memory_mcp {workspace_version()}",
            )
        )

    def test_interruption_preserves_a_complete_batch_without_a_verdict(self):
        from binding.run import run

        with (
            patch(
                "binding.run.collect",
                side_effect=[{"captured": True}] * 4 + [TimeoutError] * 4,
            ),
            self.assertRaises(TimeoutError),
        ):
            run(self.out, self.server)
        self.assertEqual(len((self.out / "sessions.jsonl").read_text().splitlines()), 4)
        self.assertFalse((self.out / "decision.json").exists())
        self.assertFalse((self.out / "manifest.json").exists())

    def test_replay_rejects_an_edited_capture_before_export(self):
        from binding.run import run

        with patch("binding.run.collect", side_effect=empty_openings):
            run(self.out, self.server)
        (self.out / "results.csv").unlink()
        manifest = json.loads((self.out / "manifest.json").read_bytes())
        self.assertIn("journal", manifest)
        with (self.out / "sessions.jsonl").open("ab") as f:
            f.write(b" ")
        with self.assertRaisesRegex(ValueError, "drift"):
            run(self.out)
        self.assertFalse((self.out / "results.csv").exists())

    def test_empty_openings_are_charged_once_per_path_and_replay_unchanged(self):
        from binding.run import run

        with patch("binding.run.collect", side_effect=empty_openings):
            result = run(self.out, self.server)
        self.assertEqual(result["lookup"]["calls"], 192)
        self.assertEqual(run(self.out), result)

    def test_addressed_readback_must_not_hide_an_orphaned_continuation(self):
        from binding.capture import replay
        from binding.panel import material
        from binding.test_panel import first_family

        story, _ = material(first_family(), "next")
        record = empty_openings(None, story, False, True)
        record["reference"]["next_source_offset"] = 0
        with self.assertRaisesRegex(ValueError, "visibility"):
            replay(record, story, False, True)

    def test_one_failed_store_preserves_its_three_completed_neighbors(self):
        from threading import Barrier

        from binding.run import run

        started = Barrier(4, timeout=5)

        def mixed(binary, story, mirror, first):
            started.wait()
            if not mirror and not first:
                raise TimeoutError("first store")
            return {"captured": True}

        with (
            patch("binding.run.collect", side_effect=mixed),
            self.assertRaisesRegex(TimeoutError, "first store"),
        ):
            run(self.out, self.server)
        entries = [
            json.loads(line)
            for line in (self.out / "sessions.jsonl").read_bytes().splitlines()
        ]
        self.assertEqual(sorted(r["index"] for r in entries), [1, 2, 3])
        self.assertFalse((self.out / "manifest.json").exists())
