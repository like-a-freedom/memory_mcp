"""Opt-in client/server contract checks against a disposable local stdio store."""

import asyncio
import os
import tempfile
import unittest
from pathlib import Path

from examples.mcp_connection import connect_apps

from checkpoint import ENV
from participant import recall_rejection


@unittest.skipUnless(os.environ.get("MEMORY_MCP_BINARY"), "Set MEMORY_MCP_BINARY")
class RecallContract(unittest.IsolatedAsyncioTestCase):
    async def test_pinned_reads_new_cutoffs_and_withdrawal(self):
        with tempfile.TemporaryDirectory() as tmp:
            config = {
                "command": str(
                    Path(os.environ["MEMORY_MCP_BINARY"]).resolve(strict=True)
                ),
                "args": ["serve"],
                "env": {
                    **ENV,
                    "SURREALDB_DATA_DIR": str(Path(tmp) / "db"),
                    "MEMORY_LOG_FILE": str(Path(tmp) / "log"),
                    "MEMORY_MCP_STDIO_GRANTS": "memory:read,memory:write,memory:retract",
                },
            }
            async with asyncio.timeout(90), connect_apps(config) as peer:
                await self.exercise(peer)

    async def exercise(self, peer):
        tools = {t.name: t.inputSchema for t in (await peer.list_tools()).tools}

        async def check(args, *, accepted=True):
            # The independent probe sends even refused shapes to the disposable peer.
            local = recall_rejection(tools["recall"], args)
            self.assertEqual(local is None, accepted)
            result = await peer.call_tool("recall", args)
            self.assertEqual(not result.isError, accepted)
            if not accepted:
                self.assertEqual(result.structuredContent["code"], "invalid_arguments")
            return result.structuredContent

        items = [
            {
                "content": f"Moss garden bridge log {i}.",
                "observed_at": "2024-01-03T00:00:00Z",
            }
            for i in range(10)
        ]
        stored = await peer.call_tool("remember", {"items": items})
        ids = [r["id"] for r in stored.structuredContent["results"]]
        window = {"axis": "observation", "from": "2024-01-01", "before": "2024-02-01"}
        first = await check({"hints": "moss garden", "window": window})
        snapshot = first["snapshot"]
        cursor = first["cursor"]
        direct = {"ids": ids[:1], "snapshot": snapshot, "window": window}
        earlier = "2024-01-01T00:00:00Z"
        for case, args in {
            "repeated clock": {**direct, "valid_at": first["valid_at"]},
            "changed clock": {**direct, "valid_at": earlier},
            "recording cutoff": {
                "query": "moss",
                "snapshot": snapshot,
                "known_at": earlier,
            },
            "two cutoffs": {
                "hints": "garden",
                "snapshot": snapshot,
                "valid_at": earlier,
                "known_at": earlier,
            },
            "mixed continuation": {"cursor": cursor, "snapshot": snapshot},
            "filtered continuation": {"cursor": cursor, "window": window},
            "malformed instant": {"query": "moss", "valid_at": "yesterday"},
            "missing offset": {"ids": ids[:1], "known_at": "2024-01-03T00:00:00"},
            "impossible day": {"query": "bridge", "valid_at": "2023-02-29T00:00:00Z"},
            "bad offset": {"query": "bridge", "valid_at": "2024-01-03T00:00:00-03:70"},
        }.items():
            with self.subTest(case=case):
                await check(args, accepted=False)

        def same_scope(page):
            self.assertEqual(page["window"], first["window"])
            self.assertEqual(page["valid_at"], first["valid_at"])
            self.assertEqual(page["known_at"], first["known_at"])

        with self.subTest(case="continue"):
            second = await check({"cursor": cursor})
            same_scope(second)
            self.assertCountEqual(
                [v["id"] for v in first["items"] + second["items"]], ids
            )
        with self.subTest(case="address"):
            item = await check(direct)
            same_scope(item)
            self.assertEqual(item["items"][0]["id"], ids[0])
        with self.subTest(case="refine"):
            same_scope(
                await check({"query": "bridge", "snapshot": snapshot, "window": window})
            )
        with self.subTest(case="new time"):
            fresh = await check({"query": "moss", "valid_at": earlier})
            self.assertEqual(fresh["valid_at"], earlier)
            self.assertFalse(fresh["items"])
        with self.subTest(case="same instant with offset and fraction"):
            offset = await check(
                {"query": "moss", "valid_at": "2024-01-01T04:30:00.000+04:30"}
            )
            self.assertEqual(offset["valid_at"], earlier)
        with self.subTest(case="ambiguous axis"):
            ambiguous = await check({"query": "moss", "window": {"from": "2024-01-01"}})
            self.assertIn("ambiguous_axis", ambiguous["limitations"])
            self.assertNotIn("window", ambiguous)
        withdrawn = await peer.call_tool(
            "retract", {"ids": ids[:1], "reason": "withdrawal test"}
        )
        self.assertEqual(
            withdrawn.structuredContent["results"][0]["status"], "retracted"
        )
        after = await check(direct)
        self.assertEqual(after["items"], [{"status": "unavailable"}])
