"""Independent fixtures for the public two-read comparison."""

import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import Mock

from second_read import compare, histories, results, run, score


def page(*items, offset=0, **extra):
    return {
        "snapshot": "pin",
        "known_at": "2026-03-01T10:00:00Z",
        "valid_at": "2026-03-01T10:00:00Z",
        "source_offset": offset,
        "items": [{"id": key, "content": text} for key, text in items],
        **extra,
    }


class Evidence(unittest.TestCase):
    def test_equivalent_source_preview_and_partial_namesake_are_both_visible(self):
        body = page(
            ("other", "Отдел"),
            other_matches=[{"id": "copy", "preview_offset": 2, "content": "Синий."}],
        )
        result = score(
            [body],
            {"other": "namesake", "copy": "substitute"},
            {"namesake": "Отдел справа.", "substitute": "— Синий."},
            {"substitute": "Синий."},
        )
        self.assertEqual(result, {"base": 0, "qualifier": 1, "wrong": 1, "obsolete": 0})

    def test_contiguous_ranges_can_finish_a_qualifier_at_a_unicode_offset(self):
        pages = [page(("one", "Нужен к")), page(("one", "код."), offset=6)]
        result = score(
            pages,
            {"one": "qualifier"},
            {"qualifier": "Нужен код."},
            {"qualifier": "Нужен код."},
        )
        self.assertEqual(result["qualifier"], 1)

    def test_partial_qualifier_in_same_source_does_not_count(self):
        body = page(("one", "Код 4. Сброс до"))
        notes = {"base": "Код 4.", "qualifier": "Сброс до утра."}
        result = score(
            [body], {"one": "joint"}, {"joint": "Код 4. Сброс до утра."}, notes
        )
        self.assertEqual(result, {"base": 1, "qualifier": 0, "wrong": 0, "obsolete": 0})


TERMS = {"base": "room", "qualifier": "evening", "whole": "evening room"}


class Histories(unittest.TestCase):
    def test_existing_evidence_is_never_overwritten(self):
        with TemporaryDirectory() as output, self.assertRaises(FileExistsError):
            run(Path("unused"), Path(output))

    def test_absence_changes_only_the_condition_in_both_lengths(self):
        notes = {
            "base": "Gate B.",
            "qualifier": "Closed in the evening.",
            "substitute": "Not open at night.",
            "context": "The office is nearby.",
            "wrong": "Gate C.",
            "obsolete": "Replaced last year.",
        }
        cases = dict(histories(notes, "Another site."))
        self.assertEqual(len(cases), 8)
        self.assertEqual(
            cases["absent", "extended"],
            {
                "wrong": "Gate C.",
                "obsolete": "Replaced last year.",
                "base": "Gate B. The office is nearby.",
                "namesake": "Another site.",
            },
        )
        self.assertEqual(
            cases["split", "extended"],
            {
                **cases["absent", "extended"],
                "qualifier": "Closed in the evening. The office is nearby.",
            },
        )


class Reader:
    def __init__(self, opening, reply=None):
        self.opening = opening
        self.reply = reply
        self.requests = []

    def call(self, tool, args):
        if tool != "recall":
            raise AssertionError("Unexpected write")
        self.requests.append(args)
        if len(self.requests) == 1:
            return {"structuredContent": self.opening}
        return {"structuredContent": self.reply or page()}


class Comparison(unittest.TestCase):
    def test_accounting_charges_opening_once_per_path_and_separates_new_risk(self):
        opening = page(("one", "Park rule."))
        reply = page(("two", "Park exception."), ("old", "Previous rule."))
        paths = compare(Reader(opening, reply), "Park", TERMS)
        texts = {
            "base": "Park rule.",
            "qualifier": "Park exception.",
            "obsolete": "Previous rule.",
        }
        mapping = {"one": "base", "two": "qualifier", "old": "obsolete"}
        rows = {r["policy"]: r for r in results(paths, mapping, texts, texts)}
        self.assertEqual(rows["stop"]["complete"], 0)
        self.assertEqual(rows["cursor"]["calls"], 1)
        self.assertEqual(rows["cursor"]["bytes"], rows["stop"]["bytes"])
        self.assertEqual(rows["strict"]["complete"], 1)
        self.assertEqual(rows["strict"]["obsolete"], 1)
        self.assertGreater(rows["strict"]["bytes"], rows["stop"]["bytes"])

    def test_refusal_never_becomes_an_empty_result(self):
        reader = Mock()
        reader.call.return_value = {"isError": True, "structuredContent": {}}
        with self.assertRaisesRegex(ValueError, "refused"):
            compare(reader, "Pilot", TERMS)

    def test_second_read_cannot_move_the_recording_cutoff(self):
        reply = page()
        reply["known_at"] = "2026-03-01T10:00:00.001Z"
        with self.assertRaisesRegex(ValueError, "clock drift"):
            compare(Reader(page(), reply), "Pilot", TERMS)

    def test_limit_counts_both_utf8_replies_even_for_repeated_evidence(self):
        body = page(("one", "Ж" * 4100))
        with self.assertRaisesRegex(ValueError, "byte budget"):
            compare(Reader(body, body), "Pilot", TERMS)

    def test_reverse_offers_only_the_original_cursor_alongside_rule_searches(self):
        reader = Reader(page(("one", "note"), cursor="next"))
        paths = compare(reader, "Pilot", TERMS, reverse=True, rotation=1)
        self.assertEqual(len(paths["cursor"]), 2)
        self.assertEqual(reader.requests[0]["query"], "Pilot evening")
        self.assertIn({"cursor": "next"}, reader.requests)
        self.assertIn(
            {"query": "Pilot", "hints": "room", "snapshot": "pin", "detail": "brief"},
            reader.requests,
        )

    def test_empty_opening_preserves_the_anchor_and_never_manufactures_a_cursor(self):
        reader = Reader(page())
        paths = compare(reader, "Pilot", TERMS)
        self.assertEqual(len(paths["cursor"]), 1)
        self.assertEqual(reader.requests[0], {"query": "Pilot room", "detail": "brief"})
        self.assertCountEqual(
            reader.requests[1:],
            [
                {
                    "query": "Pilot",
                    "hints": "evening",
                    "snapshot": "pin",
                    "detail": "brief",
                },
                {"query": "Pilot evening", "snapshot": "pin", "detail": "brief"},
                {"query": "Pilot evening room", "snapshot": "pin", "detail": "brief"},
            ],
        )
