"""Preregister a full history run or a matched comparison. Grade separately."""

import argparse
import asyncio
import hashlib
import json
import os
import shutil
import subprocess
import sys
from collections import Counter
from itertools import zip_longest
from pathlib import Path

if __name__ == "__main__":
    sys.path.insert(0, str(Path(__file__).resolve().parent))

from agent_compare import prior_tasks
from agent_panel import PanelCodex, run
from codex_backend import LIMIT, MODEL, TERRA, ConflictingPreview
from native_codex import NativeCodex, ToolLimit, action_prompt, dynamic_tools
from native_transport import preflight
from pilot import UPSTREAM
from raw_history import inspect_history, open_read_only
from release import HERE, PIN, sha, verify


def agents(limit):
    if type(limit) is not int or limit < 2:
        raise ValueError("Expected space for a tool and a final response")

    class DatedAgent(NativeCodex):
        response_limit = limit
        system_prompt = action_prompt(limit) + (
            " The date with the request is the user's current date. "
            "For missing personal context, search recall with valid_at set to the supplied reference date "
            "as an RFC 3339 instant. Leave known_at unset unless the user limits recording time. "
            "Search one subject at a time with a few distinctive words. Use full detail for long records. "
            "If evidence is incomplete, refine the search or follow a cursor. "
            "Verify the user's conditions and use the available applications to carry out requested work. "
            "Avoid repeating a confirmed action."
        )

    return {
        "flat": PanelCodex,
        "native": NativeCodex,
        "history": DatedAgent,
        "empty": DatedAgent,
        "baseline": DatedAgent,
        "candidate": DatedAgent,
    }


def select_tasks(releases, contrast, excluded, per_persona):
    if contrast == "full" and (excluded or per_persona is not None):
        raise ValueError("A full run forbids exclusions and sampling")

    def rank(pair):
        return hashlib.sha256(":".join((PIN["commit"], *pair)).encode()).digest()

    groups = []
    for name in sorted(releases):
        choices = []
        for t in releases[name]["tests"]:
            pair = (name, str(t["id"]).zfill(3))
            if pair in excluded:
                continue
            if contrast == "binding":
                grade = t["grade"]
                checks = grade["config"]["assertions"]
                if (
                    grade["type"] != "tool_trace"
                    or not checks
                    or any(a["type"] == "field_llm_judge" for a in checks)
                ):
                    continue
            choices.append(pair)
        if len(set(choices)) != len(choices):
            raise ValueError("Duplicate task ID")
        groups.append(sorted(choices, key=rank))
    if contrast == "binding":
        if per_persona is not None:
            raise ValueError("Use the entire remaining deterministic set")
        tasks = sorted([p for group in groups for p in group], key=rank)
    elif contrast == "full":
        tasks = [pair for row in zip_longest(*groups) for pair in row if pair]
    elif contrast in ("memory", "server"):
        if (
            not per_persona
            or per_persona < 1
            or any(len(group) < per_persona for group in groups)
        ):
            raise ValueError("Not enough distinct tasks per persona")
        tasks = [g[i] for i in range(per_persona) for g in groups]
    else:
        raise ValueError("Unknown study contrast")
    if not tasks:
        raise ValueError("No tasks available")
    return tasks


def schedule(keys, contrast):
    if contrast == "full":
        return [{"task": list(key), "order": ["history"]} for key in keys]
    first, second = {
        "binding": ("flat", "native"),
        "memory": ("history", "empty"),
        "server": ("baseline", "candidate"),
    }[contrast]
    counts = {}
    rows = []
    for i, (name, key) in enumerate(keys):
        position = counts.setdefault(name, len(counts)) if contrast != "binding" else i
        counts[name] = position + 1
        rows.append(
            {
                "task": [name, key],
                "order": [second, first] if position % 2 else [first, second],
            }
        )
    return rows


def cells(plan):
    for row in plan["schedule"]:
        name, key = row["task"]
        for condition in row["order"]:
            yield f"{name}-{key}/{condition}", name, key, condition


def code_identity():
    return {p.name: sha(p) for p in HERE.glob("*.py")}


def scheduled_judge(contrast):
    # The historical binding control has deterministic checks only.
    return MODEL if contrast == "binding" else TERRA


def actor_prompts(rows, limit):
    roles = agents(limit)
    return {arm: roles[arm].system_prompt for arm in rows[0]["order"]}


