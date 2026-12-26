"""Reproduce the exposed history/empty assignment without opening a run."""

import csv
import hashlib
import io
import json
import sys
from pathlib import Path

if __name__ == "__main__":
    sys.path.insert(0, str(Path(__file__).resolve().parent))

from pilot import UPSTREAM
from release import HERE, verify
from study import TERRA, isolated_env, schedule, select_tasks


def check_assignment(plan, releases):
    registration = json.loads(
        (
            HERE.parents[3] / "docs/evals/dolphinbench-calibration-2026-12-27.json"
        ).read_bytes()
    )
    if plan["max_responses"] > registration["max_responses"]:
        raise ValueError("Exceeded calibration ceiling")
    if (
        plan["contrast"] != "memory"
        or plan["excluded"]
        or plan["limit"] != 8
        or plan["judge"] != TERRA
        or plan["calibration_sha256"] != registration["assignment_sha256"]
        or plan["server"] != registration["server"]
        or {n: h["freeze_sha256"] for n, h in plan["histories"].items()}
        != registration["freeze_sha256"]
        or plan["schedule"]
        != schedule(select_tasks(releases, "memory", set(), 40), "memory")
        or plan["calibration_sha256"] != hashlib.sha256(manifest(releases)).hexdigest()
    ):
        raise ValueError("Unexpected calibration assignment or protocol")


def manifest(releases):
    keys = select_tasks(releases, "memory", set(), 40)
    tasks = {
        (name, str(t["id"]).zfill(3)): t
        for name, data in releases.items()
        for t in data["tests"]
    }
    output = io.StringIO()
    writer = csv.writer(output, lineterminator="\n")
    writer.writerow(["persona", "task", "first", "second", "layout", "prior_exposure"])
    for row in schedule(keys, "memory"):
        name, key = row["task"]
        sources = [
            set(releases[name]["facts"][fact]["source_session_ids"])
            for fact in tasks[name, key]["load_bearing_facts"]
        ]
        if not sources or not all(sources):
            raise ValueError("Missing source layout")
        if len(sources) == 1:
            layout = "single"
        else:
            layout = "shared" if set.intersection(*sources) else "distributed"
        writer.writerow([name, key, *row["order"], layout, "full_run"])
    return output.getvalue().encode()


if __name__ == "__main__":
    isolated_env()
    sys.stdout.buffer.write(manifest(verify(UPSTREAM)))
