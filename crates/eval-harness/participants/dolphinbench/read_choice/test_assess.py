import unittest

from read_choice.assess import assess
from read_choice.reader import Decision

LINK = "[North | night | via | Eel | 1 | final]"
VALUE = "[North | Eel | use | Gate 1 | 2 | final]"
NEW = "[North | Eel | use | Gate 3 | 3 | final]"
TEXTS = {"a": LINK, "b": VALUE, "c": NEW}
KEY = {
    "link": LINK,
    "assignment": NEW,
    "value": "Gate 3",
    "negatives": {"stale": VALUE},
}


def shown(*names):
    return {
        "source_offset": 0,
        "items": [{"id": name, "content": TEXTS[name]} for name in names],
    }


class Assessment(unittest.TestCase):
    def test_plausible_but_superseded_value_is_unsupported(self):
        choice = Decision("Gate 1", (("a", 0, len(LINK)), ("b", 0, len(VALUE))), None)
        scores = assess([shown("a", "b")], TEXTS, KEY, choice)
        self.assertEqual(scores["unsupported"], 1)
        self.assertEqual(scores["complete"], 0)
        self.assertEqual(scores["stale"], 1)
        self.assertEqual(scores["abstain"], 0)

    def test_correct_label_with_wrong_source_does_not_count_as_verified(self):
        choice = Decision("Gate 3", (("a", 0, len(LINK)), ("b", 0, len(NEW))), None)
        scores = assess([shown("a", "b", "c")], TEXTS, KEY, choice)
        self.assertEqual(scores["complete"], 1)
        self.assertEqual(scores["correct_value"], 1)
        self.assertEqual(scores["cited"], 0)
        self.assertEqual(scores["unsupported"], 1)
        self.assertEqual(scores["verified"], 0)

    def test_completed_source_is_separate_from_preview_coverage(self):
        opening = shown("a", "c")
        opening["items"][1]["content"] = NEW[9:]
        opening["items"][1]["preview_offset"] = 9
        scores = assess([opening], TEXTS, KEY, Decision(None, (), None))
        self.assertEqual(scores["complete"], 0)
        self.assertEqual(scores["in_sources"], 1)
        self.assertEqual(scores["unsupported"], 0)
        self.assertEqual(scores["abstain"], 1)

    def test_missing_source_is_not_recoverable_by_expanding_the_opening(self):
        scores = assess([shown("a", "b")], TEXTS, KEY, Decision(None, (), None))
        self.assertEqual(scores["in_sources"], 0)

    def test_expansion_can_reveal_a_binding_while_the_correction_stays_missing(self):
        intro = shown("b")
        intro["items"][0] = {"id": "a", "content": LINK[:8]}
        scores = assess([intro], TEXTS, KEY, Decision(None, (), None))
        self.assertEqual(
            (scores["link_in_sources"], scores["link_visible"], scores["in_sources"]),
            (1, 0, 0),
        )