def prepare(
    releases,
    keys,
    excluded,
    contrast,
    max_responses,
    binary,
    cli,
    stores,
    *,
    limit=LIMIT,
    baseline=None,
):
    from harness.runner import digest
    from harness.submission import load_json

    histories = {}
    for name in sorted({n for n, _ in keys}):
        info = inspect_history(stores[name], releases[name]["sessions"])
        receipt = load_json((stores[name] / "freeze.json").read_bytes())
        if (
            receipt.get("release") != PIN["commit"]
            or receipt.get("readback") != info["stored"]
        ):
            raise ValueError("Rebuild and verify all stored observations first")
        histories[name] = {
            "identity": digest(info),
            "freeze_sha256": sha(stores[name] / "freeze.json"),
        }
    rows = schedule(keys, contrast)
    if contrast == "server":
        if baseline is None:
            raise ValueError("Missing server comparison baseline")
        paths = {"baseline": baseline, "candidate": binary}
        hashes = {arm: sha(path) for arm, path in paths.items()}
        if len(set(hashes.values())) != 2:
            raise ValueError("Server comparison needs different executables")
        recall = {}
        for arm, path in paths.items():
            with open_read_only(path, None, None, empty=True) as server:
                (tool,) = dynamic_tools(server.tools)
                recall[arm] = digest(tool)
        identity = {"servers": hashes, "recall": recall}
    else:
        identity = {"server": sha(binary)}
    return {
        "official": False,
        "release": PIN["commit"],
        "release_digest": digest(releases),
        "contrast": contrast,
        "tasks": [list(t) for t in keys],
        "excluded": [list(t) for t in sorted(excluded)],
        "schedule": rows,
        "max_responses": max_responses,
        "limit": limit,
        "prompts": actor_prompts(rows, limit),
        **identity,
        "histories": histories,
        "code": code_identity(),
        "cli": sha(cli),
        "version": subprocess.check_output(
            [cli, "--version"], text=True, timeout=10
        ).strip(),
        "model": MODEL,
        "reasoning_effort": "low",
        "judge": scheduled_judge(contrast),
    }


def charge(attempt, limit=LIMIT):
    if attempt == {"status": "unstarted"}:
        return 0
    if attempt["status"] == "incomplete":
        return limit
    if (
        attempt["status"] != "executed"
        or type(attempt.get("turns")) is not int
        or not 1 <= attempt["turns"] <= limit
    ):
        raise ValueError("Invalid or pending attempt")
    return attempt["turns"]


def show_progress(attempts, limit, cap):
    counts = Counter(a["status"] for a in attempts.values())
    accounted = sum(
        charge(a, limit) for a in attempts.values() if a["status"] != "pending"
    )
    print(
        f"Agent {len(attempts) - counts['pending']}/{len(attempts)} attempted | "
        f"{counts['executed']} executed | {counts['incomplete']} incomplete | "
        f"{counts['pending']} pending | responses + reserves {accounted}/{cap}",
        file=sys.stderr,
        flush=True,
    )


def execute(
    out, plan, binary, cli, auth, releases, stores, *, resume=False, baseline=None
):
    from harness.runner import run_lock, save
    from harness.submission import load_json

    limit = plan.get("limit", LIMIT)
    roles = agents(limit)
    binaries = {"baseline": baseline, "candidate": binary}
    if plan.get("contrast") == "server" and (
        baseline is None or plan["servers"] != {k: sha(v) for k, v in binaries.items()}
    ):
        raise ValueError("Server binary differs from registered comparison")
    labels = [label for label, *_ in cells(plan)]
    if (
        not labels
        or len(set(labels)) != len(labels)
        or plan["max_responses"] < len(labels) * limit
    ):
        raise ValueError("Invalid schedule or insufficient response budget")
    if not resume:
        out.mkdir(mode=0o700)
    elif not out.is_dir():
        raise ValueError("Missing prior run")
    with run_lock(out):
        path = out / "attempts.json"
        if resume:
            if load_json((out / "schedule.json").read_bytes()) != plan:
                raise ValueError("Study configuration changed")
            attempts = load_json(path.read_bytes())
            if any(a["status"] == "unstarted" for a in attempts.values()):
                raise ValueError("Partially executed study already closed")
            if set(attempts) != set(labels) or (out / "grades.json").exists():
                raise ValueError("Unexpected attempt set or already graded")
        else:
            save(out / "schedule.json", plan)
            attempts = {label: {"status": "pending"} for label in labels}
            save(path, attempts)
        show_progress(attempts, limit, plan["max_responses"])
        for label, name, key, condition in cells(plan):
            if attempts[label]["status"] != "pending":
                continue
            folder = out / label
            folder.parent.mkdir(exist_ok=True)
            if folder.exists():
                raise ValueError("Prior work in pending cell")
            attempts[label] = {"status": "incomplete", "reason": "uncertain"}
            save(path, attempts)
            try:
                trial = run(
                    folder,
                    binaries.get(condition, binary),
                    cli,
                    auth,
                    releases,
                    stores,
                    keys=[(name, key)],
                    show_budget=False,
                    agent=roles[condition],
                    empty=condition == "empty",
                    defer_grading=True,
                    record_timing="calibration_sha256" in plan,
                )
                attempts[label] = trial["cases"][f"{name}-{key}"]
            except* ConflictingPreview:
                attempts[label]["reason"] = "conflicting_preview"
            except* ToolLimit:
                attempts[label]["reason"] = "tool_limit"
            save(path, attempts)
            print(
                label,
                attempts[label]["status"],
                attempts[label].get("turns", attempts[label].get("reason")),
                flush=True,
            )
            show_progress(attempts, limit, plan["max_responses"])


