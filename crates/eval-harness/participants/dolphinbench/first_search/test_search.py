"""Integration checks with a real, disposable stdio server."""

import json
import os
import unittest
from pathlib import Path

HISTORY = {
    "topic": "Saffron spindle",
    "questions": [
        "Which kiln serves our workshop?",
        "Where will the studio fire pieces?",
    ],
    "messages": [
        "Saffron spindle workshop moves to kiln клен.",
        "A note on the lamps.",
        "A new binder.",
        "Return the trolley.",
        "Secure the shed.",
        "Pick a sample.",
    ],
}


@unittest.skipUnless(os.environ.get("MEMORY_MCP_BINARY"), "needs stdio binary")
class Searches(unittest.TestCase):
    def test_one_call_per_arm_preserves_original_words_and_order_independent_identity(
        self,
    ):
        from first_search.search import capture, verify

        binary = Path(os.environ["MEMORY_MCP_BINARY"]).resolve()
        wire = capture(binary, HISTORY, mirror=True, topic_first=True)
        pairs = verify(HISTORY, wire, mirror=True, topic_first=True)
        self.assertEqual(len(pairs), 2)
        topic, expanded = pairs[0]
        self.assertEqual((topic.order, expanded.order), ("A", "A"))
        self.assertEqual(
            [len(s.encode()) for s in topic.slots + expanded.slots], [256] * 6
        )
        self.assertEqual(
            json.loads(topic.slots[0]),
            {"id": "A", "date": "2025-02-01", "text": HISTORY["messages"][0]},
        )
        self.assertEqual(list(map(json.loads, topic.slots[1:])), [None, None])
        self.assertEqual(
            [x["args"]["hints"] for x in wire["searches"]],
            [
                "Saffron spindle Where will the studio fire pieces?",
                "Saffron spindle",
                "Saffron spindle",
                "Saffron spindle Which kiln serves our workshop?",
            ],
        )
