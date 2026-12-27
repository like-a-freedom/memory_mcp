import unittest

from first_search.search import verify
from first_search.test_search import HISTORY


class Replay(unittest.TestCase):
    def setUp(self):
        items = [
            {"id": str(i), "content": t, "observed_at": f"2025-02-0{i}T00:00:00Z"}
            for i, t in enumerate(HISTORY["messages"], 1)
        ]
        window = {
            "axis": "observation",
            "from": "2025-02-01T00:00:00Z",
            "before": "2025-04-01T00:00:00Z",
        }
        ref = {
            "snapshot": "s",
            "valid_at": "2025-02-28T00:00:00Z",
            "known_at": "2026-03-04T00:00:00Z",
            "window": dict(window, inferred=False),
            "start_index": 0,
            "source_offset": 0,
            "items": items + [{"status": "unavailable"}] * 3,
        }
        hints = [
            "Saffron spindle",
            "Saffron spindle Which kiln serves our workshop?",
            "Saffron spindle Where will the studio fire pieces?",
            "Saffron spindle",
        ]
        self.wire = {
            "receipts": [
                {"id": str(i + 1), "status": "stored", "index": i} for i in range(9)
            ],
            "withdrawn": [{"id": "9", "status": "retracted"}],
            "reference": ref,
            "searches": [
                {
                    "args": {
                        "snapshot": "s",
                        "window": window,
                        "detail": "full",
                        "hints": h,
                    },
                    "page": dict(ref, items=items[:1]),
                    "us": 112,
                }
                for h in hints
            ],
        }
        self.page = self.wire["searches"][1]["page"]

    def replay(self):
        return verify(HISTORY, self.wire, mirror=False, topic_first=True)

    def test_withdrawn_note_must_be_unavailable_in_reference(self):
        self.wire["reference"]["items"][-1] = {"id": "9", "content": "withdrawn"}
        with self.assertRaisesRegex(ValueError, "visibility"):
            self.replay()

    def test_returned_passage_must_equal_the_addressed_source(self):
        self.page["items"] = [dict(self.page["items"][0], content="Saffron spindle")]
        with self.assertRaisesRegex(ValueError, "passage"):
            self.replay()

    def test_page_boundary_is_not_a_complete_reply(self):
        self.page["cursor"] = "next"
        with self.assertRaisesRegex(ValueError, "page"):
            self.replay()

    def test_oversized_visible_record_stops_instead_of_truncating(self):
        big = "Ж" * 114
        history = {**HISTORY, "messages": [big, *HISTORY["messages"][1:]]}
        self.wire["reference"]["items"][0]["content"] = big
        with self.assertRaisesRegex(ValueError, "byte"):
            verify(history, self.wire, mirror=False, topic_first=True)

    def test_recorded_time_cannot_be_negative(self):
        self.wire["searches"][0]["us"] = -1
        with self.assertRaisesRegex(ValueError, "duration"):
            self.replay()

    def test_missing_passages_preserve_the_same_three_slots(self):
        self.page["items"] = []
        _, expanded = self.replay()[0]
        self.assertEqual(
            (expanded.order, expanded.used, expanded.slots),
            ("", 0, ("null" + " " * 252,) * 3),
        )

    def test_duplicate_hit_cannot_consume_two_slots(self):
        self.page["items"] *= 2
        with self.assertRaisesRegex(ValueError, "passage"):
            self.replay()

    def test_clock_drift_between_phrasings_stops_the_trial(self):
        self.page["known_at"] = "2026-03-04T00:00:00.001Z"
        with self.assertRaisesRegex(ValueError, "clock"):
            self.replay()

    def test_a_leaked_keyword_changes_the_registered_query(self):
        self.wire["searches"][3]["args"]["hints"] += " extra"
        with self.assertRaisesRegex(ValueError, "arguments"):
            self.replay()

    def test_swapping_write_order_without_swapping_receipts_fails(self):
        with self.assertRaisesRegex(ValueError, "visibility"):
            verify(HISTORY, self.wire, mirror=True, topic_first=False)

    def test_a_third_search_is_not_a_valid_pair(self):
        self.wire["searches"].append(self.wire["searches"][0])
        with self.assertRaises(ValueError):
            self.replay()

    def test_paired_report_separates_mirrored_readings_without_double_charging(self):
        from copy import deepcopy

        from first_search.run import tables

        reverse = deepcopy(self.wire)
        reverse["receipts"] = [
            dict(r, index=i) for i, r in enumerate(reversed(reverse["receipts"]))
        ]
        reverse["searches"].reverse()
        key = {
            "topic": HISTORY["topic"],
            "kind": "current",
            "required": "A",
            "obsolete": "",
            "unrelated": "BCDEF",
            "clues": ["kiln", "studio"],
            "bridge": "",
        }
        rows, pairs, groups = tables([HISTORY], [key], [self.wire, reverse])
        self.assertEqual((len(rows), len(pairs), len(groups)), (8, 8, 2))
        self.assertEqual(
            [r["arm"] for r in rows if r["first"]],
            ["topic", "question", "question", "topic"],
        )
        self.assertEqual([g["topic_complete"] for g in groups], [4, 4])

    def test_incomplete_report_is_not_an_experiment(self):
        from first_search.run import tables

        with self.assertRaisesRegex(ValueError, "sessions"):
            tables([HISTORY], [], [self.wire])

    def test_partial_keyword_match_can_still_return_the_full_passage(self):
        self.page["items"] = [
            dict(self.page["items"][0], partial_match=True, preview_offset=0)
        ]
        self.page["limitations"] = ["search_hints"]
        self.assertEqual(self.replay()[0][1].order, "A")

    def test_truncation_without_a_cursor_is_not_a_complete_ranking(self):
        self.page["limitations"] = ["search_hints", "truncated", "selection_limit"]
        with self.assertRaisesRegex(ValueError, "truncation"):
            self.replay()

    def test_conflict_cannot_reference_the_withdrawn_note(self):
        self.page["conflicts"] = [
            [{"source_id": "9", "claim_id": "c"}, {"source_id": "1", "claim_id": "d"}]
        ]
        with self.assertRaisesRegex(ValueError, "scope"):
            self.replay()

    def test_excluded_source_cannot_establish_a_subject(self):
        self.page["subject"] = {"bindings": [{"source_id": "7", "name": "Raven"}]}
        with self.assertRaisesRegex(ValueError, "scope"):
            self.replay()

    def test_nested_evidence_cannot_cite_a_future_observation(self):
        self.page["items"] = [
            dict(self.page["items"][0], evidence=[{"source_id": "8", "quote": "Later"}])
        ]
        with self.assertRaisesRegex(ValueError, "scope"):
            self.replay()

    def test_source_preview_without_cursor_stops_replay(self):
        self.page["limitations"] = ["source_preview"]
        with self.assertRaisesRegex(ValueError, "truncation"):
            self.replay()

    def test_collection_stops_at_first_oversized_record(self):
        from unittest.mock import patch

        from first_search.search import capture

        big = "Ж" * 114
        history = {**HISTORY, "messages": [big, *HISTORY["messages"][1:]]}
        self.wire["reference"]["items"][0]["content"] = big
        with patch("first_search.search.Server") as server:
            call = server.return_value.call
            call.side_effect = [
                {"structuredContent": {"results": self.wire["receipts"]}},
                {"structuredContent": {"results": self.wire["withdrawn"]}},
                {"structuredContent": self.wire["reference"]},
                {"structuredContent": self.wire["searches"][0]["page"]},
                AssertionError("Continued past the first byte violation"),
            ]
            with self.assertRaisesRegex(ValueError, "byte"):
                capture("unused", history, mirror=False, topic_first=True)
