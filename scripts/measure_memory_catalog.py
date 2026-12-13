"""Measure one isolated stdio or authenticated HTTP tools/list catalog."""
import argparse
import asyncio
import hashlib
import json
from pathlib import Path
import socket
import subprocess
import tempfile
import time
import urllib.request

MODERN_PROTOCOL = "2026-07-28"
LEGACY_PROTOCOL = "2025-11-25"
TEST_BOOTSTRAP_KEY = (
    "mem_sk_ak_01234567-89ab-4cde-8f01-23456789abcd_conformancesuite0123456789abcdef"
)


def encode(value):
    return json.dumps(value, ensure_ascii=False, sort_keys=True,
                      separators=(",", ":"), allow_nan=False).encode()


def modern_meta():
    return {
        "io.modelcontextprotocol/protocolVersion": MODERN_PROTOCOL,
        "io.modelcontextprotocol/clientCapabilities": {},
    }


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


def measure_http_payload(raw_bytes, content_type, expected_id):
    text = raw_bytes.decode("utf-8")
    if "text/event-stream" in (content_type or ""):
        for line in text.splitlines():
            if line.startswith("data:"):
                payload = json.loads(line[5:].strip())
                if payload.get("id") == expected_id:
                    if "error" in payload:
                        raise RuntimeError(f"Unexpected HTTP MCP error: {payload['error']}")
                    return payload["result"]
        raise RuntimeError(f"Missing SSE JSON-RPC result for id={expected_id}")
    payload = json.loads(text)
    if payload.get("id") != expected_id or "error" in payload:
        raise RuntimeError(f"Unexpected HTTP MCP response: {payload}")
    return payload["result"]


async def measure(process, protocol=LEGACY_PROTOCOL):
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

    if protocol == MODERN_PROTOCOL:
        info = {"serverInfo": {"name": "rmcp", "protocol": MODERN_PROTOCOL},
                "protocolVersion": MODERN_PROTOCOL}
        start_id = 1
    else:
        info = await request(1, "initialize", {"protocolVersion": protocol,
                             "capabilities": {}, "clientInfo": {"name": "catalog", "version": "1"}})
        await request(None, "notifications/initialized", {})
        start_id = 2

    tools, params, seen = [], {}, set()
    for number in range(start_id, start_id + 100):
        req_params = dict(params)
        if protocol == MODERN_PROTOCOL:
            req_params["_meta"] = modern_meta()
        page = await request(number, "tools/list", req_params)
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


