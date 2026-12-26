"""Synthetic, disposable databases only. No actor, judge or released tasks."""

import os
import unittest
from contextlib import closing
from pathlib import Path
from tempfile import TemporaryDirectory

from checkpoint import Server
from lexical_control import lexical_search

BINARY = Path(os.environ["MEMORY_MCP_BINARY"]).resolve(strict=True)
DATES = ["2025-01-01T10:00:00Z", "2025-02-01T10:00:00Z", "2025-03-01T10:00:00Z"]
TEXTS = [
    "Cinnabar on the south wall.",
    "Cinnabar on the east wall.",
    "Cinnabar on the north wall.",
]


class Visibility(unittest.TestCase):
    def test_read_only_window_and_knowledge_cutoffs(self):
        with TemporaryDirectory() as tmp:
            path = Path(tmp) / "db"
            with closing(Server(BINARY, path, True)) as writer:
                ids = seed(writer)
            with closing(Server(BINARY, path, False)) as reader:
                scope = {
                    "valid_at": DATES[1],
                    "window": {
                        "axis": "observation",
                        "from": DATES[1],
                        "before": DATES[2],
                    },
                }
                self.assertEqual(matches(reader, scope), {ids[1]})
                self.assertEqual(
                    lexical_search(reader, ids, "cinnabar", scope), [(ids[1], TEXTS[1])]
                )
                past = {"known_at": "2020-01-01T00:00:00Z"}
                self.assertEqual(matches(reader, past), set())
                self.assertEqual(lexical_search(reader, ids, "cinnabar", past), [])

    def test_snapshot_long_unicode_and_unknown_id(self):
        with (
            TemporaryDirectory() as tmp,
            closing(Server(BINARY, Path(tmp) / "db", True)) as server,
        ):
            text = "杉 " * 4800 + "cinnabar  "
            reply = server.call(
                "remember",
                {
                    "items": [
                        {
                            "content": text,
                            "origin": "user_statement",
                            "observed_at": DATES[0],
                        }
                    ]
                },
            )
            key = reply["structuredContent"]["results"][0]["id"]
            page = server.call("recall", {"query": "cinnabar", "detail": "full"})[
                "structuredContent"
            ]
            self.assertIn("cursor", page)
            self.assertEqual(
                lexical_search(
                    server,
                    [key, "src_absent"],
                    "cinnabar",
                    {"snapshot": page["snapshot"]},
                ),
                [(key, text)],
            )

    def test_withdrawal_removes_an_earlier_match(self):
        with (
            TemporaryDirectory() as tmp,
            closing(Server(BINARY, Path(tmp) / "db", True, retract=True)) as server,
        ):
            ids = seed(server)
            self.assertEqual(len(lexical_search(server, ids, "cinnabar", {})), 3)
            response = server.call(
                "retract", {"ids": [ids[1]], "reason": "Synthetic withdrawal"}
            )
            self.assertEqual(
                response["structuredContent"]["results"][0]["status"], "retracted"
            )
            self.assertEqual(
                lexical_search(server, ids, "cinnabar", {}),
                [(ids[0], TEXTS[0]), (ids[2], TEXTS[2])],
            )
            self.assertEqual(matches(server, {}), {ids[0], ids[2]})


def seed(server):
    body = {
        "items": [
            {"content": text, "origin": "user_statement", "observed_at": date}
            for date, text in zip(DATES, TEXTS, strict=True)
        ]
    }
    return [
        r["id"] for r in server.call("remember", body)["structuredContent"]["results"]
    ]


def matches(server, scope):
    page = server.call("recall", {"query": "cinnabar", "detail": "full", **scope})[
        "structuredContent"
    ]
    if page.get("cursor"):
        raise ValueError("Unexpected pagination for short sources")
    return {i["id"] for i in page["items"]}
