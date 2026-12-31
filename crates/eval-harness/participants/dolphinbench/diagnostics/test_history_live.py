"""Small, deterministic controls on the workspace stdio server. No agent or judge."""

import os
import unittest
from itertools import product
from pathlib import Path
from unittest.mock import Mock

from diagnostics.history_probe import (
    call,
    day,
    history,
    isolated,
    period,
    project,
    record,
    scan,
)
from quote_probe import plan
from replay_evidence import current_binary


def texts(ids, rows):
    return {uid: row["content"] for uid, row in zip(ids, rows, strict=True)}


class ShortSourceChecks(unittest.TestCase):
    def test_terminal_prefix_cannot_prove_a_full_read(self):
        server = Mock()
        server.call.return_value = {
            "structuredContent": {
                "valid_at": day(1),
                "known_at": day(2),
                "snapshot": "pin",
                "start_index": 0,
                "source_offset": 0,
                "limitations": [],
                "items": [{"id": "s", "content": "A"}],
            }
        }
        with self.assertRaisesRegex(ValueError, "Incomplete short source"):
            scan(server, {"s": "Atlas"}, {"ids": ["s"], "detail": "full"})


class HistoryChecks(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.binary = Path(os.environ["MEMORY_MCP_BINARY"]).resolve(strict=True)
        cls.enterClassContext(current_binary(cls.binary))

    def test_balanced_quotes_keep_the_bilingual_phrase_controls(self):
        design = plan()
        rows = [{"content": r["content"]} for r in design["sources"]]
        with isolated(self.binary) as server:
            ids = record(server, rows)
            sources = texts(ids, rows)
            _, pin, _ = scan(server, sources, {"ids": ids[:1]})
            by_key = {
                row["key"]: uid for row, uid in zip(design["sources"], ids, strict=True)
            }
            variants = (
                "plain",
                "straight",
                "curly",
                "guillemets",
                "reordered",
                "reordered_other_quote",
                "repeated",
            )
            # Unquoted four-term hints also admit the three partial controls.
            partials = ("missing_first", "missing_second", "missing_topic")
            expected = {
                ("query", "plain"): variants,
                ("query", "straight"): variants,
                ("query", "repeated_plain"): variants,
                ("query", "repeated_quoted"): variants,
                ("hints", "plain"): variants + partials,
                ("hints", "repeated_plain"): variants + partials,
                ("hints", "straight"): variants,
                ("hints", "repeated_quoted"): variants,
            }
            cases = {
                (c["language"], c["field"], c["case"]): c["text"]
                for c in design["cases"]
            }
            for lang, ((field, name), keys) in product(("en", "ru"), expected.items()):
                with self.subTest(lang=lang, field=field, case=name):
                    args = {field: cases[lang, field, name], "detail": "full"}
                    hits, _, _ = scan(server, sources, args, pin=pin)
                    self.assertCountEqual(
                        hits, [by_key[f"{lang}.{variant}"] for variant in keys]
                    )

    def test_paging_preserves_selection_in_crowded_and_sparse_histories(self):
        for name, reverse in product(("Iveroak", "Равника"), (False, True)):
            with (
                self.subTest(project=name, reverse=reverse),
                isolated(self.binary) as server,
            ):
                case = project(name)
                start = case["start"]
                changes = dict(enumerate(case["notes"], start))
                rows = history(case, 78, changes)
                ids = record(server, rows[::-1] if reverse else rows)
                if reverse:
                    ids.reverse()
                sources = texts(ids, rows)
                correction, workplace = ids[start + 2 : start + 4]
                pair = [correction, workplace]
                direct, pin, _ = scan(
                    server, sources, {"ids": pair, "valid_at": day(80)}
                )
                self.assertEqual(direct, pair)
                topic = case["topic"]
                role = topic + " " + case["roles"][0]
                for selector in (
                    {"query": name, "hints": role},
                    {"hints": name + " " + role},
                    {"query": name, "hints": topic},
                ):
                    args = {**selector, "detail": "overview", "window": period(0, 78)}
                    hits, first, limited = scan(
                        server, sources, {**args, "page_size": 8}, pin=pin
                    )
                    wide, more, wide_limit = scan(
                        server, sources, {**args, "page_size": 16}, pin=pin
                    )
                    self.assertEqual((hits, limited), (wide, wide_limit))
                    self.assertEqual(len(first["items"]), min(8, len(hits)))
                    self.assertEqual(len(more["items"]), min(16, len(hits)))
                    self.assertIn(correction, hits)
                    core, _, _ = scan(
                        server,
                        sources,
                        {**args, "window": period(start, start + 6)},
                        pin=pin,
                    )
                    self.assertTrue(set(pair) <= set(core))
                    self.assertTrue(set(core) <= set(ids[start : start + 6]))

    def test_equal_term_support_at_512_and_513_keeps_the_older_snapshot_readable(self):
        with isolated(self.binary) as server:
            rows = [
                {"content": "Lantern workshop."},
                *(
                    {"content": f"Lantern inspection at the workshop, shift {i}."}
                    for i in range(1, 513)
                ),
            ]
            ids = record(server, rows[:512])
            args = {"hints": "lantern workshop", "detail": "overview", "page_size": 64}
            initial, pin, limited = scan(server, texts(ids, rows[:512]), args)
            self.assertTrue(limited)
            self.assertEqual(initial[0], ids[0])
            ids.extend(record(server, rows[512:]))
            sources = texts(ids, rows)
            current, _, limited = scan(server, sources, args)
            self.assertTrue(limited)
            self.assertEqual(current[0], ids[-1])
            replay, _, _ = scan(server, sources, args, pin=pin)
            self.assertEqual(replay, initial)
            self.assertEqual(scan(server, sources, {"ids": ids[:1]})[0], ids[:1])

    def test_retracted_assignment_hides_its_update_but_preserves_an_independent_exception(
        self,
    ):
        with isolated(self.binary) as server:
            assignment, exception = record(
                server,
                [
                    {
                        "content": "Iveroak scaffold foreman assigned to north bay",
                        "observed_at": day(1),
                    },
                    {
                        "content": "Iveroak scaffold exception for north bay crane only",
                        "observed_at": day(3),
                    },
                ],
            )
            (correction,) = record(
                server,
                [
                    {
                        "content": "Iveroak scaffold foreman reassigned to south bay",
                        "observed_at": day(2),
                        "based_on": [assignment],
                    }
                ],
            )
            ids = [assignment, correction, exception]
            before = call(
                server, "recall", {"ids": ids, "detail": "full", "valid_at": day(4)}
            )
            self.assertEqual([r["id"] for r in before["items"]], ids)
            self.assertEqual(
                before["items"][1]["attribution"]["based_on"], [assignment]
            )
            result = call(
                server,
                "retract",
                {"ids": [assignment], "reason": "incorrect attribution"},
            )
            self.assertEqual(
                result["results"], [{"id": assignment, "status": "retracted"}]
            )
            after = call(server, "recall", {"ids": ids, "snapshot": before["snapshot"]})
            self.assertEqual(after["items"][:2], [{"status": "unavailable"}] * 2)
            self.assertEqual(after["items"][2]["id"], exception)
            visible = call(
                server,
                "recall",
                {
                    "query": "Iveroak",
                    "snapshot": before["snapshot"],
                    "window": period(2, 4),
                },
            )
            self.assertEqual([r["id"] for r in visible["items"]], [exception])

    def test_observation_window_applies_to_id_reads_on_a_recording_snapshot(self):
        with isolated(self.binary) as server:
            (source,) = record(
                server, [{"content": "Scaffold north bay", "observed_at": day(10)}]
            )
            pinned = call(server, "recall", {"query": "scaffold", "valid_at": day(10)})
            args = {"ids": [source], "snapshot": pinned["snapshot"]}
            outside = call(server, "recall", {**args, "window": period(0, 10)})
            self.assertEqual(outside["items"], [{"status": "unavailable"}])
            inside = call(server, "recall", {**args, "window": period(10, 11)})
            self.assertEqual(inside["items"][0]["id"], source)
            recorded = call(
                server,
                "recall",
                {**args, "window": {**period(10, 11), "axis": "recording"}},
            )
            self.assertEqual(recorded["items"], [{"status": "unavailable"}])
            self.assertEqual(inside["known_at"], pinned["known_at"])

    def test_recall_text_budget_counts_combined_utf8_bytes(self):
        with isolated(self.binary) as server:
            args = {"query": "я" * 1024, "hints": "a" * 2048}
            self.assertEqual(call(server, "recall", args)["items"], [])
            result = server.call("recall", {**args, "query": args["query"] + "я"})
            self.assertTrue(result["isError"])
            self.assertEqual(result["structuredContent"]["code"], "invalid_arguments")
