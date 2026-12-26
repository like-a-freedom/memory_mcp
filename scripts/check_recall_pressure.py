"""Exercise recall through a local binary and a disposable, loopback-only database."""

import argparse
import asyncio
import base64
import hashlib
import http.client
import json
import os
import random
import secrets
import subprocess
import tempfile
import time
from contextlib import AsyncExitStack, asynccontextmanager
from dataclasses import dataclass, field
from datetime import UTC, datetime, timedelta
from pathlib import Path

from measure_memory_catalog import LEGACY_PROTOCOL, encode

# Same multi-platform 4.1.5 digest as tests/common/storage_memory.rs.
IMAGE = "surrealdb/surrealdb@sha256:e6be8b4861a993cf2a6214723540c090716efb95c205e8be10904d56327467dc"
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
INSPECTIONS = {
    "term": {"query": "copper"},
    "rare": {"query": "cobalt"},
    "all": {"query": "station"},
    "hints": {"hints": "copper relay vibration"},
    "mixed": {"query": "copper relay vibration orchard"},
    "wide": {"hints": "station inspection copper relay vibration"},
    "long": {
        "hints": "copper relay vibration station inspection north depot shift cabin"
    },
    "desc": {"query": "station inspection north depot shift cabin"},
    "digit": {"query": "station 44"},
    "bound": {"query": "copper", "hints": "relay vibration"},
    "absent": {"query": "orchard"},
}
LINKED = {**INSPECTIONS, "derived": {"query": "reassessment"}}
VALID_AT = "2026-01-01T00:00:00Z"
INSPECTION_VOCABULARY = """station north east south west site depot harbor mountain creek
valley farm pine hill oak shed bench test climate ambient humidity thermal
temperature airflow sample sensors meters weight offset year notes follow review
issue delivery supply demand author review pending provide hold record route
rotation speed warning repair detail check covered steps blue round yellow orange
dark winter summer next plan visits quota memo duty assignment budget day night
season morning afternoon later cable duration module connector port motor drives
tuning scheduled schedule installation team shift engineer assistant operator system
backup option model service bracket label count card user owner technician vehicle
machine valve window pump circuit result closed table analysis change fix repair
requested keep switch handle line entry night training period purchase invoice screw
insulation resistor"""
INSPECTION_WORDS = INSPECTION_VOCABULARY.split()


def inspection(i):
    # The repeated prefix is intentional. All rows match a strict request.
    titles = (
        "copper relay vibration",
        "copper relay",
        "copper switch",
        "polymer switch",
        "copper coil",
        "silver relay vibration",
        "rotation vibration",
        "shift route",
    )
    title = titles[i % len(titles)] + (" cobalt" if i % 223 == 0 else "")
    date = datetime(2024, 1, 1, tzinfo=UTC) + timedelta(minutes=5 * i)
    content = (
        f"Station inspection {i}. {title}. "
        + " ".join(random.Random(i).choices(INSPECTION_WORDS, k=228))
        + "."
    )
    return {
        "content": content,
        "origin": "user_statement",
        "observed_at": date.isoformat(),
    }


def usage(cid):
    return docker("stats", "--no-stream", "--format", "{{.MemUsage}} {{.BlockIO}}", cid)


def docker(*args, env=None):
    try:
        result = subprocess.run(
            ["docker", *args],
            check=False,
            capture_output=True,
            timeout=35,
            text=True,
            env=env,
        )
    except subprocess.TimeoutExpired:
        raise RuntimeError(f"Docker {args[0]} timed out") from None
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


@dataclass(frozen=True)
class LocalDatabase:
    home: Path
    cid: str
    password: str = field(repr=False)


