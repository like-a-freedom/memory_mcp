"""Measure one isolated stdio tools/list catalog. No memory tool calls."""
import argparse
import asyncio
import hashlib
import json
from pathlib import Path
import tempfile


def encode(value):
    return json.dumps(value, ensure_ascii=False, sort_keys=True,
                      separators=(",", ":"), allow_nan=False).encode()


def summarize(tools):
    rows = {}
    for tool in tools:
        name = tool["name"]
        if not isinstance(name, str) or not name or name in rows:
            raise ValueError("Invalid or duplicate tool name")
        schema = tool["inputSchema"]
        rows[name] = {"tool_bytes": len(encode(tool)),
                      "output_schema_bytes": len(encode(tool["outputSchema"])) if "outputSchema" in tool else 0,
                      "schema_bytes": len(encode(schema)),
                      "required": schema.get("required", []),
                      "top_level_fields": len(schema.get("properties", {}))}
    if not rows:
        raise ValueError("Empty catalog")
    data = encode(tools)
    return {"tools": rows, "count": len(rows), "catalog_bytes": len(data),
            "catalog_sha256": hashlib.sha256(data).hexdigest()}


async def measure(process):
    async def request(number, method, params):
        message = {"jsonrpc": "2.0", "method": method, "params": params}
        if number is not None:
            message["id"] = number
        process.stdin.write(encode(message) + b"\n")
        await process.stdin.drain()
        if number is None:
            return
        while True:
            line = await process.stdout.readline()
            if not line:
                raise RuntimeError("Server exited before responding")
            reply = json.loads(line)
            if "id" not in reply:
                continue
            if reply["id"] != number or "error" in reply:
                raise RuntimeError(f"Unexpected response to {method}")
            return reply["result"]

    info = await request(1, "initialize", {"protocolVersion": "2025-11-25",
                         "capabilities": {}, "clientInfo": {"name": "catalog", "version": "1"}})
    await request(None, "notifications/initialized", {})
    tools, params, seen = [], {}, set()
    for number in range(2, 102):
        page = await request(number, "tools/list", params)
        tools.extend(page["tools"])
        cursor = page.get("nextCursor")
        if cursor is None:
            return {**summarize(tools), "server": info["serverInfo"],
                    "protocol": info["protocolVersion"]}
        if not isinstance(cursor, str) or not cursor or cursor in seen:
            raise ValueError("Invalid continuation")
        seen.add(cursor)
        params = {"cursor": cursor}
    raise ValueError("Too many catalog pages")


async def run(binary):
    binary = binary.resolve(strict=True)
    digest = hashlib.sha256()
    with binary.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    with tempfile.TemporaryDirectory() as root:
        env = dict(HOME=root, SURREALDB_EMBEDDED="true",
                   SURREALDB_DATA_DIR=str(Path(root) / "db"),
                   SURREALDB_NAMESPACE="catalog", SURREALDB_DB_NAME="catalog",
                   SURREALDB_USERNAME="root", SURREALDB_PASSWORD="root",
                   EMBEDDINGS_ENABLED="false", NER_EXTRACTOR="regex",
                   MEMORY_LOG_FILE=str(Path(root) / "server.log"))
        process = await asyncio.create_subprocess_exec(
            str(binary), "serve", cwd=root, env=env, stdin=asyncio.subprocess.PIPE,
            stdout=asyncio.subprocess.PIPE, stderr=asyncio.subprocess.DEVNULL,
            limit=4 * 1024 * 1024)
        try:
            result = await asyncio.wait_for(measure(process), 30)
            return {**result, "binary_sha256": digest.hexdigest()}
        finally:
            if process.returncode is None:
                try:
                    process.kill()
                except ProcessLookupError:
                    pass
            await asyncio.wait_for(process.communicate(), 5)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    print(json.dumps(asyncio.run(run(parser.parse_args().binary)), indent=2, sort_keys=True))
