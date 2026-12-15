"""Behavioral coverage for after-grade control reads and action attribution."""

import unittest
from unittest.mock import Mock, call

from study_diagnostics import action_counts, replay_queries


def detail(kind, verdicts, *, action="move", passed=False):
    return {
        "ok": passed,
        "assertion": {"type": kind, "action_id": action},
        "call_evaluations": [
            {"call_index": i, "ok": value} for i, value in enumerate(verdicts)
        ],
    }


class ActionCounts(unittest.TestCase):
    def test_counts_a_missing_action_once_even_when_it_has_several_fields(self):
        counts = action_counts(
            [detail("field_equals", []), detail("field_llm_judge", [])]
        )
        self.assertEqual(counts["no_call"], 1)

    def test_fields_split_between_calls_are_a_direct_failure(self):
        counts = action_counts(
            [
                detail("field_equals", [True, False]),
                detail("field_equals", [False, True]),
                detail("field_llm_judge", [False, False]),
            ]
        )
        self.assertEqual(counts["direct_failed"], 1)
        self.assertEqual(counts["semantic_failed"], 0)

    def test_semantic_failure_needs_a_directly_eligible_candidate(self):
        counts = action_counts(
            [
                detail("field_equals", [False, True]),
                detail("field_llm_judge", [False, False]),
            ]
        )
        self.assertEqual(counts["semantic_failed"], 1)

    def test_unassigned_valid_call_is_distinct_from_a_missing_call(self):
        counts = action_counts(
            [
                detail("field_equals", [True], action="one", passed=True),
                detail("field_equals", [True], action="two"),
            ]
        )
        self.assertEqual(counts["action_pass"], 1)
        self.assertEqual(counts["no_distinct_call"], 1)

    def test_global_rule_is_not_an_outstanding_action(self):
        counts = action_counts(
            [{"assertion": {"type": "tool_not_called"}, "ok": False}]
        )
        self.assertEqual(counts["global_fail"], 1)
        self.assertEqual(counts["actions"], 0)


WHEN = {"valid_at": "2026-02-01T00:00:00Z", "known_at": "2026-02-02T00:00:00Z"}


def page(*ids, **kw):
    return {
        "structuredContent": {
            **WHEN,
            "items": [{"id": i} for i in ids],
            "snapshot": "local",
            **kw,
        }
    }


def lookup(*ids, more=False, **args):
    body = page(*ids, snapshot="recorded")["structuredContent"]
    if more:
        body["cursor"] = "old"
    return {"tool": "recall", "args": {"query": "mill", **args}, "result": body}


class ReplayQueries(unittest.TestCase):
    def replay(self, original, calls, candidate=None):
        return replay_queries(
            original, candidate, calls, {"A": "1", "B": "2", "C": "3"}, [{"2"}, {"3"}]
        )

    def test_detail_override_only_changes_candidate_opening(self):
        original, candidate = Mock(), Mock()
        original.call.return_value = page("A")
        candidate.call.return_value = page("A", "B", cursor="more")
        counts = replay_queries(
            original, candidate, [lookup("A", detail="full", include_partial=True)],
            {"A": "1", "B": "2"}, [{"2"}], candidate_detail="overview",
        )
        original.call.assert_called_once_with(
            "recall", dict(WHEN, query="mill", detail="full", include_partial=True)
        )
        candidate.call.assert_called_once_with(
            "recall", dict(WHEN, query="mill", detail="overview", include_partial=True)
        )
        self.assertEqual(counts["candidate_facts_first_page"], 1)

    def test_keeps_both_clocks_and_window_but_uses_fresh_cursor_and_snapshot(self):
        original = Mock()
        original.call.side_effect = [
            page("A", cursor="next"),
            page("B"),
            page("A", "B", "C"),
        ]
        window = {"axis": "observation", "from": "2025-01-01"}
        counts = self.replay(original, [lookup("A", more=True, window=window)])
        self.assertEqual(
            original.call.call_args_list,
            [
                call("recall", dict(WHEN, query="mill", window=window)),
                call("recall", {"cursor": "next"}),
                call(
                    "recall",
                    {
                        "query": "mill",
                        "window": window,
                        "snapshot": "local",
                        "include_partial": True,
                    },
                ),
            ],
        )
        self.assertEqual(counts["facts_first_page"], 0)
        self.assertEqual(counts["facts_after_pages"], 1)
        self.assertEqual(counts["facts_after_expansion"], 2)

    def test_compares_the_same_query_without_any_judge_or_source_ids(self):
        original = Mock()
        original.call.return_value = page()
        candidate = Mock()
        candidate.call.return_value = page("B")
        counts = self.replay(original, [lookup()], candidate)
        candidate.call.assert_called_once_with("recall", dict(WHEN, query="mill"))
        original.call.assert_called_once()
        self.assertEqual(counts["new_nonempty"], 1)
        self.assertEqual(counts["candidate_facts_first_page"], 1)

    def test_catches_dropped_source_even_when_total_does_not_change(self):
        original = Mock()
        original.call.return_value = page("B")
        candidate = Mock()
        candidate.call.return_value = page("C")
        counts = self.replay(original, [lookup("B", include_partial=True)], candidate)
        self.assertEqual(counts["query_fact_losses"], 1)
        self.assertEqual(counts["query_fact_gains"], 1)
        self.assertEqual(counts["prefix_losses"], 1)

    def test_contextual_reads_are_never_replayed_as_new_queries(self):
        original = Mock()
        counts = self.replay(
            original,
            [
                {
                    "tool": "recall",
                    "args": {"cursor": "x"},
                    "result": page("A")["structuredContent"],
                },
                {
                    "tool": "recall",
                    "args": {"ids": ["A"]},
                    "result": page("A")["structuredContent"],
                },
                {
                    "tool": "recall",
                    "args": {"query": "test"},
                    "result": {"isError": True},
                },
                {"tool": "calendar", "args": {}, "result": {}},
            ],
        )
        self.assertEqual(counts["replayed_queries"], 0)
        original.call.assert_not_called()

    def test_rejects_a_changed_first_page_before_using_a_candidate(self):
        original = Mock()
        original.call.return_value = page("C")
        candidate = Mock()
        with self.assertRaisesRegex(ValueError, "first page"):
            self.replay(original, [lookup("A")], candidate)
        candidate.call.assert_not_called()

    def test_rejects_a_changed_recording_time(self):
        original = Mock()
        original.call.return_value = page("A", known_at=WHEN["valid_at"])
        with self.assertRaisesRegex(ValueError, "clock"):
            self.replay(original, [lookup("A")])

    def test_rejects_repeated_cursor_instead_of_counting_incomplete_read(self):
        original = Mock()
        original.call.return_value = page("A", cursor="next")
        with self.assertRaisesRegex(ValueError, "cursor"):
            self.replay(original, [lookup("A", more=True)])

    def test_supplement_cannot_silently_displace_a_strict_source(self):
        original = Mock()
        original.call.side_effect = [page("A"), page("B")]
        with self.assertRaisesRegex(ValueError, "prefix"):
            self.replay(original, [lookup("A")])
