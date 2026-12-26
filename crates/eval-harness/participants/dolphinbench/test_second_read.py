"""Independent fixtures for the public two-read comparison."""

import unittest
from unittest.mock import Mock

from second_read import compare, histories, results, schedule, score, supplement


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
    def test_partial_preview_cannot_finish_a_strict_passage(self):
        pages = [
            page(("one", "Вход ")),
            page(
                ("two", "Клуб."),
                other_matches=[
                    {
                        "id": "one",
                        "content": "в 5.",
                        "preview_offset": 5,
                        "partial_match": True,
                    }
                ],
            ),
        ]
        texts = {"base": "Вход в 5.", "qualifier": "Клуб."}
        paths = {"strict": [{"page": p, "bytes": 200, "ms": 1.0} for p in pages]}
        (row,) = results(paths, {"one": "base", "two": "qualifier"}, texts, texts)
        self.assertEqual(row["complete"], 1)
        self.assertEqual(row["accepted_base"], 0)
        self.assertEqual(row["accepted_qualifier"], 1)

    def test_neutral_note_does_not_count_as_evidence_or_a_wrong_target(self):
        self.assertEqual(
            score([page(("a", "East."))], {"a": "neutral"}, {"neutral": "East."}, {}),
            {"base": 0, "qualifier": 0, "wrong": 0, "obsolete": 0},
        )

    def test_strict_acceptance_excludes_partial_ranges_before_combining(self):
        body = page(("one", "Noon."), limitations=["partial_matches_only"])
        body["items"][0]["partial_match"] = True
        texts = {"base": "Noon."}
        paths = {"stop": [{"page": body, "bytes": 200, "ms": 1.0}]}
        (row,) = results(paths, {"one": "base"}, texts, texts)
        self.assertEqual(row["base"], 1)
        self.assertEqual(row["accepted_base"], 0)
        self.assertEqual(row["partial_pages"], 1)
        self.assertEqual(row["partial_only_pages"], 1)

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
    def test_supplement_pairs_mirrored_split_with_same_order_neutral(self):
        inputs = {
            "requests": {"p": {"anchor": "P"}},
            "notes": {
                "p": {
                    "base": "Rain.",
                    "qualifier": "Shut.",
                    "context": "By the shed.",
                    "wrong": "Site B.",
                    "obsolete": "Before.",
                    "substitute": "Closed.",
                }
            },
            "namesakes": {"p": "Park B."},
            "neutral": {"p": "Pink."},
        }
        cases = list(schedule(inputs))
        mirrored = [
            c for c in cases if c["order"] == "mirror" and c["length"] == "short"
        ]
        self.assertEqual(len(mirrored), 5)
        self.assertEqual([x["rotation"] for x in cases[:3]], [0, 1, 3])
        self.assertEqual(len(cases), 12)

    def test_equal_character_count_is_insufficient_for_an_equal_byte_control(self):
        with self.assertRaisesRegex(ValueError, "length"):
            list(supplement({"qualifier": "И"}, "Other.", "A"))

    def test_matched_negative_preserves_size_context_and_both_write_orders(self):
        notes = {
            "base": "Rain.",
            "qualifier": "Shut.",
            "context": "By the shed.",
            "wrong": "Site B.",
            "obsolete": "Before.",
            "substitute": "Closed.",
        }
        cases = dict(supplement(notes, "Park B.", "Pink."))
        normal = cases["neutral", "extended", "original"]
        mirror = cases["neutral", "extended", "mirror"]
        self.assertEqual(normal["neutral"], "Pink. By the shed.")
        self.assertEqual(list(mirror.items()), list(reversed(normal.items())))
        self.assertEqual(len(cases), 12)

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
        self.assertEqual(rows["stop"]["bytes"], 150)
        self.assertEqual(rows["strict"]["bytes"], 150 + 195)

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
