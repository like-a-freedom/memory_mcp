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
