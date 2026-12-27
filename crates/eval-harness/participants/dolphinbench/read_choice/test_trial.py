import unittest

from read_choice.trial import compare

REQUEST = {"target": "North", "scope": "winter", "hints": "trail crew"}
LINK = "[North | winter | via | Heron | 3 | final]"
VALUE = "[North | Heron | use | Gate 8 | 2 | final]"
TEXTS = {"item": LINK + " " + VALUE}
KEY = {"link": LINK, "assignment": VALUE, "negatives": {}, "value": "Gate 8"}


def record(args, content, **fields):
    page = {
        "items": [{"id": "item", "content": content}],
        "source_offset": 0,
        "start_index": 0,
        "valid_at": "v",
        "known_at": "k",
        "snapshot": "s",
        **fields,
    }
    return {"args": args, "page": page, "us": 420}


def trial():
    first = record(
        {
            "snapshot": "s",
            "query": "North",
            "hints": "trail crew",
            "detail": "overview",
        },
        LINK,
        limitations=["source_preview"],
    )
    second = record({"snapshot": "s", "ids": ["item"], "detail": "full"}, TEXTS["item"])
    return [first, second]


class Trial(unittest.TestCase):
    def test_expanding_a_link_preserves_opening_charges_and_verifies_both_rows(self):
        stop, follow = compare(REQUEST, "overview", TEXTS, KEY, trial())
        self.assertEqual((stop["verified"], follow["verified"]), (0, 1))
        self.assertEqual((stop["calls"], follow["calls"]), (1, 2))
        self.assertEqual((stop["us"], follow["us"]), (420, 840))
        self.assertEqual(follow["choice"], "open")
        self.assertGreater(follow["bytes"], stop["bytes"])

    def test_equal_content_at_a_different_snapshot_invalidates_the_pair(self):
        wire = trial()
        wire[1]["page"]["snapshot"] = "another"
        with self.assertRaisesRegex(ValueError, "snapshot"):
            compare(REQUEST, "overview", TEXTS, KEY, wire)

    def test_substituting_a_known_source_for_a_visible_id_invalidates_replay(self):
        wire = trial()
        wire[1]["args"]["ids"] = ["hidden"]
        with self.assertRaisesRegex(ValueError, "request"):
            compare(REQUEST, "overview", TEXTS, KEY, wire)

    def test_limit_counts_combined_utf8_bytes_including_metadata(self):
        wire = trial()
        wire[0]["page"]["guidance"] = "я" * 4000
        wire[1]["page"]["guidance"] = "я" * 4100
        with self.assertRaisesRegex(ValueError, "budget"):
            compare(REQUEST, "overview", TEXTS, KEY, wire)

    def test_repeated_full_read_must_actually_return_the_requested_source(self):
        wire = trial()
        wire[1]["page"]["items"] = []
        with self.assertRaisesRegex(ValueError, "addressed"):
            compare(REQUEST, "overview", TEXTS, KEY, wire)

    def test_report_distinguishes_a_shifted_preview_from_a_page_cursor(self):
        wire = trial()
        wire[0]["page"]["items"] = [
            {"id": "item", "content": VALUE, "preview_offset": len(LINK) + 1}
        ]
        stop, follow = compare(REQUEST, "overview", TEXTS, KEY, wire)
        self.assertEqual(
            (stop["offset"], stop["cursor"], stop["shortened"]), (1, "none", 1)
        )
        self.assertEqual(follow["new_unsupported"], 0)
        self.assertEqual(follow["lost"], 0)

    def test_expanding_an_old_entry_can_add_an_unsupported_selection(self):
        wire = trial()
        updated = "[North | Heron | use | Gate 6 | 3 | final]"
        key = {
            "link": LINK,
            "assignment": updated,
            "negatives": {"stale": VALUE},
            "value": "Gate 6",
        }
        stop, follow = compare(
            REQUEST, "overview", dict(TEXTS, late=updated), key, wire
        )
        self.assertEqual((stop["abstain"], follow["new_unsupported"]), (1, 1))

    def test_a_repeated_source_on_a_next_source_cursor_is_rejected(self):
        wire = trial()
        wire[0]["page"].update(cursor="more", next_source_offset=0)
        wire[1]["args"] = {"cursor": "more"}
        wire[1]["page"]["start_index"] = 1
        with self.assertRaisesRegex(ValueError, "continuation"):
            compare(REQUEST, "overview", TEXTS, KEY, wire)

    def test_text_continuation_cannot_move_to_another_source(self):
        wire = trial()
        wire[0]["args"]["detail"] = "brief"
        wire[0]["page"].update(
            cursor="more", next_source_offset=len(LINK), limitations=["truncated"]
        )
        wire[1]["args"] = {"cursor": "more"}
        wire[1]["page"].update(
            source_offset=len(LINK), items=[{"id": "other", "content": " " + VALUE}]
        )
        with self.assertRaisesRegex(ValueError, "text continuation"):
            compare(REQUEST, "brief", dict(TEXTS, other=TEXTS["item"]), KEY, wire)

    def test_full_addressed_read_cannot_silently_drop_a_suffix(self):
        wire = trial()
        wire[1]["page"]["items"][0]["content"] = LINK
        with self.assertRaisesRegex(ValueError, "addressed"):
            compare(REQUEST, "overview", TEXTS, KEY, wire)

    def test_dropping_a_verified_answer_in_the_second_decision_counts_as_lost(self):
        from unittest.mock import patch

        from read_choice.reader import Decision, decide

        wire = trial()
        first = wire[0]["page"]
        first["items"][0]["content"] = TEXTS["item"]
        first.update(cursor="more", next_source_offset=0, limitations=["truncated"])
        second = record({"cursor": "more"}, "no change", start_index=1)
        second["page"]["items"][0]["id"] = "extra"

        def forget(request, pages):
            return (
                decide(request, pages) if len(pages) == 1 else Decision(None, (), None)
            )

        with patch("read_choice.trial.decide", side_effect=forget):
            _, row = compare(
                REQUEST,
                "overview",
                dict(TEXTS, extra="no change"),
                KEY,
                [wire[0], second],
            )
        self.assertEqual(row["lost"], 1)

    def test_overview_cannot_offer_a_text_cursor(self):
        wire = trial()[:1]
        opening = wire[0]["page"]
        opening["items"][0]["content"] = TEXTS["item"]
        opening.update(cursor="wrong", next_source_offset=len(TEXTS["item"]))
        with self.assertRaisesRegex(ValueError, "overview"):
            compare(REQUEST, "overview", TEXTS, KEY, wire)
