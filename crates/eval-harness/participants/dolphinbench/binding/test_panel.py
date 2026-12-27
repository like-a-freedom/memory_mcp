import unittest

from binding.panel import material


class Register(unittest.TestCase):
    def test_reverse_split_keeps_the_binding_separate_from_the_destination(self):
        story, key = material(first_family(), "reverse-page")
        self.assertIn("[Dock | Amber | use | Stand B | 1 | final]", story["texts"][0])
        self.assertEqual(
            story["texts"][8], "tickets [Dock | lunch | via | Amber | 1 | final]"
        )
        self.assertEqual(key["link"], "[Dock | lunch | via | Amber | 1 | final]")
        self.assertEqual(
            [q["hints"] for q in story["requests"]],
            ["tickets ferries", "tickets canals"],
        )
        self.assertEqual(set(story), {"texts", "requests", "withdrawn", "control"})


def first_family():
    return {
        "target": "Dock",
        "scope": "lunch",
        "team": "Amber",
        "alternate": "Ochre",
        "similar": "Ambers",
        "initial": "Stand B",
        "revised": "Stand C",
        "other": "Stand D",
        "common": "tickets",
        "word1": "ferries",
        "word2": "canals",
        "questions": [
            "Dock lunch tickets ferries canals",
            "Dock lunch tickets canals ferries",
        ],
        "heading": "Dock tickets ferries canals",
        "aside": "Rain",
        "margins": list("abcdefg"),
    }


class Cases(unittest.TestCase):
    def test_outside_correction_has_no_topic_hint_and_supersedes_the_first_row(self):
        story, key = material(first_family(), "outside")
        self.assertEqual(
            story["texts"][9], "Rain [Dock | Amber | use | Stand C | 2 | final]"
        )
        self.assertEqual(
            key["assignment"], "[Dock | Amber | use | Stand C | 2 | final]"
        )
        self.assertEqual(key["value"], "Stand C")

    def test_withdrawn_revision_is_excluded_from_all_current_texts(self):
        story, key = material(first_family(), "withdrawn")
        self.assertIn("[Dock | Amber | use | Stand C | 2 | final]", story["withdrawn"])
        self.assertNotIn("Stand C", " ".join(story["texts"]))
        self.assertEqual(key["value"], "Stand B")

    def test_reassignment_requires_both_new_rows(self):
        story, key = material(first_family(), "reassigned")
        self.assertEqual(key["value"], "Stand D")
        self.assertEqual(
            story["texts"][8],
            "tickets [Dock | lunch | via | Ochre | 2 | final] [Dock | Ochre | use | Stand D | 1 | final]",
        )

    def test_out_of_time_controls_are_searchable_with_either_topic_and_team(self):
        from binding.capture import observations

        story, _ = material(first_family(), "reassigned")
        before, future, _ = observations(story, False)[-3:]
        common = set(before["content"].split()) & set(future["content"].split())
        self.assertTrue(
            {"Dock", "tickets", "ferries", "canals", "Amber", "Ochre"} <= common
        )
