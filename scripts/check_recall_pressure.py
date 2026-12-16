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
MIXED = ("broad", "fallback", "required", "absent")
CASES = {
    "broad": {"hints": TOPIC},
    "fallback": {"query": "archive workshop garden oak lighthouse"},
    "required": {"query": "41225010", "hints": TOPIC},
    "absent": {"hints": "lighthouse ferry coastal departure"},
    "subject": {
        "query": "archive",
        "hints": "workshop garden climate manual inspection",
    },
    "number": {"hints": TOPIC + " 41225010"},
    # Most records share the subject and just one descriptor.
    "sparse": {"query": TOPIC + " lighthouse ferry coastal departure"},
}


def usage(cid):
    return docker("stats", "--no-stream", "--format", "{{.MemUsage}} {{.BlockIO}}", cid)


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
async def client(binary, home, address, password):
    env = {
        "HOME": str(home),
        "TMPDIR": str(home),
        "SURREALDB_EMBEDDED": "false",
        "SURREALDB_ALLOW_REMOTE_V4_INDEX_REBUILD": "true",
        "SURREALDB_URL": "ws://" + address + "/rpc",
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


async def seed(binary, home, cid, password, count):
    async with client(binary, home, endpoint(cid), password) as call:
        for start in range(0, count, 16):
            items = [{"content": fixture(j)} for j in range(start, start + 16)]
            batch = await call("remember", {"items": items})
            if [x["status"] for x in batch["results"]] != ["stored"] * len(items):
                raise RuntimeError("incomplete seed")
        print(f"Seeded {count} synthetic observations", flush=True)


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


async def measure(
    binary, home, cid, password, clients, rounds, concurrent_start, sequence
):
    address = endpoint(cid)
    async with AsyncExitStack() as stack:

        async def open_reader(i):
            directory = Path(home) / f"client-{i}"
            directory.mkdir()
            return await stack.enter_async_context(
                client(binary, directory, address, password)
            )

        if concurrent_start:
            async with asyncio.TaskGroup() as group:
                readers = [group.create_task(open_reader(i)) for i in range(clients)]
            calls = [reader.result() for reader in readers]
        else:
            calls = [await open_reader(i) for i in range(clients)]
        print("before reads", usage(cid), flush=True)
        cases = [(name, CASES[name]) for name in sequence]
        expected = {}
        for wave in range(rounds or len(cases)):
            assignments = [
                cases[(wave + i if rounds else wave) % len(cases)]
                for i in range(clients)
            ]
            async with asyncio.TaskGroup() as group:
                tasks = [
                    group.create_task(timed_recall(call, label, fields))
                    for call, (label, fields) in zip(calls, assignments, strict=True)
                ]
            times = {}
            for task, (label, _) in zip(tasks, assignments, strict=True):
                ms, digest = task.result()
                if expected.setdefault(label, digest) != digest:
                    raise AssertionError(f"{label} returned inconsistent results")
                times.setdefault(label, []).append(ms)
            print("wave", wave + 1, "ms", times, usage(cid), flush=True)
        print(
            "ordered content",
            {label: digest[:16] for label, digest in expected.items()},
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
    parser.add_argument("--scale", type=int, choices=[1, 2, 4], default=1)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument(
        "--cases",
        nargs="+",
        choices=list(CASES),
        help="Ordered single-case waves, including repeats",
    )
    mode.add_argument(
        "--mixed-rounds",
        type=int,
        choices=range(4, 33),
        help="Rotate four cases across readers each wave",
    )
    parser.add_argument(
        "--concurrent-start", action="store_true", help="Also overlap catalog startup"
    )
    parser.add_argument(
        "--seed-binary",
        type=Path,
        help="Seed with an earlier compatible binary to exercise a catalog upgrade",
    )
    args = parser.parse_args()
    sequence = MIXED if args.mixed_rounds else args.cases or list(CASES)
    writer = (args.seed_binary or args.binary).resolve(strict=True)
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
            started = time.monotonic()
            asyncio.run(
                asyncio.wait_for(
                    seed(writer, home, cid, password, COUNT * args.scale),
                    180 * args.scale,
                )
            )
            print("seed ms", round(1000 * (time.monotonic() - started)), flush=True)
            docker("stop", cid)
            limit = f"{args.memory_mib}m"
            docker("update", "--memory", limit, "--memory-swap", limit, cid)
            docker("start", cid)
            try:
                asyncio.run(
                    asyncio.wait_for(
                        measure(
                            binary,
                            home,
                            cid,
                            password,
                            args.clients,
                            args.mixed_rounds,
                            args.concurrent_start,
                            sequence,
                        ),
                        40 + 35 * (args.mixed_rounds or len(sequence)),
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
