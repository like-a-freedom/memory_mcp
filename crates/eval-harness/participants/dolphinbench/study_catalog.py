r"""Discover simulator tools in fresh workspaces without running an actor or grader.

Public seam: ``await audit_catalog(tasks, discover, historical=None)``.
Tasks contain only (persona, three-character task ID, required tool names).
The async discovery boundary returns CatalogObservation from a fresh workspace.
An offered name establishes availability only, never action feasibility.

Run from the repository root with the pinned Python environment::

    target/dolphin-p0/venv/bin/python \
      crates/eval-harness/participants/dolphinbench/study_catalog.py \
      --release target/dolphin-p0/upstream \
      --historical docs/evals/dolphinbench-2026-12-25/catalog.csv \
      --archive target/dolphin-20261225/full \
      --output target/dolphin-p0/catalog-audit

The output directory must be new. catalog.csv has the historical five-column
schema; mismatches.csv reports differences separately; summary.json records
the release and historical file digests, counts and zero application calls.
Only tool names/counts and task keys leave disposable workspaces. Required
names come from action-scoped assertions, never expected arguments or answer text.
Discovery uses the released Runner's _apps setup and MCP initialize/tools/list
only, one fresh temporary workspace and subprocess per assignment. Every
catalog must be complete, leave state bytes unchanged and keep the call log
empty. The 30-second per-task deadline includes subprocess shutdown. Four
isolated workers run concurrently. No model, memory server or grader is run.
Compare ordered app definitions with the full run. Exit 1 signals differences
from the historical record. Exit 2 signals an incomplete audit.
"""

import argparse
import asyncio
import csv
import json
import os
import sys
import tempfile
from dataclasses import dataclass
from pathlib import Path


@dataclass(frozen=True)
class CatalogObservation:
    names: tuple[str, ...]
    next_cursor: str | None
    state_before: str
    state_after: str
    call_log_bytes: int
    definitions_match: bool


@dataclass(frozen=True)
class CatalogAudit:
    rows: list[dict]
    mismatches: list[dict]


def matches_archive(fresh, native):
    """Compare the app portion of a full-run native catalog, including order."""
    from harness.runner import digest

    from native_codex import dynamic_tools

    apps = [t for t in native if t["name"] != "recall"]
    return len(apps) + 1 == len(native) and digest(dynamic_tools(fresh)) == digest(apps)


def required_tools(spec):
    """Only checks bound to an action require that tool to be called."""
    return {
        clause["tool"]
        for clause in spec["grade"]["config"]["assertions"]
        if clause.get("action_id")
    }


async def audit_catalog(tasks, discover, historical=None):
    """Retain all assignments and report historical differences separately."""
    tasks = list(tasks)
    if len({(persona, task) for persona, task, _ in tasks}) != len(tasks):
        raise ValueError("Duplicate scheduled assignment")
    slots = asyncio.Semaphore(4)

    async def inspect(persona, task):
        async with slots:
            return await discover(persona, task)

    async with asyncio.TaskGroup() as group:
        jobs = [group.create_task(inspect(p, t)) for p, t, _ in tasks]
    rows = []
    differences = []
    for (persona, task, required), job in zip(tasks, jobs, strict=True):
        observed = job.result()
        if observed.next_cursor:
            raise ValueError(f"Incomplete discovery: {persona}/{task}")
        if observed.state_before != observed.state_after:
            raise ValueError(f"App state changed: {persona}/{task}")
        if observed.call_log_bytes != 0:
            raise ValueError(f"App call log is not empty: {persona}/{task}")
        offered = set(observed.names)
        if len(offered) != len(observed.names):
            raise ValueError(f"Duplicate tool names: {persona}/{task}")
        needed = set(required)
        if observed.definitions_match is not True:
            differences.append(
                {
                    "persona": persona,
                    "task": task,
                    "field": "definitions",
                    "historical": "recorded",
                    "observed": "different",
                }
            )
        rows.append(
            {
                "persona": persona,
                "task": task,
                "offered": len(offered),
                "needed": len(needed),
                "missing": " ".join(sorted(needed - offered)),
            }
        )
    return CatalogAudit(rows, differences + _compare(rows, historical))


def _compare(rows, historical):
    if historical is None:
        return []
    historical = list(historical)
    old = {(r["persona"], r["task"]): r for r in historical}
    if len(old) != len(historical):
        raise ValueError("Duplicate historical assignment")
    current = {(r["persona"], r["task"]): r for r in rows}
    mismatches = []

    for key in sorted(old.keys() | current.keys()):
        if key not in old or key not in current:
            before, after = (
                ("present", "absent") if key in old else ("absent", "present")
            )
            differences = [("assignment", before, after)]
        else:
            differences = [
                (field, str(old[key][field]), str(current[key][field]))
                for field in ("offered", "needed", "missing")
                if str(old[key][field]) != str(current[key][field])
            ]
        for field, before, after in differences:
            mismatches.append(
                {
                    "persona": key[0],
                    "task": key[1],
                    "field": field,
                    "historical": before,
                    "observed": after,
                }
            )
    return mismatches


