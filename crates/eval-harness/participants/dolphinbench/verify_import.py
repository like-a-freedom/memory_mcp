"""Offline v1 importer. The archive is data. Only the pinned checkout supplies graders."""

import copy
import hashlib
import json
import math
import os
import re
import stat
import sys
import tempfile
from decimal import Decimal
from pathlib import Path

# Isolated Python (-I) does not add the script's directory to the search path.
if __name__ == "__main__":
    sys.path.insert(0, str(Path(__file__).resolve().parent))

from release import HERE, PIN, sha, verify

UPSTREAM = HERE.parents[3] / "target/dolphin-p0/upstream"
PHASES = {"ingestion": "sessions", "tests": "tests"}


def canonical(value):
    return hashlib.sha256(
        json.dumps(
            value, sort_keys=True, allow_nan=False, separators=(",", ":")
        ).encode()
    ).hexdigest()


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def digest(value):
    require(
        isinstance(value, str) and re.fullmatch("[a-f0-9]{64}", value), "invalid digest"
    )
    return value


def snapshot(source, target, limit, expected):
    """Open once without following final links. Bound the copy even if the input grows."""
    digest(expected)
    with (
        os.fdopen(
            os.open(source, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK), "rb"
        ) as stream,
        target.open("xb") as dest,
    ):
        require(stat.S_ISREG(os.fstat(stream.fileno()).st_mode), "nonregular input")
        while chunk := stream.read(1024 * 1024):
            limit -= len(chunk)
            require(limit >= 0, "oversize input")
            dest.write(chunk)
    require(sha(target) == expected, "input digest mismatch")


def audit_entry(entry, row, phase, run, store, clones, transcript):
    item = row["test_id" if phase == "tests" else "session_id"]
    expected = {
        "phase": phase,
        "persona": row["persona"],
        "id": item,
        "run_id": run,
        "row_sha256": canonical(row),
    }
    require(
        set(entry) == set(expected) | {"usd", "app_log", "clone"}
        and all(entry[k] == v for k, v in expected.items()),
        "wrong interaction",
    )
    actions = [
        {k: call[k] for k in ("tool", "args", "result")} for call in entry["app_log"]
    ]
    require(canonical(actions) == canonical(row["app_calls"]), "app log mismatch")
    require(all(c["tool"] != "retract" for c in transcript), "unexpected retraction")
    visible = [
        (c["tool"], c["args"])
        for c in transcript
        if c["tool"] not in ("remember", "recall")
    ]
    require(
        canonical(visible) == canonical([(a["tool"], a["args"]) for a in actions]),
        "unmatched action",
    )
    clone = entry["clone"]
    if phase == "tests":
        key = digest(clone["id"])
        require(
            key != store
            and key not in clones
            and clone
            == {
                "id": key,
                "base_before": store,
                "base_after": store,
                "grants": ["memory:read"],
            },
            "clone isolation failure",
        )
        require(all(c["tool"] != "remember" for c in transcript), "test memory write")
        clones.add(key)
    else:
        require(clone is None, "unexpected ingestion clone")
    costs = entry["usd"]
    require(
        set(costs) == {"agent", "memory", "background", "retries"}
        and all(
            type(n) in (float, int) and math.isfinite(n) and n >= 0
            for n in costs.values()
        ),
        "invalid charges",
    )
    return sum(Decimal(str(n)) for n in costs.values())


def replay(row, spec, settings):
    from graders.judge_recording import replay_judge
    from graders.mechanical import grade_tool_trace
    from harness.submission import grading_calls

    actions = grading_calls(row, "replay")
    config = copy.deepcopy(spec["grade"]["config"])
    config["raise_on_judge_error"] = True
    messages = [m for check in row["grading"] for m in check.get("messages", [])]
    with replay_judge(messages, settings):
        result = grade_tool_trace(actions, config, test_message=spec["test"])
    require(
        [check["passed"] for check in row["grading"]]
        == [detail["ok"] for detail in result["details"]],
        "replay mismatch",
    )
    require(type(result["passed"]) is bool, "missing verdict")
    return {
        "persona": row["persona"],
        "test_id": row["test_id"],
        "passed": result["passed"],
        "duration_ms": row["duration_ms"],
        "actions_sha256": canonical(actions),
        "grade_sha256": canonical(row["grading"]),
    }


