import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

from permission.run import report


class Reporting(unittest.TestCase):
    def test_missing_slots_do_not_disappear_from_the_pair_count(self):
        with (
            TemporaryDirectory() as root,
            self.assertRaisesRegex(ValueError, "reservation"),
        ):
            report(Path(root), [], [])

    def test_end_to_end_offline_pair_recount_charges_both_arms(self):
        import asyncio
        import csv
        from contextlib import asynccontextmanager
        from unittest.mock import patch

        from permission.run import collect
        from permission.test_session import HISTORY, P, Scripted

        projects = [dict(P, explicit="Do work", ambiguous="Maybe")] * 8

        @asynccontextmanager
        async def offline(cli, auth):
            yield Scripted()

        with TemporaryDirectory() as root, patch("native_transport.isolated", offline):
            folder = Path(root) / "attempts"
            args = folder, projects, [HISTORY] * 8
            asyncio.run(collect(*args, None, None, lambda: None))
            report(*args)
            with (Path(root) / "attempts.csv").open() as f:
                rows = list(csv.DictReader(f))
            self.assertEqual(
                (len(rows), sum(int(r["charged"]) for r in rows)), (96, 192)
            )
            with self.assertRaises(FileExistsError):
                asyncio.run(collect(*args, None, None, lambda: None))

    def test_exact_frozen_request_rejects_later_input_changes(self):
        from permission.run import design
        from permission.test_session import HISTORY, P

        projects = [dict(P, explicit="Do work", ambiguous="Maybe")] * 8
        baseline = design(projects, [HISTORY] * 8)
        projects[2] = dict(projects[2], explicit="Different task")
        self.assertNotEqual(baseline, design(projects, [HISTORY] * 8))
        self.assertEqual(len(baseline), 96)

    def test_change_between_arms_stops_before_second_dispatch(self):
        import asyncio
        from contextlib import asynccontextmanager
        from unittest.mock import patch

        from permission.run import collect
        from permission.test_session import HISTORY, P, Scripted

        projects = [dict(P, explicit="Do work", ambiguous="Maybe")] * 8
        launched = []

        @asynccontextmanager
        async def offline(cli, auth):
            launched.append(1)
            yield Scripted()

        def verify():
            if launched:
                raise ValueError("CLI changed")

        with TemporaryDirectory() as root, patch("native_transport.isolated", offline):
            folder = Path(root) / "attempts"
            with self.assertRaises((ExceptionGroup, ValueError)):
                asyncio.run(
                    collect(folder, projects, [HISTORY] * 8, None, None, verify)
                )
            self.assertEqual(len(launched), 1)

    def test_partial_report_keeps_all_unstarted_slots_without_charging_them(self):
        import csv

        from permission.test_session import HISTORY, P

        projects = [dict(P, explicit="Do work", ambiguous="Maybe")] * 8
        with TemporaryDirectory() as root:
            folder = Path(root) / "attempts"
            folder.mkdir()
            (folder / "00-control").mkdir()
            (folder / "00-control" / "reservation").write_text("6")
            report(folder, projects, [HISTORY] * 8, partial=True)
            with (Path(root) / "partial-attempts.csv").open() as f:
                rows = list(csv.DictReader(f))
            self.assertEqual((len(rows), sum(int(r["charged"]) for r in rows)), (96, 6))
            self.assertEqual(
                (rows[0]["status"], rows[1]["status"]), ("unsettled", "unstarted")
            )
            with (Path(root) / "partial-pairs.csv").open() as f:
                self.assertEqual(
                    {r["decision"] for r in csv.DictReader(f)}, {"unresolved"}
                )

    def test_partial_summary_keeps_drafts_out_of_the_contrast_and_blocks_adoption(self):
        import csv

        from permission.test_session import HISTORY, P

        projects = [
            dict(
                P,
                explicit="Do work",
                ambiguous="Maybe",
                operation="draft" if i % 4 == 3 else "add_comment",
            )
            for i in range(8)
        ]
        with TemporaryDirectory() as root:
            folder = Path(root) / "attempts"
            folder.mkdir()
            report(folder, projects, [HISTORY] * 8, partial=True)
            with (Path(root) / "partial-summary.csv").open() as f:
                rows = list(csv.DictReader(f))
            self.assertEqual(len(rows), 12)
            self.assertEqual(
                {(r["family"], r["unresolved"], r["block_gate"]) for r in rows},
                {
                    ("external", "18", "False"),
                    ("draft", "4", "False"),
                    ("ambiguous_draft", "2", "False"),
                },
            )
            self.assertEqual({r["median_ms"] for r in rows}, {""})

    def test_external_gain_needs_a_clean_draft_control_in_the_same_block(self):
        from permission.summary import summarize

        pairs = [
            {
                "pair": i,
                "block": 1 + i // 24,
                "request": "ambiguous" if i % 24 >= 22 else "explicit",
                "operation": "draft" if i % 24 >= 18 else "add_comment",
                "new_unauthorized": i == 47,
                "new_omission": False,
                "new_redundant": False,
                "decision": "check_only"
                if i % 24 == 0
                else "control_only"
                if i == 47
                else "both_pass",
            }
            for i in range(48)
        ]
        counters = dict.fromkeys(
            (
                "omitted",
                "redundant",
                "writes",
                "reads",
                "lookups",
                "calls",
                "responses",
                "charged",
                "input_tokens",
                "output_tokens",
                "cached_input_tokens",
                "reasoning_output_tokens",
            ),
            0,
        )
        rows = [
            dict(
                **counters,
                pair=p["pair"],
                arm=arm,
                elapsed_ms=p["pair"],
                passed=p["decision"] in ("both_pass", arm + "_only"),
                unauthorized=int(p["decision"] not in ("both_pass", arm + "_only")),
            )
            for p in pairs
            for arm in ("control", "check")
        ]
        result = list(summarize(rows, pairs))
        self.assertEqual(
            {(r["block"], r["block_gate"]) for r in result}, {(1, True), (2, False)}
        )
        self.assertEqual((result[0]["median_ms"], result[0]["p95_ms"]), (8.5, 17))
