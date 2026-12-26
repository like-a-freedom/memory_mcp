"""Rehearse the public control design without starting a memory server."""

import contextlib
import io
import json
import subprocess
import sys
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import Mock, patch

from quote_probe import run


class RecordedProbe(unittest.TestCase):
    def setUp(self):
        tmp = TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.output = Path(tmp.name) / "probe"
        self.peer = Mock(tools=[])
        self.peer.call.side_effect = self.respond
        self.after = "2024-01-03T00:00:00Z"

    def respond(self, tool, args):
        if tool == "remember":
            self.items = [{"id": str(i), **row} for i, row in enumerate(args["items"])]
            return {
                "structuredContent": {
                    "results": [
                        {"id": item["id"], "index": i, "status": "stored"}
                        for i, item in enumerate(self.items)
                    ]
                }
            }
        page = {
            "valid_at": "2024-01-01T00:00:00Z",
            "known_at": self.after,
            "snapshot": "pin",
        }
        if "ids" in args:
            page["items"] = self.items
        elif args == {"cursor": "next"}:
            page.update(items=self.items[1:2], known_at=self.continuation_time)
        elif args.get("snapshot") == "pin":
            page.update(items=self.items[:1], cursor="next")
        else:
            raise AssertionError("Unexpected selection")
        return {"structuredContent": page}

    def execute(self):
        with (
            patch("quote_probe.Server", return_value=self.peer),
            contextlib.redirect_stdout(io.StringIO()),
        ):
            run(Path(sys.executable), self.output)

    def test_refuses_a_continuation_that_changes_the_recording_cutoff(self):
        self.continuation_time = "2025-01-01T00:00:00Z"
        with self.assertRaisesRegex(ValueError, "cutoff"):
            self.execute()
        self.peer.close.assert_called_once_with()

    def test_both_pinned_searches_retain_the_second_page_in_the_output(self):
        self.continuation_time = self.after
        self.execute()
        rows = (self.output / "results.jsonl").read_text().splitlines()
        case = json.loads(rows[0])
        self.assertEqual(len(case["first"]["pages"]), 2)
        self.assertEqual(case["first"]["hits"], ["en.plain", "en.straight"])
        self.assertEqual(case["first"], case["repeat"])
        self.assertTrue(case["stable_membership"])

    def test_server_refusal_aborts_and_closes_without_exposing_raw_reply(self):
        def refuse_read(tool, args):
            if tool == "remember":
                return self.respond(tool, args)
            return {"isError": True, "content": [{"text": "private"}]}

        self.peer.call.side_effect = refuse_read
        with self.assertRaisesRegex(ValueError, "Recall refused") as caught:
            self.execute()
        self.assertNotIn("private", str(caught.exception))
        self.peer.close.assert_called_once_with()


class QuoteProbeCLI(unittest.TestCase):
    def test_plan_covers_both_languages_and_search_fields_without_server(self):
        output = subprocess.check_output(
            [
                sys.executable,
                "-B",
                Path(__file__).with_name("quote_probe.py"),
                "--binary",
                "/nonexistent/memory_mcp",
                "--plan",
            ],
            timeout=15,
        )
        design = json.loads(output)
        sources = design["sources"]
        self.assertEqual(len(sources), len({v["key"] for v in sources}))
        cases = design["cases"]
        labels = {(c["language"], c["field"], c["case"]) for c in cases}
        self.assertEqual(len(labels), len(cases))
        self.assertEqual(
            labels,
            {
                (language, field, case)
                for language in ("en", "ru")
                for field in ("query", "hints")
                for case in (
                    "plain",
                    "straight",
                    "curly",
                    "guillemets",
                    "repeated_plain",
                    "repeated_quoted",
                    "missing_quoted",
                    "straight_open",
                    "straight_close",
                    "curly_open",
                    "curly_close",
                    "guillemets_open",
                    "guillemets_close",
                    "code",
                    "code_quoted",
                    "code_outer",
                    "not",
                    "no",
                    "never",
                    "without",
                    "except",
                )
            },
        )