def project(folder, pin, source, releases):
    from harness.runner import ROOT
    from harness.submission import (
        MAX_ZIP_BYTES,
        check_messages,
        load_json,
        read_zip,
        validate,
    )

    require(ROOT.resolve() == UPSTREAM.resolve(), "unexpected upstream")
    receipt = load_json((folder / "receipt.json").read_bytes())
    require(
        set(receipt)
        == {
            "schema_version",
            "kind",
            "run_id",
            "participant_sha256",
            "release_sha256",
            "archive_sha256",
            "ledger_sha256",
            "checkpoints",
        }
        and receipt["schema_version"] == "dolphinbench-controller/v1"
        and receipt["kind"] in ("synthetic", "participant")
        and receipt["release_sha256"] == PIN["manifest_sha256"],
        "unknown receipt or release",
    )
    run = digest(receipt["run_id"])
    digest(receipt["participant_sha256"])
    checkpoints = receipt["checkpoints"]
    require(set(checkpoints) == set(PIN["personas"]), "missing persona")
    stores = {}
    for persona, checkpoint in checkpoints.items():
        store = digest(checkpoint["store_sha256"])
        require(
            checkpoint
            == {
                "store_sha256": store,
                "history_sha256": PIN["personas"][persona]["history_sha256"],
                "status": "drained",
                "shutdown": "clean",
            }
            and store not in stores.values(),
            "invalid checkpoint",
        )
        stores[persona] = store
    snapshot(
        source / "submission.zip",
        folder / "submission.zip",
        MAX_ZIP_BYTES,
        receipt["archive_sha256"],
    )
    snapshot(
        source / "ledger.jsonl",
        folder / "ledger.jsonl",
        2**30,
        receipt["ledger_sha256"],
    )
    ingestion, tests = read_zip(folder / "submission.zip")
    summary = validate(ingestion, tests, releases)
    tasks = []
    clones = set(stores.values())
    counts = dict.fromkeys(stores, 0)
    phases = {}
    with (folder / "ledger.jsonl").open("rb") as ledger:
        for phase, data in [("ingestion", ingestion), ("tests", tests)]:
            cost = Decimal(0)
            for row in data[PHASES[phase]]:
                persona = row["persona"]
                entry = load_json(ledger.readline(16 * 1024 * 1024))
                cost += audit_entry(
                    entry,
                    row,
                    phase,
                    run,
                    stores[persona],
                    clones,
                    check_messages(row["messages"], phase),
                )
                if phase == "tests":
                    spec = releases[persona]["tests"][int(row["test_id"]) - 1]
                    require(
                        [m["content"] for m in row["messages"] if m["role"] == "user"]
                        == [
                            f"[{spec['narrative_anchor_date']}] {spec['test'].strip()}"
                        ],
                        "undated task",
                    )
                    task = replay(row, spec, tests["judge_settings"])
                    counts[persona] += task["passed"]
                    tasks.append(task)
            require(cost == Decimal(str(data["total_cost_usd"])), "phase cost mismatch")
            stats = summary["execution" if phase == "tests" else phase]
            phases[phase] = {
                k: stats[k]
                for k in (
                    "records",
                    "total_duration_ms",
                    "median_duration_ms",
                    "total_cost_usd",
                )
            }
        require(not ledger.read(1), "extra controller evidence")
    require(
        counts == summary["passes_by_persona"]
        and sum(counts.values()) == summary["passes"]
        and len(tasks) == summary["tests"],
        "summary mismatch",
    )
    return {
        "schema_version": "dolphinbench-import/v1",
        "receipt_sha256": pin,
        "validator_sha256": sha(HERE / "verify_import.py"),
        "upstream_commit": PIN["commit"],
        "controller": receipt,
        "phases": phases,
        "passes": summary["passes"],
        "passes_by_persona": counts,
        "rows": tasks,
    }


if __name__ == "__main__":
    source = Path(sys.argv[1])
    pin = sys.argv[2]
    with tempfile.TemporaryDirectory() as tmp:
        folder = Path(tmp)
        snapshot(source / "receipt.json", folder / "receipt.json", 65536, pin)
        releases = verify(UPSTREAM)
        result = project(folder, pin, source, releases)
        result["receipt_text"] = (folder / "receipt.json").read_bytes().decode("utf-8")
        print(json.dumps(result, allow_nan=False))
