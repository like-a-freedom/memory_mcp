"""Small POSIX stdio probe. Each request and the EOF handshake have a deadline."""

import json
import os
import select
import shutil
import subprocess
import tempfile
from contextlib import contextmanager
from pathlib import Path
from time import monotonic

from release import sha

ENV = {
    "SURREALDB_EMBEDDED": "true",
    "SURREALDB_DB_NAME": "smoke",
    "SURREALDB_NAMESPACE": "main",
    "SURREALDB_USERNAME": "root",
    "SURREALDB_PASSWORD": "root",
    "EMBEDDINGS_ENABLED": "false",
    "NER_EXTRACTOR": "regex",
}
PROTOCOL = "2026-07-28"
TIMEOUT = 45


def inventory(root):
    if root.is_symlink() or not root.is_dir():
        raise ValueError("Missing store or link")
    files = {}
    for path in sorted(root.rglob("*")):
        if path.is_symlink() or not (path.is_dir() or path.is_file()):
            raise ValueError("Unexpected store entry")
        if path.is_file():
            files[str(path.relative_to(root))] = [path.stat().st_size, sha(path)]
    if not files:
        raise ValueError("Empty store")
    return files


def accepted(count, results):
    if not isinstance(results, list) or len(results) != count:
        raise ValueError("Unfinished write")
    ids = []
    for index, row in enumerate(results):
        if row["index"] != index:
            raise ValueError("Unordered write")
        if row["status"] == "stored" and isinstance(row.get("id"), str) and row["id"]:
            ids.append(row["id"])
        elif row["status"] != "rejected" or not row.get("error", {}).get("code"):
            raise ValueError("Unknown receipt")
    return ids


def observe(source, result):
    items = result.get("items")
    if not isinstance(items, list) or len(items) != 1 or items[0].get("id") != source:
        return "unavailable"
    content = items[0].get("content")
    return "visible" if isinstance(content, str) and content.strip() else "unavailable"


def verify_sources(server, ids, seconds=TIMEOUT):
    deadline = monotonic() + seconds
    observations = []
    for source in sorted(set(ids)):
        remaining = deadline - monotonic()
        if remaining <= 0:
            raise TimeoutError("Source verification incomplete")
        result = server.call("recall", {"ids": [source]}, remaining)
        if (
            result.get("isError")
            or observe(source, result["structuredContent"]) != "visible"
        ):
            raise ValueError("Stored source unavailable")
        observations.append([source, "visible"])
    return observations


class Server:
    def __init__(self, binary, store, write, *, retract=False):
        started = monotonic()
        grants = "memory:read,memory:write" if write else "memory:read"
        if retract:
            grants += ",memory:retract"
        env = dict(
            ENV,
            SURREALDB_DATA_DIR=str(store),
            MEMORY_LOG_FILE=str(store.parent / "log"),
            MEMORY_MCP_STDIO_GRANTS=grants,
        )
        self.child = subprocess.Popen(
            [binary, "serve"],
            cwd=store.parent,
            env=env,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            bufsize=0,
        )
        self.seq = 0
        try:
            os.set_blocking(self.child.stdin.fileno(), False)
            info = self.rpc("server/discover", {})["result"]
            versions = info.get("supportedVersions")
            if (
                not isinstance(versions, list)
                or PROTOCOL not in versions
                or not isinstance(info.get("capabilities", {}).get("tools"), dict)
            ):
                raise ValueError(f"Expected MCP {PROTOCOL} with tools")
            response = self.rpc("tools/list", {})["result"]
            self.tools = response["tools"]
            expected = ["recall", "remember"] if write else ["recall"]
            if retract:
                expected.append("retract")
            if (
                sorted(t["name"] for t in self.tools) != expected
                or "nextCursor" in response
            ):
                raise ValueError("Unexpected grants")
            self.startup_ms = (monotonic() - started) * 1000
        except BaseException:
            self.close()
            raise

    def rpc(self, method, params, timeout=TIMEOUT):
        self.seq += 1
        meta = {
            "io.modelcontextprotocol/protocolVersion": PROTOCOL,
            "io.modelcontextprotocol/clientInfo": {
                "name": "dolphin-offline",
                "version": "1",
            },
            "io.modelcontextprotocol/clientCapabilities": {},
        }
        data = {
            "jsonrpc": "2.0",
            "id": self.seq,
            "method": method,
            "params": {**params, "_meta": meta},
        }
        request = json.dumps(data).encode() + b"\n"
        deadline = monotonic() + timeout
        while request:
            if not select.select(
                [], [self.child.stdin], [], max(0, deadline - monotonic())
            )[1]:
                raise TimeoutError(method)
            written = os.write(self.child.stdin.fileno(), request)
            request = request[written:]
        frame = bytearray()
        while not frame.endswith(b"\n"):
            if not select.select(
                [self.child.stdout], [], [], max(0, deadline - monotonic())
            )[0]:
                raise TimeoutError(method)
            chunk = os.read(self.child.stdout.fileno(), 65536)
            if not chunk or len(frame) + len(chunk) > 4 * 1024 * 1024:
                raise ValueError("Invalid MCP frame")
            frame.extend(chunk)
        reply = json.loads(frame)
        if reply.get("jsonrpc") != "2.0" or reply.get("id") != self.seq:
            raise ValueError("Unexpected MCP response")
        if "error" not in reply and method != "tools/call":
            result = reply.get("result")
            if not isinstance(result, dict) or result.get("resultType") != "complete":
                raise ValueError(f"Incomplete MCP response to {method}")
            if result.get("cacheScope") != "private" or result.get("ttlMs") != 0:
                raise ValueError(f"Unexpected cache policy for {method}")
        return reply

    def call(self, name, args, timeout=TIMEOUT):
        reply = self.rpc("tools/call", {"name": name, "arguments": args}, timeout)
        result = reply.get("result", {})
        if (
            "error" in reply
            or not isinstance(result, dict)
            or result.get("resultType") != "complete"
            or not isinstance(result.get("content"), list)
        ):
            raise ValueError("Invalid MCP response")
        if result.get("isError") is True:
            return result
        if result.get("isError", False) is not False or not isinstance(
            result.get("structuredContent"), dict
        ):
            raise ValueError("Invalid memory result")
        return result

    def close(self):
        try:
            self.child.stdin.close()
            if self.child.wait(timeout=15) != 0:
                raise ValueError("Unclean shutdown")
        finally:
            if self.child.poll() is None:
                self.child.kill()
                self.child.wait(timeout=5)
            self.child.stdout.close()


@contextmanager
def clone(binary, base, files):
    if inventory(base) != files:
        raise ValueError("Store changed")
    with tempfile.TemporaryDirectory(dir=base.parent.parent) as tmp:
        started = monotonic()
        target = Path(tmp) / "db"
        shutil.copytree(base, target, symlinks=True)
        copy_ms = (monotonic() - started) * 1000
        if inventory(target) != files:
            raise ValueError("Copy mismatch")
        server = Server(binary, target, False)
        try:
            yield server, copy_ms
        finally:
            server.close()
            if inventory(base) != files:
                raise ValueError("Frozen base changed")