def seed_catalog(database):
    """Grow lookup tables independently of the search corpus on our disposable DB."""
    address = endpoint(database.cid)
    auth = base64.b64encode(f"root:{database.password}".encode()).decode()
    headers = {
        "Authorization": "Basic " + auth,
        "Accept": "application/json",
        "surreal-ns": "diagnostic",
        "surreal-db": "diagnostic",
    }
    db = http.client.HTTPConnection(address, timeout=30)
    try:
        # Disjoint keys cannot supply evidence. Repeated keys exercise
        # non-unique lookups. Keep each write below the request limit.
        for start in range(0, 65536, 256):
            batch = range(start, start + 256)
            identities = ",".join(
                f"('pad_v1_{i:032x}','episode:pad{i:032x}')" for i in batch
            )
            links = ",".join(
                f"('pad_v1_{i // 2:032x}','pad_v1_{i:032x}')" for i in batch
            )
            withdrawals = ",".join(
                f"('episode:pad{i // 2:032x}','subject{i:032x}','{i:064x}',"
                f"'test',1,d'2025-01-01T00:00:00Z','{i:032x}')"
                for i in batch
            )
            projections = ",".join(
                f"('pad_claim_{i // 2:032x}','pad_{i:032x}')" for i in batch
            )
            db.request(
                "POST",
                "/sql",
                f"""INSERT INTO agent_source_identity (public_id, episode_id)
                        VALUES {identities} RETURN NONE;
                    INSERT INTO agent_source_dependency (source_id, target_source_id)
                        VALUES {links} RETURN NONE;
                    INSERT INTO agent_claim_withdrawal (source_episode_id, subject_key,
                        comparison_key_hash, reason, revision, withdrawn_at, attempt)
                        VALUES {withdrawals} RETURN NONE;
                    INSERT INTO agent_assertion_projection (public_id, claim_id)
                        VALUES {projections} RETURN NONE;""",
                headers,
            )
            response = db.getresponse()
            if (
                response.status != 200
                or [row["status"] for row in json.loads(response.read())] != ["OK"] * 4
            ):
                raise RuntimeError("Catalog seed failed")
    finally:
        db.close()
    print("Added 65,536 unrelated rows to each of four lookup tables", flush=True)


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


async def seed(
    binary,
    database,
    *,
    count,
    inspections,
    with_dependencies,
    withdraw_basis=False,
):
    batch_size = 32 if inspections else 16
    dense = with_dependencies == "dense"
    bases = []
    retired_basis = None
    children = set()
    async with client(
        binary, database.home, endpoint(database.cid), database.password
    ) as call:
        for start in range(0, count, batch_size):
            entries = range(start, start + batch_size)
            if inspections:
                args = {
                    "items": [inspection(j) for j in entries],
                    "idempotency_key": f"lab-telemetry-{start}-228",
                }
                # Retire exactly the last 192 summaries on either layout.
                if (
                    withdraw_basis
                    and bases
                    and (count - start) * len(bases) <= 192 * batch_size
                ):
                    retired_basis = retired_basis or bases[0]
                for pos, ref in enumerate(bases):
                    linked = args["items"][pos if dense else 4 * pos + 1]
                    linked["content"] = "Reassessment. " + linked["content"]
                    if dense and withdraw_basis and pos == 0:
                        # Reserve the first root for the final group.
                        ref = bases[1]
                    linked["based_on"] = [retired_basis or ref]
            else:
                args = {"items": [{"content": fixture(j)} for j in entries]}
            batch = await call("remember", args)
            if [x["status"] for x in batch["results"]] != ["stored"] * batch_size:
                raise RuntimeError("incomplete seed")
            if retired_basis:
                linked_rows = batch["results"] if dense else batch["results"][1::4]
                children.update(child["id"] for child in linked_rows)
            if dense:
                # Reuse the initial roots. Linking to the previous batch
                # instead would eventually exceed the maximum graph depth.
                if not bases:
                    bases = [r["id"] for r in batch["results"]]
            elif with_dependencies:
                bases = [r["id"] for r in batch["results"][::4]]
            if inspections and (start + batch_size) % 1024 == 0:
                print("Stored", start + batch_size, "of", count, flush=True)
        print(f"Seeded {count} synthetic observations", flush=True)
        if not withdraw_basis:
            return frozenset()
        page = await call("recall", {**LINKED["derived"], "valid_at": VALID_AT})
        first = page["items"][0]
        if (
            not retired_basis
            or first["id"] not in children
            or first["attribution"]["based_on"] != [retired_basis]
        ):
            raise AssertionError("Expected a seeded dependency")
        result = await call(
            "retract",
            {"ids": [retired_basis], "reason": "Synthetic inspection retired"},
        )
        [receipt] = result["results"]
        if receipt["id"] != retired_basis or receipt["status"] != "retracted":
            raise AssertionError("Synthetic withdrawal failed")
        print("Retired shared basis of", len(children), "summaries", flush=True)
        return {retired_basis, *children}


async def timed_recall(
    call, label, fields, inspections, *, hidden=frozenset(), phase="load"
):
    if inspections:
        fields = {**fields, "valid_at": VALID_AT}
    start = time.monotonic()
    try:
        page = await call("recall", fields)
    except RuntimeError as error:
        raise RuntimeError(f"{phase} case {label} failed ({error})") from error
    elapsed = round((time.monotonic() - start) * 1000)
    rows = page["items"]
    if hidden and any(
        row["id"] in hidden
        or hidden.intersection(row["attribution"].get("based_on", ()))
        for row in rows + page.get("other_matches", [])
    ):
        raise AssertionError("Evidence from a withdrawn source")
    if label == "absent":
        if rows:
            raise AssertionError("unexpected evidence")
    elif label == "derived":
        if not rows or any(
            not row["content"].startswith("Reassessment.")
            or len(row["attribution"]["based_on"]) != 1
            for row in rows
        ):
            raise AssertionError("lost linked evidence")
    elif inspections:
        if not rows or "Station inspection" not in rows[0]["content"]:
            raise AssertionError(f"{label} lost evidence")
    elif not rows or "41225010" not in rows[0]["content"]:
        raise AssertionError("lost strongest source")
    # Distinct readers have private handles and sample their own clocks.
    # Keep explicit cutoffs, item identity, warnings, previews and order.
    stable = {
        **page,
        "snapshot": bool(page.get("snapshot")),
        "cursor": bool(page.get("cursor")),
    }
    for clock in ("valid_at", "known_at"):
        if clock not in fields:
            stable.pop(clock, None)
    return elapsed, hashlib.sha256(encode(stable)).hexdigest()