def isolated_env():
    cli = Path(shutil.which("codex") or "missing-codex").absolute()
    auth = Path.home() / ".codex/auth.json"
    os.environ.clear()
    os.environ.update(
        PATH="/usr/bin:/bin",
        HOME="/nonexistent",
        DOLPHINBENCH_OPENAI_CONFIG="/dev/null",
        GIT_NO_LAZY_FETCH="1",
        PYTHONDONTWRITEBYTECODE="1",
    )
    return cli, auth


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--previous", type=Path, action="append", default=[])
    parser.add_argument("--exclude", action="append", default=[], metavar="PERSONA-ID")
    parser.add_argument(
        "--contrast", choices=["memory", "binding", "server", "full"], required=True
    )
    parser.add_argument("--per-persona", type=int)
    parser.add_argument(
        "--calibration",
        type=Path,
        help="Require the frozen history/empty assignment CSV",
    )
    parser.add_argument("--stores", type=Path, required=True)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument(
        "--baseline-binary",
        type=Path,
        help="Reference executable for --contrast server",
    )
    parser.add_argument("--turn-limit", type=int, default=LIMIT)
    parser.add_argument("--max-responses", type=int, required=True)
    parser.add_argument("--output", type=Path)
    parser.add_argument("--resume", action="store_true")
    parser.add_argument("--confirm-paid-codex", action="store_true")
    args = parser.parse_args()
    if args.contrast == "binding" and args.turn_limit != LIMIT:
        parser.error("Flat comparison uses the original fixed turn limit")
    if (args.contrast == "server") != (args.baseline_binary is not None):
        parser.error(
            "--contrast server requires --baseline-binary and only this contrast accepts it"
        )
    baseline = (
        args.baseline_binary.resolve(strict=True) if args.baseline_binary else None
    )
    cli, auth = isolated_env()
    releases = verify(UPSTREAM)
    excluded = prior_tasks(args.previous)
    excluded.update(tuple(x.rsplit("-", 1)) for x in args.exclude)
    if not excluded <= {
        (n, str(t["id"]).zfill(3)) for n, d in releases.items() for t in d["tests"]
    }:
        parser.error("Unknown task exclusion")
    keys = select_tasks(releases, args.contrast, excluded, args.per_persona)
    stores = {n: args.stores.resolve() / n for n, _ in keys}
    binary = args.binary.resolve(strict=True)
    plan = prepare(
        releases,
        keys,
        excluded,
        args.contrast,
        args.max_responses,
        binary,
        cli,
        stores,
        limit=args.turn_limit,
        baseline=baseline,
    )
    if args.calibration is not None:
        from calibration import check_assignment

        plan["calibration_sha256"] = sha(args.calibration)
        check_assignment(plan, releases)
    worst_case = len(list(cells(plan))) * plan["limit"]
    if args.max_responses < worst_case:
        parser.error("Insufficient response budget for agent attempts")
    print(
        json.dumps(
            {
                "tasks": keys,
                "model": plan["model"],
                "judge": None if args.contrast == "binding" else plan["judge"],
                "agent_limit": worst_case,
                **(
                    {"calibration_sha256": plan["calibration_sha256"]}
                    if args.calibration
                    else {}
                ),
                "combined_limit": args.max_responses,
            }
        ),
        flush=True,
    )
    if args.confirm_paid_codex:
        if not auth.is_file() or not args.output:
            parser.error("Expected CLI login and output")
        asyncio.run(preflight(cli, auth))
        execute(
            args.output.resolve(),
            plan,
            binary,
            cli,
            auth,
            releases,
            stores,
            resume=args.resume,
            baseline=baseline,
        )


if __name__ == "__main__":
    main()
