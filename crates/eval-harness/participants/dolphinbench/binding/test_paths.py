import unittest

from binding.paths import options

REQUEST = {"target": "Port", "scope": "evening", "hints": "depot rota"}
WINDOW = {
    "axis": "observation",
    "from": "2025-02-01T00:00:00Z",
    "before": "2025-04-01T00:00:00Z",
}
LINK = "[Port | evening | via | Umber | 1 | final]"
VALUE = "[Port | Umber | use | Rack 8 | 1 | final]"


def page(*entries, more=False):
    p = {
        "items": [{"id": str(i), "content": e} for i, e in enumerate(entries)],
        "window": dict(WINDOW, inferred=False),
        "snapshot": "pinned",
    }
    if more:
        p.update(cursor="next", next_source_offset=0)
    return p


class Options(unittest.TestCase):
    def test_lookup_checks_a_visible_binding_even_when_an_answer_is_present(self):
        first = page(LINK, VALUE, more=True)
        self.assertEqual(
            options(REQUEST, first),
            (
                {"cursor": "next"},
                {
                    "query": "Port Umber",
                    "snapshot": "pinned",
                    "detail": "full",
                    "window": WINDOW,
                },
            ),
        )

    def test_equal_revision_disagreement_preserves_the_page_on_both_paths(self):
        rival = "[Port | evening | via | Violet | 1 | final]"
        self.assertEqual(
            options(REQUEST, page(LINK, rival, more=True)),
            ({"cursor": "next"}, {"cursor": "next"}),
        )

    def test_a_destination_cannot_supply_its_own_binding(self):
        self.assertEqual(options(REQUEST, page(VALUE)), (None, None))

    def test_only_latest_confirmed_binding_is_eligible(self):
        first = page(
            LINK,
            "[Port | evening | via | Ochre | 3 | draft]",
            "[Port | midday | via | Moss | 6 | final]",
            "[Port | evening | via | Violet | 2 | final]",
        )
        self.assertEqual(options(REQUEST, first)[1]["query"], "Port Violet")


class Paths(unittest.TestCase):
    def setUp(self):
        self.ref = page(LINK, VALUE)
        self.ref.update(
            start_index=0,
            source_offset=0,
            known_at="2026-03-01T00:00:00Z",
            valid_at="2025-02-28T00:00:00Z",
        )
        self.first = dict(
            self.ref, items=self.ref["items"][:1], cursor="after", next_source_offset=0
        )
        self.second = dict(self.ref, items=self.ref["items"][1:], start_index=1)
        self.lookup = dict(self.ref)
        self.calls = []

    def execute(self):
        from binding.paths import explore

        def read(args):
            self.calls.append(args)
            p = (
                self.second
                if "cursor" in args
                else self.first
                if "hints" in args
                else self.lookup
            )
            return {"args": args, "page": p, "us": 7}

        return explore(REQUEST, self.ref, read, lookup_first=True)

    def test_followups_are_siblings_with_one_shared_opening(self):
        a, b = self.execute()
        self.assertEqual(
            self.calls,
            [
                {
                    "query": "Port",
                    "hints": "depot rota",
                    "detail": "overview",
                    "snapshot": "pinned",
                    "window": WINDOW,
                },
                {
                    "query": "Port Umber",
                    "snapshot": "pinned",
                    "detail": "full",
                    "window": WINDOW,
                },
                {"cursor": "after"},
            ],
        )
        self.assertEqual(
            [[r["page"] for r in path] for path in (a, b)],
            [[self.first, self.second], [self.first, self.lookup]],
        )

    def test_shared_cursor_is_used_once_when_the_binding_is_on_page_two(self):
        self.first["items"], self.second["items"] = (
            self.second["items"],
            self.first["items"],
        )
        a, b = self.execute()
        self.assertEqual(len(self.calls), 2)
        self.assertEqual(a, b)

    def test_scope_drift_on_lookup_stops_before_the_cursor_is_used(self):
        self.lookup["known_at"] = "2026-03-01T00:00:00.001Z"
        with self.assertRaisesRegex(ValueError, "clock"):
            self.execute()
        self.assertEqual(len(self.calls), 2)

    def test_a_withdrawn_note_cannot_leak_through_a_conflict(self):
        self.first["conflicts"] = [[{"source_id": "0"}, {"source_id": "removed"}]]
        with self.assertRaisesRegex(ValueError, "scope"):
            self.execute()
        self.assertEqual(len(self.calls), 1)

    def test_a_cut_off_short_note_cannot_be_scored_as_a_missing_value(self):
        self.lookup["items"] = [dict(self.lookup["items"][0], content="[Port")]
        with self.assertRaisesRegex(ValueError, "passage"):
            self.execute()

    def test_budget_counts_shared_opening_before_another_call(self):
        self.first["guidance"] = "x" * 8400
        self.lookup["guidance"] = "x" * 8000
        with self.assertRaisesRegex(ValueError, "budget"):
            self.execute()
        self.assertEqual(len(self.calls), 2)

    def test_unannounced_gap_in_the_cursor_stops_replay(self):
        self.second["start_index"] = 2
        with self.assertRaisesRegex(ValueError, "continuation"):
            self.execute()

    def test_withheld_sources_without_a_cursor_cannot_establish_exhaustion(self):
        self.lookup["limitations"] = ["truncated"]
        with self.assertRaisesRegex(ValueError, "truncation"):
            self.execute()