async def measure(
    binary,
    database,
    *,
    clients,
    rounds,
    concurrent_start,
    cases,
    inspections,
    reference=None,
    hidden=frozenset(),
):
    # A restart can change the port. Resolve it once for this group of readers.
    address = endpoint(database.cid)
    async with AsyncExitStack() as stack:

        async def open_reader(i):
            directory = database.home / f"client-{i}"
            directory.mkdir()
            return await stack.enter_async_context(
                client(binary, directory, address, database.password)
            )

        if concurrent_start:
            async with asyncio.TaskGroup() as group:
                readers = [group.create_task(open_reader(i)) for i in range(clients)]
            calls = [reader.result() for reader in readers]
        else:
            calls = [await open_reader(i) for i in range(clients)]
        print("before reads", usage(database.cid), flush=True)
        expected = {}
        for wave in range(rounds or len(cases)):
            assignments = [
                cases[(wave + i if rounds else wave) % len(cases)]
                for i in range(clients)
            ]
            async with asyncio.TaskGroup() as group:
                tasks = [
                    group.create_task(
                        timed_recall(
                            call,
                            label,
                            fields,
                            inspections,
                            hidden=hidden,
                            phase=f"wave {wave + 1}",
                        )
                    )
                    for call, (label, fields) in zip(calls, assignments, strict=True)
                ]
            times = {}
            for task, (label, _) in zip(tasks, assignments, strict=True):
                ms, digest = task.result()
                if expected.setdefault(label, digest) != digest:
                    raise AssertionError(f"{label} returned inconsistent results")
                times.setdefault(label, []).append(ms)
            print("wave", wave + 1, "ms", times, usage(database.cid), flush=True)
    print(
        "first pages on this store",
        {label: digest[:16] for label, digest in expected.items()},
    )
    # A new seed changes source IDs and can reverse a tie. Use one reader
    # after the measured clients have closed, on the very same database.
    if reference:
        directory = database.home / "reference"
        directory.mkdir()
        async with client(reference, directory, address, database.password) as call:
            for label, fields in dict(cases).items():
                if label in expected:
                    _, digest = await timed_recall(
                        call,
                        label,
                        fields,
                        inspections,
                        hidden=hidden,
                        phase="reference",
                    )
                    if digest != expected[label]:
                        raise AssertionError(f"{label} differs from the reference")
        print("matched reference on the same store", len(expected))


