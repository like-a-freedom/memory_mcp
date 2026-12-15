"""Balanced diagnostic on previously unscheduled deterministic tasks."""

import argparse
import json
import os
import shutil
import sys
from pathlib import Path

if __name__ == "__main__":
    sys.path.insert(0, str(Path(__file__).resolve().parent))

from agent_panel import PanelCodex, PreviousPanelCodex, run, select
from codex_backend import LIMIT, ConflictingPreview
from pilot import UPSTREAM
from release import PIN, sha, verify


def schedule(keys, contrast="budget"):
    conditions = ("control", "server", contrast)
    return [
        {"task": key, "order": conditions[i:] + conditions[:i]}
        for i, key in enumerate(keys)
    ]


def prior_tasks(paths):
    excluded = set()
    for path in paths:
        doc = json.loads(path.read_bytes())
        config = doc.get("configuration", doc)
        if config["release"] != PIN["commit"] or not config["tasks"]:
            raise ValueError("Invalid previous schedule")
        excluded.update((name, key) for name, key in config["tasks"])
        excluded.update((name, key) for name, key in config.get("excluded", []))
    return excluded


def compare(out, plan, binaries, cli, auth, releases, stores):
    from harness.runner import save

    out.mkdir(mode=0o700)
    save(out / "schedule.json", plan)
    results = {}
    for row in plan["schedule"]:
        name, key = row["task"]
        for condition in row["order"]:
            results[f"{name}-{key}/{condition}"] = {"status": "pending"}
    report = out / "results.json"
    save(report, results)
    for row in plan["schedule"]:
        name, key = row["task"]
        for condition in row["order"]:
            label = f"{name}-{key}/{condition}"
            folder = out / condition / f"{name}-{key}"
            folder.parent.mkdir(exist_ok=True)
            binary = binaries["server" if condition == "server" else "control"]
            results[label] = {"status": "incomplete"}
            save(report, results)
            try:
                trial = run(
                    folder,
                    binary,
                    cli,
                    auth,
                    releases,
                    stores,
                    keys=[(name, key)],
                    show_budget=condition == "budget",
                    agent=PreviousPanelCodex
                    if "protocol" in row["order"] and condition != "protocol"
                    else PanelCodex,
                )
                results[label] = trial["cases"][f"{name}-{key}"]
            except* ConflictingPreview:
                results[label] = {
                    "status": "incomplete",
                    "reason": "conflicting_preview",
                }
            save(report, results)
            print(label, results[label]["status"], flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--previous", type=Path, action="append", required=True)
    parser.add_argument("--contrast", choices=["budget", "protocol"], default="budget")
    parser.add_argument("--store", action="append", default=[])
    parser.add_argument("--control", type=Path, required=True)
    parser.add_argument("--server", type=Path, required=True)
    parser.add_argument("--output", type=Path)
    parser.add_argument("--confirm-paid-codex", action="store_true")
    args = parser.parse_args()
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
    releases = verify(UPSTREAM)
    excluded = prior_tasks(args.previous)
    keys = select(releases, excluded=excluded)
    binaries = {"control": args.control.resolve(), "server": args.server.resolve()}
    hashes = {k: sha(v) for k, v in binaries.items()}
    if hashes["control"] == hashes["server"]:
        parser.error("Expected two different builds")
    rows = schedule(keys, args.contrast)
    plan = {
        "official": False,
        "release": PIN["commit"],
        "tasks": keys,
        "excluded": sorted(excluded),
        "schedule": rows,
        "binaries": hashes,
        "max_cli_turns": LIMIT * sum(len(row["order"]) for row in rows),
    }
    print(json.dumps(plan), flush=True)
    if not args.confirm_paid_codex:
        return
    stores = {
        name: Path(path).resolve()
        for name, path in (s.split("=", 1) for s in args.store)
    }
    if (
        not args.output
        or args.output.exists()
        or not cli.is_file()
        or not auth.is_file()
        or len(stores) != len(args.store)
        or not all(n in stores for n, _ in keys)
    ):
        parser.error("Expected CLI login, selected stores and fresh output")
    compare(args.output.resolve(), plan, binaries, cli, auth, releases, stores)


if __name__ == "__main__":
    main()
