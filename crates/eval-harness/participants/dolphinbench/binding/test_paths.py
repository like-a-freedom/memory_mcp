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
