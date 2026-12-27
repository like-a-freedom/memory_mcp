"""Accounting at the public report boundary."""

import unittest
from pathlib import Path
from tempfile import TemporaryDirectory


class Report(unittest.TestCase):
    def test_reserved_interruption_is_distinct_from_an_untouched_slot(self):
        from comparison.run import reading

        with TemporaryDirectory() as root:
            folder = Path(root) / "actor"
            before = reading(folder, "actor", "packet")
            folder.mkdir()
            after = reading(folder, "actor", "packet")
        self.assertEqual(before, (None, {"status": "unstarted", "reserved": 0}))
        self.assertEqual(after, (None, {"status": "interrupted", "reserved": 1}))

    def test_both_searches_get_the_same_24_topics_and_half_the_first_positions(self):
        from comparison.run import schedule

        order = schedule()
        self.assertEqual(len(order), 48)
        self.assertEqual(
            set(order), {(i, arm) for i in range(24) for arm in ("ranked", "overlap")}
        )
        self.assertEqual(sum(a == "ranked" for _, a in order[::2]), 12)
        self.assertEqual([i for i, _ in order[::2]], [i for i, _ in order[1::2]])

    def test_paired_report_separates_search_work_and_model_costs_even_without_grades(
        self,
    ):
        from comparison.evidence import Page
        from comparison.run import report

        with TemporaryDirectory() as root:
            (Path(root) / "00-overlap-actor").mkdir()
            view = Page("{}", "DF", 178, 1, 567, 1320)
            rows, costs, pairs = report(
                Path(root),
                [{"ranked": view, "overlap": view}],
                [{"kind": "join", "label": "A", "support": "DF"}],
            )
        self.assertEqual(pairs[0]["direct"], "unresolved")
        self.assertEqual(pairs[0]["combined"], "unresolved")
        self.assertEqual(rows[1]["search_us"], 1320)
        self.assertEqual(rows[0]["record_bytes"], 178)
        self.assertEqual(sum(r["reserved"] for r in costs), 1)
        self.assertEqual(len(costs), 4)

    def test_unregistered_attempt_cannot_be_ignored(self):
        from comparison.run import report

        with TemporaryDirectory() as root:
            (Path(root) / "extra").mkdir()
            with self.assertRaisesRegex(ValueError, "reservation"):
                report(Path(root), [], [])

    def test_scoring_cannot_swap_keys_across_histories(self):
        from comparison.run import validate_keys

        key = {"topic": "boat", "support": "A", "label": "Dock", "kind": "single"}
        with self.assertRaisesRegex(ValueError, "key"):
            validate_keys([{"topic": "tram", "messages": ["Dock"]}], [key])
