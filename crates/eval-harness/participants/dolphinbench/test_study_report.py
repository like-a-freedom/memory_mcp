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
        ):
            main()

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
