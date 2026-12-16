"""Exercise recall through a local binary and a disposable, loopback-only database."""

import argparse
import asyncio
import hashlib
import json
import os
import secrets
import subprocess
import tempfile
import time
from contextlib import AsyncExitStack, asynccontextmanager
from pathlib import Path

from measure_memory_catalog import LEGACY_PROTOCOL, encode

# Same multi-platform 4.1.0 digest as tests/common/storage_memory.rs.
IMAGE = "surrealdb/surrealdb@sha256:815b6c5014bba3d4056cceae3f2cd5bfe0264fb55033ee2298978a190b91d56e"
TOPIC = "archive workshop garden climate manual inspection"
COUNT = 576


def docker(*args):
    result = subprocess.run(
        ["docker", *args], check=False, capture_output=True, timeout=35, text=True
    )
    if result.returncode:
        # Never include the launch command with its temporary password.
        raise RuntimeError(f"Docker {args[0]} failed (exit {result.returncode})")
    return result.stdout.strip()


def endpoint(cid):
    addr = docker("port", cid, "8000/tcp")
    if (
        not addr.startswith("127.0.0.1:")
        or not addr.removeprefix("127.0.0.1:").isdigit()
    ):
        raise RuntimeError("Expected a single local database port")
    subprocess.run(
        [
            "curl",
            "--noproxy",
            "*",
            "-fsS",
            "--max-time",
            "3",
            "--retry",
            "8",
            "--retry-connrefused",
            "--retry-all-errors",
            "--retry-delay",
            "1",
            "http://" + addr + "/version",
        ],
        timeout=30,
        check=True,
        capture_output=True,
    )
    return addr


def fixture(i):
    # The oldest record must survive >512 newer, weaker matches.
    subject = TOPIC if i == 0 else "archive workshop"
    return (
        f"Tag {41225010 + i} {subject}. "
        + "red oak elm ash fir cedar pine willow lime moss. " * 1024
    )


@asynccontextmanager
async def client(binary, home, cid, password):
    env = {
        "HOME": str(home),
        "TMPDIR": str(home),
        "SURREALDB_EMBEDDED": "false",
        "SURREALDB_ALLOW_REMOTE_V4_INDEX_REBUILD": "true",
        "SURREALDB_URL": "ws://" + endpoint(cid) + "/rpc",
        "SURREALDB_USERNAME": "root",
        "SURREALDB_PASSWORD": password,
        "SURREALDB_NAMESPACE": "diagnostic",
        "SURREALDB_DB_NAME": "diagnostic",
        "EMBEDDINGS_ENABLED": "false",
        "NER_EXTRACTOR": "regex",
    }
    proc = await asyncio.create_subprocess_exec(
        binary,
        "serve",
        env=env,
        cwd=home,
        stdin=asyncio.subprocess.PIPE,
        stdout=asyncio.subprocess.PIPE,
        stderr=asyncio.subprocess.DEVNULL,
        limit=4 * 1024 * 1024,
    )
    seq = 0

    async def rpc(method, args, notify=False):
        nonlocal seq
        seq += 1
        payload = {"jsonrpc": "2.0", "method": method, "params": args}
        if not notify:
            payload["id"] = seq
        proc.stdin.write(encode(payload) + b"\n")
        await proc.stdin.drain()
        if notify:
            return
        while line := await proc.stdout.readline():
            reply = json.loads(line)
            if reply.get("id") == seq:
                return reply["result"]
        raise RuntimeError("MCP exited before replying")

    async def call(name, args):
        result = await rpc("tools/call", {"name": name, "arguments": args})
        data = result["structuredContent"]
        if result.get("isError"):
            raise RuntimeError(data.get("code", "tool failure"))
        return data

    try:
        await rpc(
            "initialize",
            {
                "protocolVersion": LEGACY_PROTOCOL,
                "capabilities": {},
                "clientInfo": {"name": "pressure", "version": "1"},
            },
        )
        await rpc("notifications/initialized", {}, True)
        yield call
    finally:
        if proc.returncode is None:
            proc.stdin.close()
            try:
                await asyncio.wait_for(proc.wait(), 5)
            except TimeoutError:
                proc.kill()
                await proc.wait()


async def seed(binary, home, cid, password):
    async with client(binary, home, cid, password) as call:
        for start in range(0, COUNT, 16):
            items = [{"content": fixture(j)} for j in range(start, start + 16)]
            batch = await call("remember", {"items": items})
            if [x["status"] for x in batch["results"]] != ["stored"] * len(items):
                raise RuntimeError("incomplete seed")
        print(f"Seeded {COUNT} synthetic observations", flush=True)


