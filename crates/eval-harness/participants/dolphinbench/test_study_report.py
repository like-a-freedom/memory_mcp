"""Measure only attributable source visibility on closed agent traces."""

import contextlib
import csv
import hashlib
import io
import json
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

from study_report import exposure, main


def read(*pairs, start=0, **args):
    return {
        "tool": "recall",
        "args": args,
        "result": {
            "items": [{"id": key, "content": value} for key, value in pairs],
            "source_offset": start,
            "valid_at": "2027-01-01T00:00:00Z",
        },
    }


class Exposure(unittest.TestCase):
    def individual(self, calls, prior):
        from study_reads import read_rows

        return list(
            read_rows(
                calls,
                {"X": "1", "Y": "2"},
                {"1": "αβγ", "2": "green"},
                [{"1"}, {"2"}],
                "2027-01-01",
                prior=prior,
            )
        )

    def test_declined_window_never_counts_as_an_applied_filter(self):
        opener = read(("Y", "green"), hints="colour", window={"from": "2026-01-01"})
        opener["result"]["limitations"] = ["ambiguous_axis"]
        (event,) = self.individual([opener], [opener])
        self.assertEqual(event["window_requested"], 1)
        self.assertEqual(event["filtered"], 0)
        self.assertEqual(event["ambiguous_axis"], 1)

    def test_continuation_can_carry_a_filter_without_a_second_request_for_it(self):
        follow = read(("Y", "green"), cursor="private")
        follow["result"]["window"] = {
            "axis": "recording",
            "from": "2026-01-01T00:00:00Z",
        }
        (event,) = self.individual([follow], [follow])
        self.assertEqual(event["window_requested"], 0)
        self.assertEqual(event["filtered"], 1)
        self.assertEqual(event["ambiguous_axis"], 0)

    def test_reads_keep_tool_order_and_only_credit_new_primary_evidence(self):
        first = read(("X", "α"), query="phrase-to-hide", hints="clue-to-hide")
        first["result"]["other_matches"] = [
            {"id": "Y", "content": "green", "preview_offset": 0}
        ]
        first["result"]["cursor"] = "private-cursor"
        later = read(("X", "αβγ"), ("Y", "green"), cursor="private-cursor")
        calls = [{"tool": "calendar"}, first, later]
        opening, follow = self.individual(calls, calls[:2])
        self.assertEqual(opening["order"], 2)
        self.assertEqual(opening["when"], "before")
        self.assertEqual(opening["selector"], "query_hints")
        self.assertEqual(opening["new_facts"], 1)
        self.assertEqual(opening["listed_previews"], 1)
        self.assertEqual(opening["source_bytes"], len("α".encode()))
        self.assertEqual(opening["more"], 1)
        self.assertEqual(follow["when"], "not_before")
        self.assertEqual(follow["linked_facts"], 2)
        self.assertEqual(follow["new_facts"], 1)
        self.assertEqual(follow["selector"], "cursor")
        self.assertNotRegex(json.dumps([opening, follow]), "green|private|hide")

    def test_refusals_do_not_become_empty_search_results_or_export_bad_input(self):
        failed = {
            "tool": "recall",
            "args": {
                "hints": "private",
                "detail": "private",
                "snapshot": "private",
                "known_at": "private",
            },
            "result": {
                "isError": True,
                "structuredContent": {
                    "code": "invalid_arguments",
                    "message": "private",
                },
            },
        }
        (row,) = self.individual([failed], None)
        self.assertEqual(row["when"], "no_action")
        self.assertEqual(row["clock_conflict"], 1)
        self.assertEqual(row["invalid_arguments"], 1)
        self.assertEqual(row["failed"], 1)
        self.assertNotIn("empty", row)
        self.assertNotIn("private", json.dumps(row))

    def test_repeated_search_does_not_inflate_attribution(self):
        call = read(("X", "αβ"), hints="letters")
        first, repeat = self.individual([call, call], [])
        self.assertEqual(first["when"], "not_before")
        self.assertEqual(repeat["new_facts"], 0)
        self.assertEqual(repeat["linked_facts"], 1)

    def test_one_statement_can_be_listed_for_two_facts(self):
        from study_report import annotations

        self.assertEqual(
            annotations([{"1", "2"}, {"2"}], {"2", "3"}),
            dict(
                listed_sources=2,
                stored_listed_sources=1,
                facts_with_stored_source=2,
                shared_source=1,
            ),
        )

    def test_no_single_statement_covers_disjoint_lists(self):
        from study_report import annotations

        self.assertEqual(
            annotations([{"1"}, {"2"}], {"1"}),
            dict(
                listed_sources=2,
                stored_listed_sources=1,
                facts_with_stored_source=1,
                shared_source=0,
            ),
        )

    def test_count_returned_listed_statements_once_even_when_facts_overlap(self):
        page = read(("X", "αβγ"), ("Z", "orange"), hints="fruit")
        page["result"]["other_matches"] = [
            {"id": "Y", "content": "green", "preview_offset": 0}
        ]
        result = exposure(
            [page, read(("X", "αβγ"), ids=["X"])],
            {"X": "1", "Y": "2", "Z": "3"},
            {"1": "αβγ", "2": "green", "3": "orange"},
            [{"1"}, {"1", "2"}],
            "2027-01-01",
        )
        self.assertEqual(result["facts_with_source"], 2)
        self.assertEqual(result["listed_sources_seen"], 1)
        self.assertEqual(result["listed_sources_with_previews"], 2)
        self.assertEqual(result["listed_sources_full"], 1)

    def measure(self, calls):
        return exposure(
            calls,
            {"X": "1", "Y": "2", "Z": "3"},
            {"1": "αβγ", "2": "green", "3": "orange"},
            [{"1", "2"}, {"3"}],
            "2027-01-01",
        )

    def test_each_preview_has_its_own_scalar_offset(self):
        call = read(("X", "βγ"), ("Z", "ange"), query="colors", detail="overview")
        call["result"]["items"][0]["preview_offset"] = 1
        call["result"]["items"][1]["preview_offset"] = 2
        result = self.measure([call])
        self.assertEqual(result["facts_with_source"], 2)
        self.assertEqual(result["facts_with_full_source"], 0)

    def test_fragment_counts_as_a_source_but_not_full_text(self):
        result = self.measure([read(("X", "βγ"), start=1, cursor="next")])
        self.assertEqual(result["facts_with_source"], 1)
        self.assertEqual(result["facts_with_full_source"], 0)

    def test_overlapping_reads_merge_and_repeated_sources_count_once_per_fact(self):
        result = self.measure(
            [
                read(("X", "αβ"), query="first"),
                read(("X", "βγ"), ("Y", "green"), start=1, cursor="next"),
                read(("X", "αβγ"), ids=["X"]),
            ]
        )
        self.assertEqual(result["facts_with_full_source"], 1)
        self.assertEqual(result["facts_with_source"], 1)
        self.assertEqual(result["distinct_sources"], 2)

    def test_gap_cannot_be_filled_by_duplicate_characters(self):
        result = self.measure(
            [read(("X", "α")), read(("X", "α")), read(("X", "γ"), start=2)]
        )
        self.assertEqual(result["facts_with_full_source"], 0)

    def test_follow_up_can_supply_a_missing_source_after_an_empty_search(self):
        lead = read(("Y", "green"), hints="color")
        lead["result"]["limitations"] = ["selection_limit", "partial_matches_only"]
        counts = self.measure(
            [read(query="missing"), lead, read(("Z", "orange"), cursor="next")]
        )
        self.assertEqual(counts["empty_first_query"], 1)
        self.assertEqual(counts["facts_first_query"], 0)
        self.assertEqual(counts["facts_with_source"], 2)
        self.assertEqual(counts["limited_queries"], 1)
        self.assertEqual(counts["partial_only_queries"], 1)

    def test_first_successful_opening_excludes_clock_refusals_and_preview_hits(self):
        refused = {
            "tool": "recall",
            "args": {
                "query": "fruit",
                "snapshot": "token",
                "valid_at": "2027-01-01T00:00:00Z",
            },
            "result": {"isError": True},
        }
        page = read(("X", "αβγ"), query="letters")
        page["result"]["other_matches"] = [
            {"id": "Z", "content": "orange", "preview_offset": 0}
        ]
        counts = self.measure([refused, page])
        self.assertEqual(counts["failed_snapshot_clocks"], 1)
        self.assertEqual(counts["queries"], 1)
        self.assertEqual(counts["empty_first_query"], 0)
        self.assertEqual(counts["facts_first_query"], 1)
        self.assertEqual(counts["facts_with_previews"], 2)

    def test_addressed_read_alone_has_no_first_search(self):
        counts = self.measure([read(("X", "αβγ"), ids=["X"])])
        self.assertIsNone(counts["empty_first_query"])
        self.assertIsNone(counts["facts_first_query"])

    def test_unrelated_or_failed_reads_never_fill_a_fact(self):
        result = self.measure(
            [
                read(query="abc"),
                {"tool": "recall", "args": {}, "result": {"isError": True}},
                {"tool": "list", "result": {"items": [{"id": "Z"}]}},
            ]
        )
        self.assertEqual(result["facts_with_source"], 0)
        self.assertEqual(result["failed_reads"], 1)
        self.assertEqual(result["empty_reads"], 1)

    def test_rejects_misattributed_source_text(self):
        with self.assertRaisesRegex(ValueError, "source"):
            self.measure([read(("Y", "red"))])

    def test_rejects_unknown_source(self):
        with self.assertRaisesRegex(ValueError, "source"):
            self.measure([read(("other", "α"))])

    def test_unavailable_positions_on_an_addressed_read_are_skipped(self):
        call = read(("Y", "green"), ids=["unknown", "Y"])
        call["result"]["items"].insert(0, {"status": "unavailable"})
        result = self.measure([call])
        self.assertEqual(result["facts_with_full_source"], 1)
        self.assertEqual(result["distinct_sources"], 1)

    def test_a_search_cannot_include_an_unavailable_position(self):
        call = read(query="grain")
        call["result"]["items"] = [{"status": "unavailable"}]
        with self.assertRaisesRegex(ValueError, "source"):
            self.measure([call])

    def test_preview_cannot_use_an_unavailable_placeholder(self):
        call = read(("X", "α"), cursor="next")
        call["result"]["other_matches"] = [{"status": "unavailable"}]
        with self.assertRaisesRegex(ValueError, "source"):
            self.measure([call])