def _file_sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def run_http(binary, protocol=LEGACY_PROTOCOL):
    binary = binary.resolve(strict=True)
    binary_sha256 = _file_sha256(binary)
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as sock:
        sock.bind(("127.0.0.1", 0))
        bind_addr = f"127.0.0.1:{sock.getsockname()[1]}"
    with tempfile.TemporaryDirectory() as root:
        storage_url = "mem://"
        env = {
            "PATH": "/usr/bin:/bin:/usr/sbin:/sbin",
            "HOME": root,
            "TMPDIR": root,
            "RUST_LOG": "warn",
            "MEMORY_MCP_HTTP_BIND": bind_addr,
            "MEMORY_MCP_HTTP_PUBLIC_BASE_URL": "http://localhost",
            "ALLOWED_HOSTS": f"localhost,{bind_addr}",
            "ALLOWED_ORIGINS": "http://localhost",
            "MEMORY_MCP_API_KEY_PEPPER": "x" * 40,
            "MEMORY_MCP_HTTP_SIGNUP_MODE": "invite_only",
            "MEMORY_MCP_HTTP_CSRF_KEY": "0" * 64,
            "MEMORY_MCP_HTTP_SESSION_KEY": "0" * 64,
            "SURREALDB_CONTROL_URL": storage_url,
            "SURREALDB_CONTROL_USERNAME": "root",
            "SURREALDB_CONTROL_PASSWORD": "root",
            "SURREALDB_CONTROL_DB": "control",
            "SURREALDB_CONTROL_NAMESPACE": "control",
            "SURREALDB_TENANT_URL": storage_url,
            "SURREALDB_TENANT_USERNAME": "root",
            "SURREALDB_TENANT_PASSWORD": "root",
            "SURREALDB_TENANT_DB": "tenant",
            "SURREALDB_TENANT_NAMESPACE": "tenant",
            "MEMORY_MCP_HTTP_AUTH_METHODS": "local",
            "MEMORY_MCP_HTTP_LOCAL_DEFAULT_PLAN_VERSION": "1",
            "MEMORY_MCP_HTTP_MAX_INGESTED_BYTES": "1073741824",
            "MEMORY_MCP_HTTP_MAX_EPISODE_COUNT": "100000",
            "MEMORY_MCP_HTTP_INGEST_PER_MINUTE": "60",
            "MEMORY_MCP_HTTP_MAX_OPEN_APP_SESSIONS": "32",
            "MEMORY_MCP_HTTP_MAX_ACTIVE_API_KEYS": "5",
            "MEMORY_MCP_HTTP_PER_TENANT_REQUEST_CONCURRENCY": "4",
            "MEMORY_MCP_HTTP_EXTRACTION_CONCURRENCY": "2",
            "MEMORY_MCP_HTTP_TEST_BOOTSTRAP": f"catalog={TEST_BOOTSTRAP_KEY}",
            "EMBEDDINGS_ENABLED": "false",
            "NER_EXTRACTOR": "regex",
            "MEMORY_LOG_FILE": str(Path(root) / "server.log"),
        }
        proc = subprocess.Popen(
            [str(binary)], cwd=root, env=env,
            stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
        )
        try:
            deadline = time.monotonic() + 60.0
            bound = None
            while time.monotonic() < deadline:
                line = proc.stdout.readline()
                if not line:
                    if proc.poll() is not None:
                        log_file = Path(root) / "server.log"
                        log_tail = log_file.read_text() if log_file.exists() else ""
                        raise RuntimeError(f"HTTP server exited early: {proc.stderr.read()} {log_tail}")
                    continue
                if line.startswith("memory_mcp_http bound="):
                    bound = line.split("=", 1)[1].strip()
                    break
            if not bound:
                raise RuntimeError("HTTP server did not bind in time")

            base = f"http://{bound}"
            while time.monotonic() < deadline:
                try:
                    req = urllib.request.Request(f"{base}/health/ready", headers={"Host": bound})
                    with urllib.request.urlopen(req, timeout=2) as resp:
                        if 200 <= resp.status < 300:
                            break
                except Exception:
                    time.sleep(0.05)

            def post_mcp(req_id, method, params, headers_extra=None):
                body = encode({"jsonrpc": "2.0", "id": req_id, "method": method, "params": params})
                hdrs = {
                    "Host": "localhost",
                    "Content-Type": "application/json",
                    "Accept": "application/json, text/event-stream",
                    "Authorization": f"Bearer {TEST_BOOTSTRAP_KEY}",
                    "MCP-Protocol-Version": protocol,
                }
                if protocol == MODERN_PROTOCOL:
                    hdrs["Mcp-Method"] = method
                if headers_extra:
                    hdrs.update(headers_extra)
                req = urllib.request.Request(f"{base}/mcp", data=body, headers=hdrs, method="POST")
                with urllib.request.urlopen(req, timeout=15) as resp:
                    raw = resp.read()
                    ct = resp.headers.get("Content-Type", "")
                    sid = resp.headers.get("Mcp-Session-Id")
                    return measure_http_payload(raw, ct, req_id), sid

            extra = {}
            if protocol != MODERN_PROTOCOL:
                init_res, sid = post_mcp(1, "initialize", {
                    "protocolVersion": protocol,
                    "capabilities": {},
                    "clientInfo": {"name": "catalog", "version": "1"},
                })
                if sid:
                    extra["Mcp-Session-Id"] = sid
                info = init_res
                start_id = 2
            else:
                info = {"serverInfo": {"name": "memory_mcp_http", "protocol": MODERN_PROTOCOL},
                        "protocolVersion": MODERN_PROTOCOL}
                start_id = 1

            tools, params, seen = [], {}, set()
            for number in range(start_id, start_id + 100):
                req_params = dict(params)
                if protocol == MODERN_PROTOCOL:
                    req_params["_meta"] = modern_meta()
                page = post_mcp(number, "tools/list", req_params, extra)[0]
                tools.extend(page["tools"])
                cursor = page.get("nextCursor")
                if cursor is None:
                    return {**summarize(tools), "server": info["serverInfo"],
                            "protocol": info["protocolVersion"], "transport": "streamable-http",
                            "binary_sha256": binary_sha256}
                if not isinstance(cursor, str) or not cursor or cursor in seen:
                    raise ValueError("Invalid continuation")
                seen.add(cursor)
                params = {"cursor": cursor}
            raise ValueError("Too many catalog pages")
        finally:
            proc.terminate()
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait(timeout=5)


async def run(binary, protocol=LEGACY_PROTOCOL):
    binary = binary.resolve(strict=True)
    binary_sha256 = _file_sha256(binary)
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
            result = await asyncio.wait_for(measure(process, protocol=protocol), 30)
            return {**result, "binary_sha256": binary_sha256}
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
    parser.add_argument("--transport", choices=("stdio", "http"), default="stdio")
    parser.add_argument("--protocol", choices=(LEGACY_PROTOCOL, MODERN_PROTOCOL), default=LEGACY_PROTOCOL)
    args = parser.parse_args()
    if args.transport == "http":
        out = run_http(args.binary, protocol=args.protocol)
    else:
        out = asyncio.run(run(args.binary, protocol=args.protocol))
    print(json.dumps(out, indent=2, sort_keys=True))
