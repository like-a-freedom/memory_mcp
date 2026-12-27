"""Private, ephemeral stdio transport for the installed Codex app-server."""

import asyncio
import json
import tempfile
from contextlib import asynccontextmanager
from pathlib import Path

from codex_backend import MODEL, TERRA

_DISABLED = [
    "apps",
    "plugins",
    "hooks",
    "memories",
    "shell_tool",
    "unified_exec",
    "computer_use",
    "view_image",
    "browser_use",
    "image_generation",
    "in_app_browser",
    "goals",
    "sleep_tool",
    "tool_suggest",
    "unbounded_connection_retries",
]


@asynccontextmanager
async def isolated(binary, auth):
    with tempfile.TemporaryDirectory() as root:
        home, work = Path(root) / "config", Path(root) / "work"
        home.mkdir()
        work.mkdir()
        (home / "auth.json").symlink_to(auth)
        command = [
            binary,
            "app-server",
            "--stdio",
            "--enable",
            "skip_host_skill_discovery",
        ]
        for flag in _DISABLED:
            command.extend(["--disable", flag])
        for setting in (
            'web_search="disabled"',
            'approval_policy="never"',
            'model_reasoning_effort="low"',
            'sandbox_mode="read-only"',
            "project_doc_max_bytes=0",
            "agents.enabled=false",
        ):
            command.extend(["-c", setting])
        child = await asyncio.create_subprocess_exec(
            *command,
            cwd=work,
            env={
                "HOME": root,
                "CODEX_HOME": str(home),
                "PATH": "/usr/bin:/bin",
                "LANG": "en_US.UTF-8",
            },
            stdin=asyncio.subprocess.PIPE,
            stdout=asyncio.subprocess.PIPE,
            stderr=asyncio.subprocess.DEVNULL,
            limit=4 * 1024 * 1024,
        )
        try:
            yield Connection(child, work)
            child.stdin.close()
            async with asyncio.timeout(10):
                # Drain residual notifications so EOF shutdown cannot block on stdout.
                while await child.stdout.read(65536):
                    pass
                if await child.wait():
                    raise ValueError("Unclean Codex shutdown")
        finally:
            if child.returncode is None:
                child.kill()
                await asyncio.wait_for(child.wait(), 5)


def _failure(event):
    # Never include server-supplied messages, URLs, identifiers or unknown keys.
    params = event.get("params", {})
    if not isinstance(params, dict):
        return "Codex request failed"
    error = event.get("error", params.get("error"))
    info = error.get("codexErrorInfo") if isinstance(error, dict) else None
    category, status = "unknown", None
    if isinstance(info, str) and info in {
        "rateLimitExceeded",
        "usageLimitExceeded",
        "sessionBudgetExceeded",
        "serverOverloaded",
        "internalServerError",
        "badRequest",
        "unauthorized",
        "modelNotFound",
        "contextWindowExceeded",
        "policyCapacityUnavailable",
    }:
        category = info
    elif isinstance(info, dict):
        for key in (
            "httpConnectionFailed",
            "responseStreamConnectionFailed",
            "responseStreamDisconnected",
            "responseTooManyFailedAttempts",
        ):
            if isinstance(info.get(key), dict):
                category = key
                code = info[key].get("httpStatusCode")
                if type(code) is int and 100 <= code <= 599:
                    status = code
                break
    retry = params.get("willRetry")
    if type(retry) is not bool:
        retry = None
    return f"Codex request failed ({category}, HTTP={status}, willRetry={retry})"


class Connection:
    def __init__(self, child, cwd):
        self.child = child
        self.cwd = cwd

    async def send(self, message):
        data = json.dumps(message, ensure_ascii=False, allow_nan=False).encode() + b"\n"
        self.child.stdin.write(data)
        await self.child.stdin.drain()

    async def read(self):
        from harness.submission import load_json

        line = await self.child.stdout.readline()
        if not line:
            raise ValueError("Unexpected Codex EOF")
        event = load_json(line)
        if "error" in event or event.get("method") == "error":
            raise ValueError(_failure(event))
        return event

    async def request(self, index, method, params):
        await self.send({"id": index, "method": method, "params": params})
        while True:
            event = await self.read()
            if "id" in event:
                if event["id"] != index or "result" not in event:
                    raise ValueError("Unexpected Codex request")
                return event["result"]
            if event["method"] in (
                "item/started",
                "item/completed",
                "thread/tokenUsage/updated",
            ):
                raise ValueError("Unexpected event before turn")

    async def open_thread(self, settings):
        model = settings["model"]
        if model != MODEL and (model != TERRA or settings["tools"]):
            raise ValueError("A different model is allowed only for tool-free judging")
        await self.request(
            1,
            "initialize",
            {
                "clientInfo": {"name": "agent_eval", "version": "0.1.0"},
                "capabilities": {"experimentalApi": True},
            },
        )
        await self.send({"method": "initialized"})
        thread = await self.request(
            2,
            "thread/start",
            {
                "model": model,
                "allowProviderModelFallback": False,
                "ephemeral": True,
                "approvalPolicy": "never",
                "sandbox": "read-only",
                "cwd": str(self.cwd),
                "environments": [],
                "isolatedDynamicTools": True,
                # One explicit instruction. Empty base also prevents duplication
                # on isolated tool-free turns in Codex 0.179.0-alpha.3.
                "baseInstructions": "",
                "developerInstructions": settings["system_prompt"],
                "dynamicTools": settings["tools"],
            },
        )
        if thread.get("isolatedDynamicTools") is not True:
            raise ValueError("Codex did not confirm isolatedDynamicTools")
        if (
            thread["model"] != model
            or thread["approvalPolicy"] != "never"
            or thread["instructionSources"]
            or thread["reasoningEffort"] != settings["reasoning_effort"]
            or thread["sandbox"] != {"type": "readOnly", "networkAccess": False}
            or thread["thread"]["ephemeral"] is not True
        ):
            raise ValueError("Unexpected native configuration")
        return thread["thread"]["id"]

    async def start(self, settings, text):
        thread_id = await self.open_thread(settings)
        started = await self.request(
            3,
            "turn/start",
            {
                "threadId": thread_id,
                "input": [{"type": "text", "text": text}],
                "effort": settings["reasoning_effort"],
                **(
                    {"outputSchema": settings["output_schema"]}
                    if "output_schema" in settings
                    else {}
                ),
            },
        )
        return thread_id, started["turn"]["id"]


async def preflight(cli, auth, *, model=MODEL):
    """Check capabilities before reserving work. No turn or test input."""
    async with asyncio.timeout(30), isolated(cli, auth) as client:
        await client.open_thread(
            {
                "model": model,
                "system_prompt": "Check isolation.",
                "tools": [],
                "reasoning_effort": "low",
            }
        )
