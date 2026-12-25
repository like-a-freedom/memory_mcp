"""Opt-in Codex CLI wire check. Empty login, synthetic loopback provider, no inference."""

import asyncio
import json
import os
import tempfile
import threading
import unittest
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path
from unittest.mock import patch

from native_codex import NativeCodex
from native_transport import isolated

CLI = os.environ.get("DOLPHINBENCH_TEST_CODEX")


class Endpoint(BaseHTTPRequestHandler):
    timeout = 5

    def log_message(self, *args):
        pass

    def do_POST(self):
        if self.path != "/v1/responses":
            self.send_error(404)
            return
        data = self.rfile.read(int(self.headers["Content-Length"]))
        self.server.requests.append(json.loads(data))
        # Deliberately refuse inference once the request is captured.
        self.send_error(400, "Offline request recorded")


@unittest.skipUnless(CLI, "Set DOLPHINBENCH_TEST_CODEX to an isolation-capable CLI")
class NativeCatalog(unittest.IsolatedAsyncioTestCase):
    async def capture(self, tools, *, model=None):
        with (
            tempfile.TemporaryDirectory() as tmp,
            HTTPServer(("127.0.0.1", 0), Endpoint) as server,
        ):
            server.requests = []
            worker = threading.Thread(
                target=server.serve_forever, args=(0.05,), daemon=True
            )
            worker.start()
            empty = Path(tmp) / "empty"
            empty.write_text("{}")
            cli = Path(CLI).resolve(strict=True)
            spawn = asyncio.create_subprocess_exec

            async def local_only(*cmd, **params):
                self.assertEqual(cmd[:2], (cli, "app-server"))
                home = Path(params["env"]["CODEX_HOME"])
                self.assertEqual((home / "auth.json").resolve(), empty.resolve())
                (home / "config.toml").write_text(
                    'model_provider="fixture"\n[model_providers.fixture]\n'
                    'name="Fixture"\nwire_api="responses"\n'
                    f'base_url="http://127.0.0.1:{server.server_port}/v1"\n'
                    "supports_websockets=false\nrequest_max_retries=0\nstream_max_retries=0\n"
                )
                return await spawn(*cmd, **params)

            settings = NativeCodex(None, None, None).settings(tools)
            if model is not None:
                settings["model"] = model
            settings["system_prompt"] = "Read the supplied request."
            try:
                with patch("asyncio.create_subprocess_exec", side_effect=local_only):
                    async with asyncio.timeout(20), isolated(cli, empty) as client:
                        await client.start(settings, "Find the note.")
                        with self.assertRaisesRegex(ValueError, "Codex request failed"):
                            while True:
                                await client.read()
            finally:
                server.shutdown()
                worker.join(timeout=5)
            (request,) = server.requests
            self.assertEqual(request["model"], settings["model"])
            self.assertFalse(request.get("tools"))
            messages = [
                (entry["role"], part["text"])
                for entry in request["input"]
                for part in entry.get("content", [])
            ]
            self.assertEqual(
                messages,
                [("developer", settings["system_prompt"]), ("user", "Find the note.")],
            )
            return [
                (namespace["name"], tool["name"])
                for entry in request["input"]
                for namespace in entry.get("tools", [])
                for tool in namespace["tools"]
            ]

    async def test_no_builtin_tools_or_duplicate_instructions_for_judging(self):
        self.assertEqual(await self.capture([]), [])

    async def test_terra_has_the_same_tool_free_wire_contract(self):
        self.assertEqual(await self.capture([], model="gpt-6.1-terra"), [])

    async def test_native_agent_only_sees_the_supplied_catalog(self):
        tool = {
            "name": "lookup",
            "description": "Read notes.",
            "inputSchema": {"type": "object", "properties": {}},
        }
        self.assertEqual(await self.capture([tool]), [("functions", "lookup")])