def compose_limits():
    # Read only fixed resource controls. Never bring a live Compose project,
    # volume, connection string or its .env into the disposable reproduction.
    config = docker(
        "compose",
        "--env-file",
        os.devnull,
        "-f",
        str(Path(__file__).resolve().parents[1] / "compose.yaml"),
        "config",
        "--no-interpolate",
        "--format",
        "json",
    )
    db = json.loads(config)["services"]["surrealdb"]
    if db["image"] != IMAGE:
        raise ValueError("Check the Compose image against the diagnostic pin")
    keys = (
        "SURREAL_COMPILED_UNIT_CACHE_SIZE",
        "SURREAL_SURREALKV_MAX_MEMTABLE_SIZE",
        "SURREAL_KVS_THREADPOOL_SIZE",
        "SURREAL_RUNTIME_WORKER_THREADS",
        "MIMALLOC_PURGE_DELAY",
    )
    limits = []
    for key in keys:
        value = db["environment"][key]
        if not value.isdecimal():
            raise ValueError(f"Expected a fixed numeric default for {key}")
        limits.extend(["--env", f"{key}={value}"])
    return limits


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
    parser.add_argument("--scale", type=int, choices=range(1, 7), default=1)
    parser.add_argument(
        "--large-catalog",
        action="store_true",
        help="Add 65,536 unrelated rows per lookup table before measuring recall",
    )
    parser.add_argument(
        "--inspections",
        action="store_true",
        help="Use 4,096 shorter observations per scale unit with many shared terms",
    )
    parser.add_argument(
        "--with-dependencies",
        nargs="?",
        choices=("sparse", "dense"),
        const="sparse",
        help="Link one in four inspections to the previous batch (default), or all later observations to 32 roots (dense)",
    )
    parser.add_argument(
        "--withdraw-basis",
        action="store_true",
        help="Retire the common source of the newest 192 reassessments before measurement",
    )
    parser.add_argument(
        "--profile",
        choices=["stock", "compose"],
        default="stock",
        help="Use stock engine defaults or the repository's Compose resource controls",
    )
    parser.add_argument(
        "--warm",
        action="store_true",
        help="Seed under the requested memory limit and keep the database running",
    )
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument(
        "--cases",
        nargs="+",
        choices=sorted(CASES.keys() | LINKED.keys()),
        help="Ordered single-case waves, including repeats",
    )
    mode.add_argument(
        "--mixed-rounds",
        type=int,
        choices=range(4, 33),
        help="Rotate cases across readers each wave",
    )
    parser.add_argument(
        "--concurrent-start", action="store_true", help="Also overlap catalog startup"
    )
    parser.add_argument(
        "--seed-binary",
        type=Path,
        help="Seed with an earlier compatible binary to exercise a catalog upgrade",
    )
    parser.add_argument(
        "--reference-binary",
        type=Path,
        help="After load, compare first pages with a compatible reader on the same database",
    )
    args = parser.parse_args()
    if args.with_dependencies and not args.inspections:
        parser.error("--with-dependencies requires --inspections")
    if args.withdraw_basis and not args.with_dependencies:
        parser.error("--withdraw-basis requires --with-dependencies")
    catalog = INSPECTIONS if args.inspections else CASES
    if args.with_dependencies:
        catalog = LINKED
    sequence = args.cases or (
        MIXED if args.mixed_rounds and not args.inspections else list(catalog)
    )
    if not set(sequence) <= catalog.keys():
        parser.error("Use cases from the selected workload: " + ", ".join(catalog))
    limit = f"{args.memory_mib}m"
    seed_limit = limit if args.warm else "2g"
    count = (4096 if args.inspections else COUNT) * args.scale
    writer = (args.seed_binary or args.binary).resolve(strict=True)
    binary = args.binary.resolve(strict=True)
    reference = (
        args.reference_binary.resolve(strict=True) if args.reference_binary else None
    )
    password = secrets.token_hex(24)
    host = docker("context", "inspect", "--format", "{{.Endpoints.docker.Host}}")
    if not host.startswith("unix://") or not os.environ.get(
        "DOCKER_HOST", host
    ).startswith("unix://"):
        raise RuntimeError("Use a local Docker socket")
    with tempfile.TemporaryDirectory(prefix="recall-pressure-") as home:
        config = compose_limits() if args.profile == "compose" else []
        if args.scan_batch_kib:
            config.extend(
                ["--env", f"SURREAL_SCAN_BATCH_BYTES={args.scan_batch_kib}KiB"]
            )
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
            seed_limit,
            "--memory-swap",
            seed_limit,
            "--cpus",
            "2",
            "--env",
            "SURREAL_PASS",
            *config,
            IMAGE,
            "start",
            "--log",
            "warn",
            "--user",
            "root",
            "--bind",
            "0.0.0.0:8000",
            "surrealkv:///tmp/diag",
            env={**os.environ, "SURREAL_PASS": password},
        )
        try:
            print(
                "Local database",
                cid,
                args.profile,
                "seed limit",
                seed_limit,
                flush=True,
            )
            database = LocalDatabase(Path(home), cid, password)
            started = time.monotonic()
            hidden = asyncio.run(
                asyncio.wait_for(
                    seed(
                        writer,
                        database,
                        count=count,
                        inspections=args.inspections,
                        with_dependencies=args.with_dependencies,
                        withdraw_basis=args.withdraw_basis,
                    ),
                    (600 if args.inspections else 180) * args.scale,
                )
            )
            if args.large_catalog:
                seed_catalog(database)
            print("seed ms", round(1000 * (time.monotonic() - started)), flush=True)
            if not args.warm:
                docker("stop", cid)
                docker("update", "--memory", limit, "--memory-swap", limit, cid)
                docker("start", cid)
            asyncio.run(
                asyncio.wait_for(
                    measure(
                        binary,
                        database,
                        clients=args.clients,
                        rounds=args.mixed_rounds,
                        concurrent_start=args.concurrent_start,
                        cases=[(name, catalog[name]) for name in sequence],
                        inspections=args.inspections,
                        reference=reference,
                        hidden=hidden,
                    ),
                    40
                    + 35 * (args.mixed_rounds or len(sequence))
                    + (40 + 35 * len(set(sequence)) if reference else 0),
                )
            )
        finally:
            try:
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
