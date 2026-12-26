"""Synthetic cases for offline, outcome-masked evidence inspection."""

import unittest

from source_audit import checkpoints, review_packet, select_cases, verify_access


def frame():
    rows = {k: [] for k in ("tasks", "actions", "observations", "routes", "effect")}
    for i in range(1, 33):
        key = {"persona": "test", "task": f"{i:03}"}
        rows["tasks"].append(
            dict(key, facts="2", shared_source="0", passed=str(int(i > 25)))
        )
        rows["actions"].append(dict(key, kind="effect", tool="send"))
        if i <= 7:
            rows["routes"].append(dict(key, stage="no_request"))
        elif i <= 19:
            rows["effect"].append(dict(key, seen="0" if i <= 13 else "1"))
        elif i <= 25:
            rows["observations"].append(dict(key, full="2"))
    return rows


class Sampling(unittest.TestCase):
    def test_equal_control_matches_follow_release_hash_order_not_csv_position(self):
        sample = select_cases(frame())
        self.assertEqual(
            [key[1] for key, row in sample.items() if row["group"] == "control"],
            ["030", "029", "027", "028", "026", "032"],
        )

    def test_refuses_to_tag_all_links_as_a_partial_failure(self):
        tables = frame()
        tables["effect"][6]["seen"] = "2"
        with self.assertRaisesRegex(ValueError, "incomplete"):
            select_cases(tables)

    def test_prefers_matching_effect_names_over_fact_distance_without_reuse(self):
        tables = frame()
        tables["actions"][-1]["tool"] = "post"
        tables["tasks"][-2]["facts"] = "4"
        sample = select_cases(tables)
        controls = [key for key, row in sample.items() if row["group"] == "control"]
        self.assertIn(("test", "031"), controls)
        self.assertNotIn(("test", "032"), controls)
        self.assertEqual(len({sample[key]["anchor"] for key in controls}), 6)

    def test_rejects_an_overlapping_failure_instead_of_sampling_around_it(self):
        tables = frame()
        tables["routes"].append({"persona": "test", "task": "008"})
        with self.assertRaisesRegex(ValueError, "overlap"):
            select_cases(tables)

    def test_an_ungraded_task_cannot_supply_a_missing_control(self):
        tables = frame()
        tables["tasks"][-1]["passed"] = ""
        tables["tasks"][-2]["shared_source"] = "1"
        with self.assertRaisesRegex(ValueError, "Insufficient"):
            select_cases(tables)

    def test_selects_six_per_group_in_release_order_even_with_reversed_inputs(self):
        tables = frame()
        tables["tasks"].reverse()
        sample = select_cases(tables)
        self.assertEqual(len(sample), 30)
        self.assertEqual(
            [key[1] for key, row in sample.items() if row["group"] == "routing"],
            ["004", "001", "007", "005", "002", "006"],
        )


class Reading(unittest.TestCase):
    def setUp(self):
        self.history = {
            "a": ("2022-01-01", "red cap on the east line"),
            "b": ("2022-02-01", "west line"),
        }
        self.read = {
            "tool": "recall",
            "args": {"query": "cap", "snapshot": "secret"},
            "result": {
                "items": [{"id": "one", "content": "red cap"}],
                "other_matches": [
                    {"id": "two", "preview_offset": 5, "content": "line"}
                ],
                "valid_at": "2023-01-01",
                "known_at": "2024-01-01",
                "snapshot": "secret",
                "cursor": "opaque",
                "source_offset": 0,
            },
        }
        self.calls = [
            {"tool": "list_docs", "args": {}, "result": {"data": []}},
            self.read,
            {"tool": "post", "args": {"text": "red"}, "result": {"sent": True}},
        ]

    def packet(self):
        return review_packet(
            "Check the cap.",
            self.calls,
            "Finished.",
            ["recall", "list_docs", "post"],
            self.history,
            {"one": "a", "two": "b"},
            {"a"},
            "anonymous",
        )

    def test_separates_checked_lookup_from_evidence_before_a_later_effect(self):
        packet = self.packet()
        self.assertEqual(
            [c["tool"] for c in packet["steps"]], ["list_docs", "recall", "post"]
        )
        read = packet["steps"][1]
        self.assertEqual(
            [v[1:] for v in read["spans"]], [[0, 7, "primary"], [5, 9, "preview"]]
        )
        self.assertEqual(read["valid_at"], "2023-01-01")
        self.assertEqual(read["known_at"], "2024-01-01")
        self.assertNotIn("secret", str(packet))
        self.assertNotIn("opaque", str(packet))
        self.assertNotIn("listed", str(packet))

    def test_refuses_unverified_excerpts(self):
        self.read["result"]["source_offset"] = 1
        with self.assertRaisesRegex(ValueError, "fragment"):
            self.packet()

    def test_addressed_read_uses_local_aliases_for_the_source_handle(self):
        self.read["args"] = {"ids": ["one"]}
        read = self.packet()["steps"][1]
        self.assertEqual(read["args"]["ids"], [read["spans"][0][0]])

    def test_includes_each_later_effect_without_future_leakage_or_preview_credit(self):
        steps = self.calls + [self.calls[-1]]
        result = checkpoints(
            steps,
            {"list_docs": "lookup", "post": "effect"},
            {"one": "a", "two": "b"},
            self.history,
            [{"a"}, {"b"}],
            "2023-01-01",
        )
        self.assertEqual(result["first"], 1)
        self.assertEqual(
            result["boundaries"],
            [
                {"step": 1, "reads": 0, "linked": 0, "full": 0},
                {"step": 3, "reads": 1, "linked": 1, "full": 0},
                {"step": 4, "reads": 1, "linked": 1, "full": 0},
            ],
        )

    def test_keeps_no_proposal_distinct_from_a_proposal_with_no_prior_reads(self):
        result = checkpoints(
            self.calls[:2],
            {"post": "effect"},
            {"one": "a", "two": "b"},
            self.history,
            [{"b"}],
            "2023-01-01",
        )
        self.assertIsNone(result["first"])
        self.assertEqual(result["boundaries"], [])

    def test_anchor_only_cannot_establish_direct_access_at_a_search_cutoff(self):
        anchor = {
            "order": "0",
            "listed_sources": "2",
            "stored_sources": "2",
            "readable_sources": "2",
        }
        with self.assertRaisesRegex(ValueError, "scope"):
            verify_access([anchor], self.calls, {"a", "b"}, "2023-01-01")

    def test_equal_counts_on_a_different_date_window_do_not_establish_access(self):
        anchor = {
            "order": "0",
            "listed_sources": "2",
            "stored_sources": "2",
            "readable_sources": "2",
            "filtered": "0",
            "same_day": "1",
        }
        search = dict(anchor, order="2", filtered="1")
        with self.assertRaisesRegex(ValueError, "scope"):
            verify_access([anchor, search], self.calls, {"a", "b"}, "2023-01-01")
