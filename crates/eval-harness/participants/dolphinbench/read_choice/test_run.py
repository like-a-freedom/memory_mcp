import unittest

from read_choice.run import recount
from read_choice.test_trial import KEY, REQUEST, TEXTS, record, trial


def sample():
    case = {
        "request": REQUEST,
        "layout": "example",
        "order": "forward",
        "long": False,
        "texts": list(TEXTS.values()),
        "key": KEY,
    }
    direct = record({"ids": ["item"], "detail": "full"}, TEXTS["item"])
    wire = {
        "receipts": [{"id": "item", "index": 0, "status": "stored"}],
        "reference": direct,
        "probe": None,
        "paths": {"overview": trial()},
    }
    return case, wire


def group(*, show_assignment=True):
    cases, wires = [], []
    for layout in ("current", "next", "outside"):
        c, w = sample()
        c["layout"] = layout
        items = [{"id": str(i), "content": f"North trail {i}"} for i in range(8)]
        assignment = {"id": "item", "content": TEXTS["item"]}
        items.insert(0 if show_assignment else 8, assignment)
        ids = [i["id"] for i in items]
        c["texts"] = [i["content"] for i in items]
        w["reference"]["args"]["ids"] = ids
        w["reference"]["page"]["items"] = items
        w["receipts"] = [
            {"id": k, "index": i, "status": "stored"} for i, k in enumerate(ids)
        ]
        first, second = w["paths"]["overview"]
        first["page"].update(
            items=items[:8],
            cursor="rest",
            next_source_offset=0,
            limitations=["truncated"],
        )
        second["args"] = {"cursor": "rest"}
        second["page"].update(start_index=8, items=items[8:])
        cases.append(c)
        wires.append(w)
    return cases, wires


class Capture(unittest.TestCase):
    def reject_before_another_call(self, change, reason):
        from pathlib import Path
        from unittest.mock import Mock, patch

        from read_choice.capture import capture

        case, wire = sample()
        case["long"] = True
        responses = [wire["reference"], *wire["paths"]["overview"]]
        change(responses)
        writer, reader = Mock(), Mock()
        writer.call.return_value = {"structuredContent": {"results": wire["receipts"]}}
        reader.call.side_effect = [
            *({"structuredContent": r["page"]} for r in responses),
            AssertionError("extra read"),
        ]
        with (
            patch("read_choice.capture.Server", side_effect=[writer, reader]),
            self.assertRaisesRegex(ValueError, reason),
        ):
            capture(Path("controlled"), case)
        return reader.call.call_count

    def test_bad_excerpt_prevents_expansion(self):
        def corrupt(seq):
            seq[1]["page"]["items"][0]["content"] = "wrong excerpt"

        self.assertEqual(self.reject_before_another_call(corrupt, "fragment"), 2)

    def test_oversized_opening_prevents_expansion(self):
        def oversize(seq):
            seq[1]["page"]["metadata"] = "x" * 16384

        self.assertEqual(self.reject_before_another_call(oversize, "budget"), 2)

    def test_combined_overflow_prevents_a_brief_comparison(self):
        def oversize(seq):
            seq[1]["page"]["metadata"] = "x" * 8500
            seq[2]["page"]["metadata"] = "x" * 8500

        self.assertEqual(self.reject_before_another_call(oversize, "budget"), 3)

    def test_incomplete_reference_stops_before_search(self):
        def shortened(seq):
            seq[0]["page"]["items"][0]["content"] = "partial"

        self.assertEqual(self.reject_before_another_call(shortened, "readback"), 1)


class Recount(unittest.TestCase):
    def test_missing_mirrored_capture_cannot_silently_disappear(self):
        case, wire = sample()
        with self.assertRaises(ValueError):
            recount([case, dict(case, order="mirror")], [wire])

    def test_an_extra_path_cannot_be_ignored(self):
        case, wire = sample()
        wire["paths"]["third"] = trial()
        with self.assertRaisesRegex(ValueError, "capture"):
            recount([case], [wire])

    def test_complete_ordered_short_openings_with_cursor_are_matched(self):
        cases, wires = group()
        self.assertEqual({r["matched"] for r in recount(cases, wires)}, {1})

    def test_match_is_withheld_if_opening_order_differs(self):
        cases, wires = group()
        wires[1]["paths"]["overview"][0]["page"]["items"].reverse()
        self.assertEqual({r["matched"] for r in recount(cases, wires)}, {0})

    def test_identical_openings_without_visible_assignment_are_not_matched(self):
        cases, wires = group(show_assignment=False)
        self.assertEqual({r["matched"] for r in recount(cases, wires)}, {0})

    def test_invalid_first_capture_prevents_any_later_batch(self):
        from io import StringIO

        from read_choice.run import collect

        case, wire = sample()
        wire["paths"]["overview"][0]["page"]["items"][0]["content"] = "altered"
        calls = []

        def record_capture(c):
            calls.append(c)
            return wire

        with self.assertRaisesRegex(ValueError, "fragment"):
            collect([case, case], record_capture, StringIO(), workers=1)
        self.assertEqual(len(calls), 1)
