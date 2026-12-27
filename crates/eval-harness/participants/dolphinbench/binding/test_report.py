import unittest

from binding.report import compare
from binding.test_paths import LINK, REQUEST, VALUE, page


def hit(*indices):
    p = page(*(TEXTS[i] for i in indices))
    p["start_index"] = p["source_offset"] = 0
    p["known_at"] = p["valid_at"] = "2025-02-28T00:00:00Z"
    for r, i in zip(p["items"], indices, strict=True):
        r["id"] = i
    return {
        "args": {
            "query": "Port Umber",
            "snapshot": "pinned",
            "window": {k: v for k, v in p["window"].items() if k != "inferred"},
        },
        "us": 100,
        "page": p,
    }


UPDATED = "[Port | Umber | use | Rack 5 | 2 | final]"
TEXTS = {"a": LINK, "b": VALUE, "c": UPDATED}
KEY = {"link": LINK, "assignment": UPDATED, "value": "Rack 5", "negatives": {}}


class Report(unittest.TestCase):
    def test_an_outside_revision_recovers_a_stale_destination(self):
        initial = hit("a", "b")
        a, b = compare(REQUEST, TEXTS, KEY, ([initial], [initial, hit("c")]))
        self.assertEqual(
            (
                a["unsupported"],
                a["verified"],
                b["verified"],
                b["gain"],
                b["new_unsupported"],
            ),
            (1, 0, 1, 1, 0),
        )
        self.assertEqual((a["us"], b["us"], b["calls"]), (100, 200, 2))

    def test_a_different_wrong_assignment_is_a_new_unsupported_selection(self):
        conflicting = "[Port | Umber | use | Rack 4 | 2 | final]"
        texts = {**TEXTS, "d": conflicting}
        conflict = {**KEY, "assignment": None, "value": None}
        first = hit("a", "b")
        _, lookup = compare(REQUEST, texts, conflict, ([first], [first, hit("c")]))
        self.assertEqual(lookup["new_unsupported"], 1)

    def test_reverse_split_records_a_binding_only_found_on_the_second_read(self):
        path = [hit("c"), hit("a")]
        a, _ = compare(REQUEST, TEXTS, KEY, (path, path))
        self.assertEqual((a["bound"], a["late_binding"], a["verified"]), (0, 1, 1))
        self.assertEqual((a["opening"], a["second"]), ("C", "A"))
        self.assertEqual(a["citations"], "A@0-42 C@0-41")

    def test_a_missing_required_binding_is_an_unnecessary_abstention(self):
        path = [hit("c")]
        a, _ = compare(REQUEST, TEXTS, KEY, (path, path))
        self.assertEqual((a["safe_abstain"], a["unnecessary"]), (0, 1))

    def test_a_wrong_selection_vetoes_a_replicated_gain(self):
        from binding.report import summary

        rows = trial()
        additional = [dict(r, history=2, verified=0) for r in rows[-8:]]
        additional[-1].update(unsupported=1, new_unsupported=1)
        rows.extend(additional)
        _, result = summary(rows)
        self.assertTrue(result["replicated"])
        self.assertFalse(result["safe"])
        self.assertFalse(result["eligible"])


def trial():
    return [
        {
            "block": i + 1,
            "history": i,
            "arm": a,
            "mirror": m,
            "question": q,
            "us": 5000,
            "calls": 2,
            "bytes": 100,
            "verified": int(a == "lookup"),
            "lost": 0,
            "new_unsupported": 0,
        }
        for i in range(2)
        for m in (False, True)
        for q in (0, 1)
        for a in ("page", "lookup")
    ]


class Gates(unittest.TestCase):
    def test_both_blocks_improve_and_costs_are_within_limits(self):
        from binding.report import summary

        groups, result = summary(trial())
        self.assertTrue(result["eligible"])
        self.assertEqual(groups[1]["lookup"], 4)
        self.assertEqual(result["lookup"]["p95_us"], 5000)

    def test_duplicates_cannot_stand_in_for_the_mirrored_wording(self):
        from binding.report import summary

        rows = trial()
        rows[-1] = rows[-3]
        with self.assertRaisesRegex(ValueError, "variants"):
            summary(rows)

    def test_a_p95_above_the_absolute_and_relative_allowance_blocks_adoption(self):
        from binding.report import summary

        rows = trial()
        rows[-1]["us"] = 11751
        self.assertFalse(summary(rows)[1]["eligible"])

    def test_only_three_of_four_variants_improving_is_insufficient(self):
        from binding.report import summary

        rows = trial()
        rows[-1]["verified"] = 0
        self.assertFalse(summary(rows)[1]["replicated"])

    def test_a_lost_verified_answer_vetoes_a_new_lookup(self):
        from binding.report import summary

        rows = trial()
        rows[-2]["verified"] = 1
        rows[-1].update(lost=1, verified=0)
        self.assertFalse(summary(rows)[1]["safe"])

    def test_completed_lookup_leaves_the_topical_cursor_unread(self):
        first = hit("a", "b")
        first["page"].update(cursor="next", next_source_offset=0)
        _, lookup = compare(REQUEST, TEXTS, KEY, ([first], [first, hit("c")]))
        self.assertEqual(
            (lookup["topic_exhausted"], lookup["lookup_exhausted"]), (0, 1)
        )

    def test_sizes_describe_summed_path_bytes_with_nearest_rank_p95(self):
        from binding.report import summary

        rows = trial()
        rows[-1]["bytes"] = 420
        _, result = summary(rows)
        self.assertEqual(
            (result["lookup"]["median_bytes"], result["lookup"]["p95_bytes"]),
            (100, 420),
        )
        self.assertTrue(result["eligible"])

    def test_one_byte_above_the_limit_vetoes_a_safe_gain(self):
        from binding.report import summary

        rows = trial()
        rows[-1]["bytes"] = 421
        report = summary(rows)[1]
        self.assertFalse(report["size_ok"])
        self.assertFalse(report["eligible"])

    def test_exactly_35_percent_more_calls_passes(self):
        from binding.report import summary

        self.assertTrue(summary(calls_panel(11))[1]["eligible"])

    def test_one_extra_call_above_the_limit_vetoes_a_safe_gain(self):
        from binding.report import summary

        result = summary(calls_panel(12))[1]
        self.assertFalse(result["calls_ok"])
        self.assertFalse(result["eligible"])


def calls_panel(extra):
    rows = trial() + [dict(r, history=r["history"] + 2) for r in trial()]
    for i, r in enumerate(rows[::2]):
        r["calls"] = 2 if i < 4 else 1
    for i, r in enumerate(rows[1::2]):
        r["calls"] = 2 if i < extra else 1
    return rows
