import unittest

from read_choice.reader import decide

REQUEST = {"target": "North", "scope": "winter", "hints": "trail crew"}
LINK = "[North | winter | via | Heron | 3 | final]"
ASSIGN = "[North | Heron | use | Gate 8 | 2 | final]"


def page(*texts, **fields):
    items = [{"id": str(i), "content": t} for i, t in enumerate(texts)]
    return dict(items=items, snapshot="fixed", **fields)


class Reader(unittest.TestCase):
    def test_sufficient_shortened_opening_keeps_exact_unicode_citations(self):
        opening = page("★ " + LINK, ASSIGN, limitations=["source_preview"])
        opening["items"][0]["preview_offset"] = 31
        choice = decide(REQUEST, [opening])
        self.assertEqual(choice.value, "Gate 8")
        self.assertIsNone(choice.next_read)
        self.assertEqual(
            choice.citations, (("0", 33, 33 + len(LINK)), ("1", 0, len(ASSIGN)))
        )

    def test_incomplete_snippet_opens_sources_inside_snapshot(self):
        choice = decide(REQUEST, [page(LINK, limitations=["source_preview"])])
        self.assertIsNone(choice.value)
        self.assertEqual(
            choice.next_read, {"ids": ["0"], "snapshot": "fixed", "detail": "full"}
        )

    def test_missing_group_asks_about_the_scope_on_an_empty_opening(self):
        choice = decide(REQUEST, [page()])
        self.assertEqual(
            choice.next_read,
            {"query": "North winter", "snapshot": "fixed", "detail": "full"},
        )

    def test_apparently_complete_short_page_checks_next_source(self):
        choice = decide(
            REQUEST, [page(LINK, ASSIGN, cursor="tail", next_source_offset=0)]
        )
        self.assertEqual(choice.next_read, {"cursor": "tail"})

    def test_confirmed_revision_beats_later_draft_and_out_of_order_old_row(self):
        later = "[North | Heron | use | Gate 2 | 4 | final]"
        draft = "[North | Heron | use | Gate 1 | 5 | draft]"
        choice = decide(REQUEST, [page(later, ASSIGN, LINK, draft)])
        self.assertEqual(choice.value, "Gate 2")

    def test_ambiguous_revision_abstains_instead_of_joining_a_namesake(self):
        collision = "[North | Heron | use | Gate 2 | 2 | final]"
        other = "[North Camp | Heron | use | Gate 3 | 4 | final]"
        choice = decide(REQUEST, [page(LINK, ASSIGN, collision, other)])
        self.assertIsNone(choice.value)
        self.assertEqual(choice.next_read["query"], "North Heron")

    def test_text_continuation_can_finish_a_row_but_never_asks_for_a_third_call(self):
        head = LINK + " " + ASSIGN[:13]
        first = page(head, cursor="tail", next_source_offset=len(head))
        second = page(ASSIGN[13:], source_offset=len(head))
        choice = decide(REQUEST, [first, second])
        self.assertEqual(choice.value, "Gate 8")
        self.assertIsNone(choice.next_read)

    def test_second_read_cannot_reopen_an_unresolved_chain_or_bridge_a_gap(self):
        head = LINK + " " + ASSIGN[:13]
        first = page(head, cursor="tail", next_source_offset=len(head))
        second = page(ASSIGN[13:], source_offset=len(head) + 2)
        choice = decide(REQUEST, [first, second])
        self.assertIsNone(choice.value)
        self.assertIsNone(choice.next_read)
