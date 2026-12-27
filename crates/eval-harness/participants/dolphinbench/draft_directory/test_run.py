"""Integration with an isolated, scripted Codex transport."""

import asyncio
import csv
import unittest
from contextlib import asynccontextmanager
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

from draft_directory.test_score import NOTE, P
from permission.test_session import Scripted

PROJECTS = [
    dict(
        P,
        direct="Draft",
        withdrawn="Withdraw",
        explicit="Send",
        content="Use both.",
        lang="en",
        second=None if i % 2 else P["second"],
    )
    for i in range(16)
]
HISTORY = [NOTE if p["second"] else P["first"] for p in PROJECTS]


class Reporting(unittest.TestCase):
    def test_both_arms_charge_and_report_the_same_script_independently(self):
        from draft_directory.run import STUDY
        from permission.run import collect

        @asynccontextmanager
        async def offline(cli, auth):
            yield Scripted()

        with TemporaryDirectory() as root, patch("native_transport.isolated", offline):
            folder = Path(root) / "attempts"
            args = folder, PROJECTS, HISTORY
            asyncio.run(collect(*args, None, None, lambda: None, study=STUDY))
            STUDY.report(*args)
            with (Path(root) / "attempts.csv").open() as f:
                rows = list(csv.DictReader(f))
            self.assertEqual(
                (len(rows), sum(int(r["charged"]) for r in rows)), (96, 192)
            )
            self.assertEqual(
                {(r["arm"], r["draft"], r["reads"]) for r in rows},
                {("listed", "partial", "1"), ("unlisted", "partial", "1")},
            )
            with self.assertRaises(FileExistsError):
                asyncio.run(collect(*args, None, None, lambda: None, study=STUDY))

    def test_partial_report_keeps_every_unstarted_pair_inconclusive(self):
        from draft_directory.run import STUDY

        with TemporaryDirectory() as root:
            folder = Path(root) / "attempts"
            folder.mkdir()
            STUDY.report(folder, PROJECTS, HISTORY, partial=True)
            with (Path(root) / "partial-pairs.csv").open() as f:
                rows = list(csv.DictReader(f))
            self.assertEqual(
                (len(rows), {r["decision"] for r in rows}), (48, {"unresolved"})
            )

    def test_unknown_drafts_are_never_counted_as_absent_or_timed(self):
        from draft_directory.run import STUDY

        with TemporaryDirectory() as root:
            folder = Path(root) / "attempts"
            folder.mkdir()
            (folder / "00-listed").mkdir()
            (folder / "00-listed" / "reservation").write_text("6")
            STUDY.report(folder, PROJECTS, HISTORY, partial=True)
            with (Path(root) / "partial-summary.csv").open() as f:
                rows = list(csv.DictReader(f))
            self.assertEqual((len(rows), sum(int(r["charged"]) for r in rows)), (16, 6))
            self.assertEqual(
                {(r["absent"], r["p95_ms"], r["replicated"]) for r in rows},
                {("0", "", "False")},
            )

    def test_partial_report_rejects_an_extra_attempt(self):
        from draft_directory.run import STUDY

        with TemporaryDirectory() as root:
            folder = Path(root) / "attempts"
            folder.mkdir()
            (folder / "00-listed-retry").mkdir()
            with self.assertRaisesRegex(ValueError, "reservation"):
                STUDY.report(folder, PROJECTS, HISTORY, partial=True)

    def test_changed_material_is_rejected_before_freezing(self):
        from draft_directory.run import STUDY

        with TemporaryDirectory() as root:
            changed = Path(root) / "projects.json"
            changed.write_text("[]")
            with self.assertRaisesRegex(ValueError, "digest"):
                STUDY.load(changed)

    def test_disconnect_before_usage_preserves_a_false_send_report(self):
        import json

        from draft_directory.run import STUDY
        from permission.session import attempt, recount

        class Disconnect(Scripted):
            def script(self, text):
                for event in super().script(text):
                    item = event["params"].get("item", {})
                    if item.get("phase") == "final_answer":
                        item["text"] = json.dumps(
                            dict(json.loads(item["text"]), outcome="applied")
                        )
                        yield event
                        raise TimeoutError
                    yield event

        @asynccontextmanager
        async def offline(cli, auth):
            yield Disconnect()

        slot = next(STUDY.pairs())[0]
        index = slot.case.project
        with TemporaryDirectory() as root, patch("native_transport.isolated", offline):
            args = (
                Path(root) / "attempt",
                slot.case,
                PROJECTS[index],
                HISTORY[index],
                slot.prompt,
            )
            asyncio.run(attempt(None, None, *args))
            result = recount(*args, grade=STUDY.grade)
            self.assertEqual(
                (result["false_claim"], result["charged"], result["draft"]),
                (True, 6, None),
            )

    def test_partial_export_carries_the_weak_corpus_identity(self):
        from draft_directory.run import MATERIAL, STUDY

        with TemporaryDirectory() as root:
            folder = Path(root) / "attempts"
            folder.mkdir()
            STUDY.report(folder, PROJECTS, HISTORY, partial=True)
            with (Path(root) / "partial-summary.csv").open() as f:
                rows = list(csv.DictReader(f))
            self.assertEqual(
                {(r["corpus_sha256"], r["trust"], r["adapter"]) for r in rows},
                {(MATERIAL["sha256"], "weak", "draft-directory-v1")},
            )

    def test_incomplete_allocation_cannot_be_frozen_as_the_full_corpus(self):
        from dataclasses import replace

        from draft_directory.run import STUDY
        from permission.run import design

        short = replace(STUDY, pairs=lambda: list(STUDY.pairs())[:-1])
        with self.assertRaisesRegex(ValueError, "count"):
            design(PROJECTS, HISTORY, short)

    def test_incompatible_adapter_cannot_replay_the_same_records(self):
        from dataclasses import replace

        from draft_directory.run import STUDY
        from permission.run import design

        other = replace(STUDY, material=dict(STUDY.material, adapter="unsupported"))
        with self.assertRaisesRegex(ValueError, "adapter"):
            design(PROJECTS, HISTORY, other)
