"""Read a single local cgroup v2 without connecting to Docker or SurrealDB.

Emit NDJSON, one sample per line. Sizes are bytes. Memory events, faults,
pressure stall times and per-device I/O are cumulative. Absent keys mean
unavailable measurements. An unlimited memory.max is JSON null.
"""

import argparse
import json
import re
import time
from pathlib import Path


def counters(path, fields):
    pairs = (line.split() for line in path.read_text().splitlines())
    return {key: int(value) for key, value in pairs if key in fields}


def snapshot(group):
    limit = (group / "memory.max").read_text().strip()
    row = {
        "unix_ms": time.time_ns() // 1_000_000,
        "current": int((group / "memory.current").read_text()),
        "limit": None if limit == "max" else int(limit),
        **counters(
            group / "memory.stat",
            (
                "anon",
                "file",
                "kernel",
                "inactive_file",
                "pgmajfault",
                "workingset_refault_file",
            ),
        ),
        **counters(group / "memory.events", ("high", "max", "oom", "oom_kill")),
    }
    for metric, file in (("peak", "memory.peak"), ("swap", "memory.swap.current")):
        path = group / file
        if path.exists():
            row[metric] = int(path.read_text())
    path = group / "io.stat"
    if path.exists():
        # A logical volume and its backing device may account for the same read.
        row["io"] = {}
        for line in path.read_text().splitlines():
            device, *fields = line.split()
            row["io"][device] = {
                key: int(value)
                for key, value in (pair.split("=") for pair in fields)
                if key in ("rbytes", "wbytes", "rios", "wios")
            }
    for resource in ("io", "memory"):
        path = group / f"{resource}.pressure"
        if path.exists():
            for line in path.read_text().splitlines():
                kind, *stats = line.split()
                row[f"{resource}_{kind}_us"] = int(
                    dict(p.split("=") for p in stats)["total"]
                )
    return row


def docker_group(cid):
    if not re.fullmatch("[0-9a-f]{64}", cid):
        raise ValueError("use the full Docker ID")
    root = Path("/sys/fs/cgroup")
    systemd = root / "system.slice" / f"docker-{cid}.scope"
    return systemd if systemd.is_dir() else root / "docker" / cid


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    source = parser.add_mutually_exclusive_group(required=True)
    source.add_argument("--cgroup", type=Path)
    source.add_argument("--docker-id", help="full container ID on this Linux host")
    parser.add_argument("--samples", type=int, default=60)
    parser.add_argument("--interval-ms", type=int, default=1000)
    args = parser.parse_args()
    if not 1 <= args.samples <= 86_400 or not 50 <= args.interval_ms <= 60_000:
        parser.error("use 1–86400 samples, 50–60000 ms apart")
    try:
        group = args.cgroup or docker_group(args.docker_id)
        inode = group.stat().st_ino
        for index in range(args.samples):
            if index:
                time.sleep(args.interval_ms / 1000)
            row = snapshot(group)
            if group.stat().st_ino != inode:
                raise ValueError("cgroup replaced")
            print(json.dumps(row, separators=(",", ":")), flush=True)
    except (OSError, KeyError, ValueError):
        parser.exit(
            1,
            "Cannot sample this cgroup v2. Check the ID, permissions and container state.\n",
        )


if __name__ == "__main__":
    main()