class ReplayReceipts(unittest.TestCase):
    """Run the report entrypoint against a closed study with controlled readers."""

    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        out = Path(tmp.name)
        self.original = out / "reference"
        self.candidate = out / "candidate"
        self.original.write_bytes(b"reference")
        self.candidate.write_bytes(b"candidate")
        self.binary_hash = hashlib.sha256(b"reference").hexdigest()
        plan = {
            "contrast": "server",
            "servers": {"baseline": self.binary_hash, "candidate": "other"},
            "judge": "gpt-6-luna",
            "max_responses": 1,
        }
        (out / "schedule.json").write_text(json.dumps(plan))
        (out / "grades.json").write_text("{}")
        (out / "attempts.json").write_text("{}")
        self.argv = [
            "study_report",
            "--output",
            str(out),
            "--stores",
            str(out),
            "--replay-binary",
            str(self.original),
            "--candidate-binary",
            str(self.candidate),
        ]
        self.csv = io.StringIO()
        self.progress = io.StringIO()

    def report(self, read_rows):
        runner = SimpleNamespace(run_lock=contextlib.nullcontext)
        with (
            patch("sys.argv", self.argv),
            patch.dict("sys.modules", {"harness.runner": runner}),
            patch("study_report.isolated_env"),
            patch("study_report.local_backend", contextlib.nullcontext),
            patch("study_report.verify", return_value={}),
            patch("study_report.grade", return_value={}),
            patch("study_report.rows", side_effect=read_rows),
            contextlib.redirect_stdout(self.csv),
            contextlib.redirect_stderr(self.progress),
        ):
            main()

    def test_source_visibility_uses_one_pinned_server(self):
        self.argv = self.argv[:-4] + ["--probe-visibility", str(self.candidate)]

        def capture(*_args, **kw):
            self.assertTrue(kw["probe_visibility"])
            return [{"order": 0, "when": "anchor"}]

        self.report(capture)
        (row,) = csv.DictReader(io.StringIO(self.csv.getvalue()))
        self.assertEqual(
            row["candidate_sha256"],
            hashlib.sha256(self.candidate.read_bytes()).hexdigest(),
        )
        self.assertEqual(row["when"], "anchor")

    def test_continuations_use_one_pinned_server(self):
        self.argv = self.argv[:-4] + ["--probe-continuations", str(self.original)]

        def capture(*_args, **kw):
            self.assertTrue(kw["probe_continuations"])
            return [{"order": 2, "selector": "cursor"}]

        self.report(capture)
        (row,) = csv.DictReader(io.StringIO(self.csv.getvalue()))
        self.assertEqual(row["candidate_sha256"], self.binary_hash)
        self.assertEqual(row["order"], "2")

    def test_openings_use_a_pinned_executable_without_a_second_server(self):
        self.argv = self.argv[:-4] + ["--probe-openings", str(self.candidate)]

        def capture(*_args, **kw):
            self.assertTrue(kw["probe_openings"])
            return [{"probe": "original"}, {"probe": "overview"}]

        self.report(capture)
        first, second = csv.DictReader(io.StringIO(self.csv.getvalue()))
        self.assertEqual(
            first["candidate_sha256"], hashlib.sha256(b"candidate").hexdigest()
        )
        self.assertEqual(second["candidate_sha256"], first["candidate_sha256"])
        self.assertNotIn("original_sha256", first)

    def test_long_replay_shows_only_aggregate_progress_outside_the_csv(self):
        self.report(
            lambda *_a, **_kw: [
                {"replayed_queries": 2, "task": "private-key"},
                {"status": "incomplete"},
                {"replayed_queries": 1},
            ]
        )
        self.assertIn("3 rows | 3 searches", self.progress.getvalue())
        self.assertNotIn("private-key", self.progress.getvalue())
        self.assertEqual(len(list(csv.DictReader(io.StringIO(self.csv.getvalue())))), 3)

    def test_per_read_route_cannot_mix_replayed_queries_with_actor_evidence(self):
        self.argv.append("--by-read")
        with self.assertRaises(SystemExit) as exc:
            self.report(lambda *_a, **_kw: [])
        self.assertEqual(exc.exception.code, 2)
        self.assertIn("--by-read", self.progress.getvalue())
        self.assertIn("--replay-binary", self.progress.getvalue())

    def test_check_export_is_an_independent_offline_view(self):
        self.argv = self.argv[:5] + ["--by-check"]

        def capture(*_args, **kw):
            self.assertTrue(kw["by_check"])
            self.assertFalse(kw["by_read"])
            self.assertIsNone(kw["servers"])
            return [{"stage": "blocked_direct", "matched": None}]

        self.report(capture)
        self.assertEqual(self.csv.getvalue(), "stage,matched\nblocked_direct,\n")

    def test_per_read_route_exports_the_recorded_series(self):
        self.argv = self.argv[:5] + ["--by-read"]

        def capture(*_args, **kw):
            self.assertTrue(kw["by_read"])
            self.assertIsNone(kw["servers"])
            return [{"selector": "query", "order": 2}]

        self.report(capture)
        self.assertEqual(self.csv.getvalue(), "selector,order\nquery,2\n")

    def test_before_action_is_only_an_offline_replay_scope(self):
        self.argv = self.argv[:5] + ["--replay-before-action"]
        with self.assertRaises(SystemExit) as exc:
            self.report(lambda *_a, **_kw: [])
        self.assertEqual(exc.exception.code, 2)
        self.assertIn("requires --replay-binary", self.progress.getvalue())

    def test_before_action_labels_the_replayed_rows_only(self):
        self.argv.append("--replay-before-action")

        def capture(*_args, **kw):
            self.assertTrue(kw["replay_before_action"])
            return [{"replayed_queries": 0}, {"checked_action_requested": 0}]

        self.report(capture)
        before, missing = csv.DictReader(io.StringIO(self.csv.getvalue()))
        self.assertEqual(before["replay_scope"], "before_action")
        self.assertEqual(missing["replay_scope"], "")

    def test_records_the_two_executables_only_on_replayed_rows(self):
        self.report(
            lambda *_a, **_kw: [{"replayed_queries": 1}, {"status": "incomplete"}]
        )
        first, second = csv.DictReader(io.StringIO(self.csv.getvalue()))
        self.assertEqual(first["original_sha256"], self.binary_hash)
        self.assertEqual(
            first["candidate_sha256"], hashlib.sha256(b"candidate").hexdigest()
        )
        self.assertEqual(second["original_sha256"], "")
        self.assertEqual(second["candidate_sha256"], "")

    def test_candidate_replacement_stops_output(self):
        def changed(*args, **kwargs):
            self.candidate.write_bytes(b"changed")
            return [{"replayed_queries": 1}]

        with self.assertRaisesRegex(ValueError, "binary"):
            self.report(changed)
        self.assertEqual(self.csv.getvalue(), "")

    def test_original_replacement_stops_output(self):
        def changed(*args, **kwargs):
            self.original.write_bytes(b"changed")
            return [{"replayed_queries": 1}]

        with self.assertRaisesRegex(ValueError, "binary"):
            self.report(changed)
        self.assertEqual(self.csv.getvalue(), "")


