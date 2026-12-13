import asyncio
import json
import unittest
from unittest.mock import AsyncMock, Mock

from measure_memory_catalog import measure, summarize


class CatalogTests(unittest.IsolatedAsyncioTestCase):
    def server(self, cursors):
        stream = asyncio.StreamReader()
        results = [{"serverInfo": {}, "protocolVersion": "test"}]
        for i, cursor in enumerate(cursors):
            results.append({"tools": [{"name": str(i), "inputSchema": {}}],
                            "nextCursor": cursor})
        for i, result in enumerate(results, 1):
            stream.feed_data(json.dumps({"id": i, "result": result}).encode() + b"\n")
        stream.feed_eof()
        return Mock(stdout=stream, stdin=Mock(drain=AsyncMock()))

    async def test_pages_only_catalog(self):
        server = self.server(["page2", None])
        self.assertEqual((await measure(server))["count"], 2)
        requests = [json.loads(c.args[0]) for c in server.stdin.write.call_args_list]
        self.assertEqual([r["method"] for r in requests],
                         ["initialize", "notifications/initialized", "tools/list", "tools/list"])
        self.assertEqual(requests[-1]["params"], {"cursor": "page2"})

    async def test_cycle_is_incomplete(self):
        with self.assertRaises(ValueError):
            await measure(self.server(["repeat", "repeat"]))

    def test_duplicates_are_invalid(self):
        tool = {"name": "a", "inputSchema": {}}
        with self.assertRaises(ValueError):
            summarize([tool, tool])

    def test_bytes_are_utf8(self):
        tool = {"name": "я", "inputSchema": {}}
        self.assertEqual(summarize([tool])["catalog_bytes"],
                         len('[{"inputSchema":{},"name":"я"}]'.encode()))
