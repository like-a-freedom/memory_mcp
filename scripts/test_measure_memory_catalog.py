import asyncio
import json
import unittest
from unittest.mock import AsyncMock, Mock

from measure_memory_catalog import measure, measure_http_payload, summarize


class CatalogTests(unittest.IsolatedAsyncioTestCase):
    def server(self, cursors, include_initialize=True):
        stream = asyncio.StreamReader()
        results = [{"serverInfo": {}, "protocolVersion": "test"}] if include_initialize else []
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

    async def test_modern_protocol_uses_meta_without_initialize(self):
        server = self.server([None], include_initialize=False)
        result = await measure(server, protocol="2026-07-28")
        self.assertEqual(result["count"], 1)
        self.assertEqual(result["protocol"], "2026-07-28")
        requests = [json.loads(c.args[0]) for c in server.stdin.write.call_args_list]
        self.assertEqual([r["method"] for r in requests], ["tools/list"])
        meta = requests[0]["params"]["_meta"]
        self.assertEqual(meta["io.modelcontextprotocol/protocolVersion"], "2026-07-28")
        self.assertEqual(meta["io.modelcontextprotocol/clientCapabilities"], {})

    def test_http_payload_parses_sse_and_json_rpc_responses(self):
        sse = (
            "event: message\n"
            'data: {"jsonrpc":"2.0","id":2,"result":{"tools":[{"name":"recall","inputSchema":{}}]}}\n\n'
        ).encode()
        parsed = measure_http_payload(sse, "text/event-stream", 2)
        self.assertEqual(parsed["tools"][0]["name"], "recall")
        raw_json = b'{"jsonrpc":"2.0","id":3,"result":{"tools":[]}}'
        self.assertEqual(measure_http_payload(raw_json, "application/json", 3)["tools"], [])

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