class ReplaySelection(unittest.TestCase):
    def test_paired_replay_only_uses_openings_from_the_given_binary(self):
        from study_report import replay_arms

        plan = {
            "contrast": "server",
            "servers": {"baseline": "abc", "candidate": "def"},
        }
        self.assertEqual(replay_arms(plan, "def"), {"candidate"})

    def test_legacy_replay_still_requires_the_scheduled_executable(self):
        from study_report import replay_arms

        with self.assertRaisesRegex(ValueError, "original server"):
            replay_arms({"contrast": "memory", "server": "abc"}, "other")


class DecisionEvidence(unittest.TestCase):
    def test_reads_requested_alongside_an_action_cannot_inform_it(self):
        from study_report import before_action

        messages = [
            {"role": "assistant", "tool_calls": [{"id": "a"}]},
            {"role": "tool", "tool_call_id": "a"},
            {"role": "assistant", "tool_calls": [{"id": "b"}, {"id": "c"}]},
            {"role": "tool", "tool_call_id": "b"},
            {"role": "tool", "tool_call_id": "c"},
        ]
        first = read(("X", "earlier"))
        calls = [first, read(("Y", "parallel")), {"tool": "book"}]
        self.assertEqual(before_action(messages, calls, {"book"}), [first])

    def test_missing_action_is_distinct_from_no_prior_read(self):
        from study_report import before_action

        messages = [
            {"role": "assistant", "tool_calls": [{"id": "a"}]},
            {"role": "tool", "tool_call_id": "a"},
        ]
        self.assertIsNone(before_action(messages, [{"tool": "list"}], {"book"}))

    def test_action_without_prior_read_has_an_empty_prefix(self):
        from study_report import before_action

        messages = [
            {"role": "assistant", "tool_calls": [{"id": "a"}]},
            {"role": "tool", "tool_call_id": "a"},
        ]
        self.assertEqual(before_action(messages, [{"tool": "book"}], {"book"}), [])


