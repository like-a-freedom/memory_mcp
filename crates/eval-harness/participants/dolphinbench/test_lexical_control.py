"""A simple ranker must not introduce a second authorization policy."""

import unittest
from unittest.mock import Mock, call

from lexical_control import lexical_search


class LexicalControl(unittest.TestCase):
    def test_fragment_gap_cannot_create_a_new_match(self):
        server = Mock()
        server.call.return_value = {
            "structuredContent": {
                "source_offset": 50,
                "items": [{"id": "a", "content": "tail"}],
            }
        }
        with self.assertRaisesRegex(ValueError, "offset"):
            lexical_search(server, ["a"], "tail", {})

    def test_only_visible_full_strings_contribute_to_rank(self):
        server = Mock()
        server.call.side_effect = [
            {
                "structuredContent": {
                    "items": [
                        {"status": "unavailable"},
                        {"id": "b", "content": "brass"},
                        {"id": "c", "content": "Copper 窓"},
                    ],
                    "cursor": "next",
                }
            },
            {
                "structuredContent": {
                    "source_offset": 8,
                    "items": [{"id": "c", "content": " brass"}],
                }
            },
        ]
        result = lexical_search(
            server, ["a", "b", "c"], "BRASS copper brass", {"snapshot": "cut"}
        )
        self.assertEqual(result, [("c", "Copper 窓 brass"), ("b", "brass")])
        self.assertEqual(
            server.call.call_args_list,
            [
                call(
                    "recall",
                    {"ids": ["a", "b", "c"], "detail": "full", "snapshot": "cut"},
                ),
                call("recall", {"cursor": "next"}),
            ],
        )
