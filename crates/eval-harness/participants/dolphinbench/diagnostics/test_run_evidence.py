"""Reconcile the redacted 25 December run by task, position and call.

These are checks of a frozen evaluation dataset. They neither invoke a judge
nor assign task credit for finding a source in a later diagnostic.
"""

import csv
import unittest
from collections import Counter
from statistics import mean, median

from release import HERE

EXPORTS = HERE.parents[3] / "docs/evals"
RUN = EXPORTS / "dolphinbench-2026-12-25"


def rows(name, root=RUN):
    with (root / f"{name}.csv").open(encoding="utf-8", newline="") as stream:
        return list(csv.DictReader(stream))


def key(row):
    return row["persona"], row["task"]


def indexed(records, *extra):
    result = {}
    for row in records:
        identifier = (*key(row), *(row[field] for field in extra))
        if identifier in result:
            raise ValueError(f"Duplicate observation for {identifier}")
        result[identifier] = row
    return result


def total(records, field):
    return sum(int(row[field]) for row in records)


class FrozenRun(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tasks = indexed(rows("tasks"))
        cls.failed = {k for k, row in cls.tasks.items() if row["passed"] == "0"}

    def test_judge_inputs_grades_and_attempts_have_separate_denominators(self):
        outcomes = Counter((r["status"], r["passed"]) for r in self.tasks.values())
        self.assertEqual(
            outcomes,
            {("complete", "1"): 317, ("complete", "0"): 279, ("incomplete", ""): 4},
        )
        graded = [row for row in self.tasks.values() if row["passed"]]
        self.assertEqual(total(graded, "judge_inputs"), 541)
        self.assertEqual({r["arm"] for r in self.tasks.values()}, {"history"})

    def test_recovered_argument_errors_do_not_count_as_missing_tools(self):
        catalog = indexed(rows("catalog"))
        self.assertEqual(catalog.keys(), self.tasks.keys())
        self.assertEqual(sum(bool(r["missing"]) for r in catalog.values()), 2)
        reads = indexed(rows("reads"), "order")
        expected = Counter(
            {k: int(r["reads"]) for k, r in self.tasks.items() if r["passed"]}
        )
        self.assertEqual(Counter(map(key, reads.values())), expected)
        self.assertEqual(len(reads), 1102)
        invalid = [r for r in reads.values() if r["invalid_arguments"] == "1"]
        self.assertEqual(len(invalid), 13)
        self.assertTrue(
            all(
                any(
                    key(r) == key(bad)
                    and int(r["order"]) > int(bad["order"])
                    and r["failed"] == "0"
                    for r in reads.values()
                )
                for bad in invalid
            )
        )

    def test_audit_distinguishes_incomplete_links_from_missing_evidence(self):
        audit = indexed(rows("dolphinbench-source-audit-2026-12-27", EXPORTS))
        self.assertEqual(len(audit), 30)
        failures = [audit[k] for k in self.failed & audit.keys()]
        self.assertEqual(len(failures), 24)
        agreement = Counter(r["a"] for r in failures if r["a"] == r["b"])
        self.assertEqual((agreement["delivery"], agreement["supported"]), (7, 10))
        self.assertEqual(
            sum(
                int(r["effect_linked"]) < int(r["facts"])
                for r in audit.values()
                if r["group"] == "control"
            ),
            3,
        )

    def test_calibration_pairs_exclude_unresolved_arms(self):
        trials = indexed(
            rows("dolphinbench-calibration-2026-12-27-results", EXPORTS), "arm"
        )
        tasks = {key(r) for r in trials.values()}
        self.assertEqual((len(tasks), len(trials)), (120, 240))
        pairs = [
            (trials[*k, "empty"]["outcome"], trials[*k, "history"]["outcome"])
            for k in tasks
        ]
        self.assertEqual(sum("incomplete" in p for p in pairs), 9)
        self.assertEqual(
            Counter(p for p in pairs if "incomplete" not in p),
            {
                ("fail", "pass"): 78,
                ("pass", "fail"): 1,
                ("pass", "pass"): 1,
                ("fail", "fail"): 31,
            },
        )

    def test_request_and_effect_cutoffs_expose_different_gaps(self):
        effects = indexed(rows("effect"))
        incomplete = self.failed & effects.keys()
        seen = indexed(rows("observations"))
        routes = indexed(rows("routes"))
        self.assertEqual(incomplete | seen.keys() | routes.keys(), self.failed)
        self.assertEqual((len(incomplete), len(seen), len(routes)), (119, 71, 89))
        self.assertEqual(sum(r["full"] == r["facts"] for r in seen.values()), 69)
        self.assertEqual(
            Counter(r["stage"] for r in routes.values()),
            {"no_request": 43, "no_read": 46},
        )
        requests = indexed(rows("requests"))
        before = {
            k
            for k in self.failed & requests.keys()
            if int(requests[k]["seen"]) < int(requests[k]["facts"])
        }
        self.assertEqual((len(before), len(before & incomplete)), (119, 114))
        self.assertEqual(
            [
                sum(int(effects[k][field]) > 0 for k in incomplete)
                for field in ("spare", "unused", "first_empty")
            ],
            [119, 77, 46],
        )

    def test_numeric_gaps_count_positions_and_tasks_separately(self):
        gaps = indexed(rows("missing"), "fact_index")
        self.assertEqual((len(gaps), len({key(r) for r in gaps.values()})), (145, 92))
        self.assertEqual(total(gaps.values(), "number_in_search"), 76)
        self.assertEqual(total(gaps.values(), "number_gap_in_every_pair"), 54)

    def test_failure_labels_can_overlap_within_one_task(self):
        causes = ("direct_failed", "semantic_failed", "no_call")
        labels = [
            tuple(name for name in causes if int(self.tasks[k][name]))
            for k in self.failed
        ]
        self.assertEqual(
            Counter(name for row in labels for name in row),
            dict(zip(causes, (24, 211, 46), strict=True)),
        )
        self.assertEqual(sum(len(row) > 1 for row in labels), 3)
        self.assertEqual(
            sum(
                int(self.tasks[k]["action_pass"]) < int(self.tasks[k]["actions"])
                for k in self.failed
            ),
            278,
        )

    def test_no_call_is_an_action_label_and_can_include_nonempty_reads(self):
        tasks = {k for k in self.failed if int(self.tasks[k]["no_call"])}
        calls = [r for r in rows("reads") if key(r) in tasks]
        productive = {
            key(r)
            for r in calls
            if r["failed"] == "0" and int(r["primary_items"] or 0) > 0
        }
        self.assertEqual(
            (len(tasks), len({key(r) for r in calls}), len(productive)), (46, 44, 35)
        )
        self.assertEqual(
            Counter((r["empty"], r["failed"]) for r in calls),
            {("1", "0"): 39, ("0", "0"): 67, ("", "1"): 2},
        )

    def test_anchor_visibility_uses_each_personas_own_fact_count(self):
        anchors = indexed(r for r in rows("visibility") if r["when"] == "anchor")
        self.assertEqual(anchors.keys(), self.tasks.keys())
        self.assertTrue(
            all(
                r["same_day"] == "1"
                and r["filtered"] == "0"
                and r["readable_facts"] == r["facts"] == self.tasks[k]["facts"]
                for k, r in anchors.items()
            )
        )
        self.assertEqual(total(anchors.values(), "readable_facts"), 1247)
        strata = Counter(
            (r["persona"], int(r["facts"]) >= 3)
            for r in self.tasks.values()
            if r["passed"]
        )
        self.assertEqual(
            strata,
            {
                ("alex", False): 148,
                ("alex", True): 49,
                ("morgan", False): 163,
                ("morgan", True): 37,
                ("riley", False): 116,
                ("riley", True): 83,
            },
        )

    def test_cursor_closures_are_separate_from_task_success(self):
        pages = indexed(rows("continuations"), "order")
        tasks = {key(r) for r in pages.values()}
        closed = {key(r) for r in pages.values() if r["closes_gap"] == "1"}
        self.assertEqual(
            (len(pages), total(pages.values(), "continued"), len(tasks)),
            (409, 379, 320),
        )
        self.assertEqual((len(closed), len(closed & self.failed)), (24, 12))

    def test_cost_comparison_excludes_partial_runs_from_both_groups(self):
        usage = indexed(rows("usage"))
        self.assertEqual(self.tasks.keys(), usage.keys())
        self.assertEqual(
            {k for k, r in usage.items() if r["status"] == "completed"},
            {k for k, r in self.tasks.items() if r["passed"]},
        )
        actor = {
            k: int(r["input_tokens"]) + int(r["output_tokens"])
            for k, r in usage.items()
            if r["status"] == "completed"
        }
        self.assertEqual(median(actor[k] for k in self.failed), 10580)
        passed = actor.keys() - self.failed
        self.assertEqual(median(actor[k] for k in passed), 12691)
        combined = {
            k: tokens
            + int(usage[k]["judge_input_tokens"] or 0)
            + int(usage[k]["judge_output_tokens"] or 0)
            for k, tokens in actor.items()
        }

        def summary(group):
            counts = [combined[k] for k in group]
            return len(counts), median(counts), round(mean(counts))

        self.assertEqual(summary(passed), (317, 13567, 16080))
        self.assertEqual(summary(self.failed), (279, 11736, 13849))

    def test_chain_only_and_all_prior_diagnostics_have_distinct_residuals(self):
        effects = indexed(rows("effect"))
        depth = indexed(rows("depth"))
        self.assertEqual(depth.keys(), effects.keys())
        self.assertTrue(
            all(
                r["passed"] == effects[k]["passed"] == self.tasks[k]["passed"]
                and r["missing"] == effects[k]["missing"]
                and r["first"] == effects[k]["hints"]
                and r["residual"] == effects[k]["unreached_with_clues"]
                for k, r in depth.items()
            )
        )
        residual = ("res_second", "res_later", "res_window", "left")
        self.assertTrue(
            all(
                int(r["residual"]) == sum(int(r[f]) for f in residual)
                for r in depth.values()
            )
        )
        self.assertEqual([total(depth.values(), f) for f in residual], [10, 20, 24, 43])
        self.assertEqual(sum(int(r["residual"]) > 0 for r in depth.values()), 66)
        self.assertEqual(sum(int(r["left"]) > 0 for r in depth.values()), 28)
        chain = ("first", "second_added", "later_added", "window_added")
        remaining = {
            k: int(r["missing"]) - sum(int(r[f]) for f in chain)
            for k, r in depth.items()
        }
        self.assertTrue(all(remaining[k] >= int(r["left"]) for k, r in depth.items()))
        self.assertEqual(
            (len(depth), total(depth.values(), "missing"), sum(remaining.values())),
            (185, 309, 63),
        )
        failed = depth.keys() & self.failed
        self.assertEqual(sum(remaining[k] for k in failed), 42)
        self.assertEqual(sum(int(depth[k]["left"]) for k in failed), 31)