class ReadStrategy(unittest.TestCase):
    def test_discovery_counts_each_opening_once_including_required_terms(self):
        calls = [
            read(hints="harbor berth 4"),
            read(("X", "dock"), query="pier 9", hints="cargo 7"),
            read(("X", "dock"), cursor="next"),
            {"tool": "recall", "args": {"hints": ""}, "result": {"isError": True}},
        ]
        counts = exposure(calls, {"X": "1"}, {"1": "dock"}, [{"1"}], "2027-01-01")
        self.assertEqual(counts["queries"], 2)
        self.assertEqual(counts["hint_queries"], 2)
        self.assertEqual(counts["constrained_hint_queries"], 1)
        self.assertEqual(counts["digit_queries"], 2)
        self.assertEqual(counts["empty_digit_queries"], 1)
        self.assertEqual(counts["partial_queries"], 0)

    def test_supplementary_preview_does_not_count_as_a_primary_or_complete_read(self):
        call = read(("A", "red"), hints="paint colors")
        call["result"]["other_matches"] = [
            {"id": "B", "content": "blue", "preview_offset": 1}
        ]
        counts = exposure(
            [call],
            {"A": "1", "B": "2"},
            {"1": "red", "2": " blue"},
            [{"2"}],
            "2027-01-01",
        )
        self.assertEqual(counts["facts_with_previews"], 1)
        self.assertEqual(counts["facts_with_source"], 0)
        self.assertEqual(counts["facts_with_full_source"], 0)

    def test_supplementary_preview_requires_its_own_verbatim_offset(self):
        call = read(("A", "red"), hints="paint colors")
        call["result"]["other_matches"] = [{"id": "B", "content": "blue"}]
        with self.assertRaisesRegex(ValueError, "Unverified"):
            exposure(
                [call],
                {"A": "1", "B": "2"},
                {"1": "red", "2": " blue"},
                [{"2"}],
                "2027-01-01",
            )

    def test_scanning_and_verifying_one_source_are_separate_reads(self):
        calls = [
            read(("X", "α"), detail="overview", query="letter", include_partial=True),
            read(("X", "αβγ"), ids=["X"], detail="full", snapshot="frozen"),
            read(("Y", "green"), cursor="next"),
        ]
        metrics = exposure(
            calls,
            {"X": "1", "Y": "2"},
            {"1": "αβγ", "2": "green"},
            [{"1"}],
            "2027-01-01",
        )
        self.assertEqual(metrics["overview_reads"], 1)
        self.assertEqual(metrics["id_reads"], 1)
        self.assertEqual(metrics["cursor_reads"], 1)
        self.assertEqual(metrics["partial_queries"], 1)
        self.assertEqual(metrics["snapshot_reads"], 1)