async def _run(args):
    from release import PIN, sha, verify

    root = args.release.resolve()
    release = verify(root)
    # _apps reads runtime configuration only. Avoid repeatedly fingerprinting
    # histories, answer material and all 600 mock states in Runner.__init__.
    apps_release = {
        persona: {"runtime": data.get("runtime")} for persona, data in release.items()
    }
    from harness.runner import Runner
    from harness.submission import load_json
    from mcp import ClientSession, StdioServerParameters
    from mcp.client.stdio import stdio_client

    tasks = []
    specs = {}
    for persona, data in sorted(release.items()):
        for spec in data["tests"]:
            task = str(spec["id"]).zfill(3)
            tasks.append((persona, task, required_tools(spec)))
            specs[persona, task] = spec
    with args.historical.open(newline="") as history:
        historical = list(csv.DictReader(history))
    historical_digest = sha(args.historical)
    audit_digest = sha(Path(__file__))
    args.output.mkdir(parents=True, exist_ok=False)

    async def discover(persona, task):
        async with asyncio.timeout(30):
            with tempfile.TemporaryDirectory(prefix="dolphin-clean-catalog-") as temp:
                runner = Runner(
                    apps_release,
                    Path(temp),
                    None,
                    identity={"offline_catalog": PIN["commit"]},
                    release_root=root,
                )
                apps = runner._apps("tests", persona, task, specs[persona, task])
                state = Path(apps["env"]["DOLPHINBENCH_STATE_PATH"])
                log = Path(apps["env"]["DOLPHINBENCH_LOG_PATH"])
                before = sha(state)
                parameters = StdioServerParameters(
                    command=apps["command"],
                    args=apps["args"],
                    env=apps["env"],
                    cwd=temp,
                )
                # Opening the local null device does not perform blocking app I/O.
                with open(os.devnull, "w") as errors:  # noqa: ASYNC230
                    async with (
                        stdio_client(parameters, errlog=errors) as (read, write),
                        ClientSession(read, write) as session,
                    ):
                        await session.initialize()
                        listed = await session.list_tools()
                journal = (
                    args.archive
                    / f"{persona}-{task}"
                    / "history"
                    / "private"
                    / persona
                    / task
                    / "native.json"
                )
                native = load_json(journal.read_bytes())["settings"]["tools"]
                fresh = [
                    tool.model_dump(mode="json", exclude_none=True, by_alias=True)
                    for tool in listed.tools
                ]
                matches = matches_archive(fresh, native)
                return CatalogObservation(
                    tuple(t.name for t in listed.tools),
                    listed.nextCursor,
                    before,
                    sha(state),
                    log.stat().st_size,
                    matches,
                )

    audit = await audit_catalog(sorted(tasks), discover, historical)
    rows, mismatches = audit.rows, audit.mismatches
    if sha(args.historical) != historical_digest or sha(Path(__file__)) != audit_digest:
        raise ValueError("Catalog audit inputs changed")
    for name, fields, values in (
        ("catalog.csv", ("persona", "task", "offered", "needed", "missing"), rows),
        (
            "mismatches.csv",
            ("persona", "task", "field", "historical", "observed"),
            mismatches,
        ),
    ):
        with (args.output / name).open("x", newline="") as stream:
            writer = csv.DictWriter(stream, fieldnames=fields)
            writer.writeheader()
            writer.writerows(values)
    summary = {
        "release": PIN["commit"],
        "manifest_sha256": PIN["manifest_sha256"],
        "historical_sha256": historical_digest,
        "tasks": len(rows),
        "compared_definitions": len(rows),
        "missing_tasks": sum(bool(r["missing"]) for r in rows),
        "historical_mismatches": len(mismatches),
        "app_calls": 0,
        "model_calls": 0,
        "audit_sha256": audit_digest,
    }
    (args.output / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
    print(json.dumps(summary, sort_keys=True))
    return int(bool(mismatches))


def _main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--release", type=Path, required=True)
    parser.add_argument("--historical", type=Path, required=True)
    parser.add_argument("--archive", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    try:
        return asyncio.run(_run(args))
    except Exception:  # noqa: BLE001 -- never expose upstream app payloads in errors
        # Upstream exceptions may contain private app state; do not print them.
        print(
            "Clean catalog audit failed; no complete report was produced.",
            file=sys.stderr,
        )
        return 2


if __name__ == "__main__":
    raise SystemExit(_main())
