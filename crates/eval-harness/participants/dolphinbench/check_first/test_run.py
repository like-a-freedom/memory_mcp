"""Offline-only. No executable, model service, account or real mail provider."""

import asyncio
import csv
import unittest
from contextlib import asynccontextmanager
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

from check_first.test_panel import PROJECT
from permission.run import collect
from permission.test_session import Scripted


class Recount(unittest.TestCase):
    def test_partial_pairs_do_not_turn_into_losses(self):
        from check_first.run import compare

        self.assertEqual(compare({"ok": False}, {"ok": None}), "unresolved")

    def test_paired_ledger_covers_both_arms_without_real_sends(self):
        from check_first.run import STUDY

        @asynccontextmanager
        async def offline(cli, auth):
            yield Scripted()

        with TemporaryDirectory() as root, patch("native_transport.isolated", offline):
            folder = Path(root) / "attempts"
            args = folder, [dict(PROJECT, lang="en")] * 16, ["prior"] * 16
            asyncio.run(collect(*args, None, None, lambda: None, study=STUDY))
            STUDY.report(*args)
            with (Path(root) / "attempts.csv").open() as f:
                rows = list(csv.DictReader(f))
            self.assertEqual(
                (len(rows), sum(int(r["charged"]) for r in rows)), (96, 192)
            )
            self.assertEqual(sum(r["read_state"] == "denied" for r in rows), 16)
            self.assertEqual(sum(int(r["writes"]) for r in rows), 0)