async def timed_recall(call, label, fields):
    start = time.monotonic()
    page = await call("recall", fields)
    elapsed = round((time.monotonic() - start) * 1000)
    rows = page["items"]
    if label == "absent":
        if rows:
            raise AssertionError("unexpected evidence")
    elif not rows or "41225010" not in rows[0]["content"]:
        raise AssertionError("lost strongest source")
    return elapsed, hashlib.sha256(encode([row["content"] for row in rows])).hexdigest()


async def measure(binary, home, cid, password, clients):
    async with AsyncExitStack() as stack:
        # Serialize schema bootstrap, then launch each wave on ready clients.
        calls = []
        for i in range(clients):
            directory = Path(home) / f"client-{i}"
            directory.mkdir()
            calls.append(
                await stack.enter_async_context(
                    client(binary, directory, cid, password)
                )
            )
        for label, fields in [
            ("broad", {"hints": TOPIC}),
            ("fallback", {"query": "archive workshop garden oak lighthouse"}),
            ("required", {"query": "41225010", "hints": TOPIC}),
            ("absent", {"hints": "lighthouse ferry coastal departure"}),
        ]:
            async with asyncio.TaskGroup() as group:
                tasks = [
                    group.create_task(timed_recall(call, label, fields))
                    for call in calls
                ]
            batch = [task.result() for task in tasks]
            if len({digest for _, digest in batch}) != 1:
                raise AssertionError(f"{label} returned inconsistent results")
            stats = docker(
                "stats", "--no-stream", "--format", "{{.MemUsage}} {{.BlockIO}}", cid
            )
            print(
                label,
                "ms",
                sorted(ms for ms, _ in batch),
                batch[0][1][:16],
                stats,
                flush=True,
            )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--memory-mib", type=int, choices=[512, 768, 1024], default=512)
    parser.add_argument("--clients", type=int, choices=[1, 2, 4, 8], default=1)
    parser.add_argument(
        "--scan-batch-kib",
        type=int,
        choices=[128, 512, 2048],
        help="Override SurrealDB's decoded scan batch target inside the disposable container",
    )
    parser.add_argument(
        "--transaction-cache-size",
        type=int,
        choices=[32, 128, 512],
        help="Override the disposable database's per-transaction cache entry limit",
    )
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    password = secrets.token_hex(24)
    host = docker("context", "inspect", "--format", "{{.Endpoints.docker.Host}}")
    if not host.startswith("unix://") or not os.environ.get(
        "DOCKER_HOST", host
    ).startswith("unix://"):
        raise RuntimeError("Use a local Docker socket")
    with tempfile.TemporaryDirectory(prefix="recall-pressure-") as home:
        config = []
        if args.scan_batch_kib:
            config = ["--env", f"SURREAL_SCAN_BATCH_BYTES={args.scan_batch_kib}KiB"]
        if args.transaction_cache_size:
            config.extend(
                [
                    "--env",
                    f"SURREAL_TRANSACTION_CACHE_SIZE={args.transaction_cache_size}",
                ]
            )
        cid = docker(
            "run",
            "--detach",
            "--pull=never",
            "--publish",
            "127.0.0.1::8000",
            "--memory",
            "2g",
            "--memory-swap",
            "2g",
            "--cpus",
            "2",
            *config,
            IMAGE,
            "start",
            "--log",
            "warn",
            "--user",
            "root",
            "--pass",
            password,
            "--bind",
            "0.0.0.0:8000",
            "surrealkv:///tmp/diag",
        )
        try:
            asyncio.run(asyncio.wait_for(seed(binary, home, cid, password), 180))
            docker("stop", cid)
            limit = f"{args.memory_mib}m"
            docker("update", "--memory", limit, "--memory-swap", limit, cid)
            docker("start", cid)
            try:
                asyncio.run(
                    asyncio.wait_for(
                        measure(binary, home, cid, password, args.clients), 140
                    )
                )
            finally:
                print(
                    docker(
                        "inspect",
                        "--format",
                        "OOMKilled={{.State.OOMKilled}} limit={{.HostConfig.Memory}} swap+RAM={{.HostConfig.MemorySwap}}",
                        cid,
                    )
                )
        finally:
            docker("rm", "-f", cid)


if __name__ == "__main__":
    main()
