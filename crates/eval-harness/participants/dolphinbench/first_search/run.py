"""Collect isolated first searches, then reconstruct the paired report offline."""

import argparse
import json
import subprocess
from collections import Counter
from pathlib import Path

from action_choice_live import export
from first_search.score import compare, decision, group, validate
from first_search.search import capture, verify
from release import HERE, sha
from replay_evidence import replay_binary


def _order(i, mirror):
    return {"mirror": mirror, "topic_first": (i + int(mirror)) % 2 == 0}


def tables(panel, keys, records):
    if len(records) != len(panel) * 2:
        raise ValueError("Missing or unexpected search sessions")
    rows, pairs, groups = [], [], []
    for i, (history, key) in enumerate(zip(panel, keys, strict=True)):
        validate(history, key)
        cases = []
        for mirror in (False, True):
            order = _order(i, mirror)
            views = verify(history, records[2 * i + int(mirror)], **order)
            for q, (topic, question) in enumerate(views):
                meta = {
                    "history": i,
                    "block": 1 + i // 8,
                    "kind": key["kind"],
                    "mirror": mirror,
                    "question": q,
                }
                for arm, view in (("topic", topic), ("question", question)):
                    rows.append(
                        {
                            **meta,
                            "arm": arm,
                            "first": (arm == "topic")
                            == (order["topic_first"] != (q == 1)),
                            "order": view.order,
                            "used": view.used,
                            "request_bytes": view.request_bytes,
                            "reply_bytes": view.reply_bytes,
                            "us": view.us,
                        }
                    )
                cases.extend(
                    {**meta, **r} for r in compare(key, topic.order, question.order)
                )
        pairs.extend(cases)
        groups.extend(
            group([r for r in cases if r["depth"] == depth])
            for depth in ("visible", "full")
        )
    return rows, pairs, groups


INPUTS = HERE.parents[3] / "docs/evals/first-search"


def _inputs():
    files = [
        INPUTS / "histories.json",
        INPUTS / "key.json",
        HERE / "checkpoint.py",
        HERE / "replay_evidence.py",
        HERE / "comparison/evidence.py",
        HERE / "release.py",
        HERE / "action_choice_live.py",
    ]
    files.extend(
        f
        for f in (HERE / "first_search").glob("*.py")
        if not f.name.startswith("test_")
    )
    return {str(f.relative_to(HERE.parents[3])): sha(f) for f in files}


def _read(path):
    return json.loads(path.read_bytes())


def _save(path, record):
    data = (
        json.dumps(record, ensure_ascii=False, indent=2, sort_keys=True) + "\n"
    ).encode()
    if path.exists():
        if path.read_bytes() != data:
            raise ValueError("Offline replay drift")
        return
    with path.open("xb") as f:
        f.write(data)


def _collect(binary, evidence, panel):
    evidence.parent.mkdir(mode=0o700)
    with replay_binary(binary) as server, evidence.open("xb") as journal:
        version = subprocess.check_output(
            [binary, "--version"], env={}, timeout=10, text=True
        )
        if version.strip() != "memory_mcp 3.5.0":
            raise ValueError("Unexpected server version")
        for i, history in enumerate(panel):
            for mirror in (False, True):
                order = _order(i, mirror)
                wire = capture(binary, history, **order)
                verify(history, wire, **order)
                journal.write(json.dumps(wire, ensure_ascii=False).encode() + b"\n")
                journal.flush()
            print("Checked histories", i + 1, flush=True)
    return server


def run(output, binary=None):
    inputs = _inputs()
    panel = _read(INPUTS / "histories.json")
    keys = _read(INPUTS / "key.json")
    if len(panel) != 16 or len({h["topic"] for h in panel}) != 16:
        raise ValueError("Expected 16 independent histories")
    for h, k in zip(panel, keys, strict=True):
        validate(h, k)
    for block in (keys[:8], keys[8:]):
        if Counter(k["kind"] for k in block) != {
            "link": 2,
            "current": 2,
            "update": 2,
            "absent": 2,
        }:
            raise ValueError("Unbalanced panel")
    manifest = output / "manifest.json"
    evidence = output / "evidence.jsonl"
    if binary is not None:
        server = _collect(binary, evidence, panel)
        _save(manifest, {"inputs": inputs, "server": server, "evidence": sha(evidence)})
    frozen = _read(manifest)
    if (
        inputs != _inputs()
        or inputs != frozen.get("inputs")
        or sha(evidence) != frozen.get("evidence")
    ):
        raise ValueError("Frozen experiment drift")
    with evidence.open("rb") as journal:
        rows, pairs, groups = tables(
            panel, keys, [json.loads(line) for line in journal]
        )
    export(output / "searches.csv", rows)
    export(output / "pairs.csv", pairs)
    export(output / "histories.csv", groups)
    result = decision(groups, rows)
    _save(output / "decision.json", result)
    print(json.dumps(result))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--output", type=Path, required=True)
    modes = parser.add_mutually_exclusive_group(required=True)
    modes.add_argument("--collect", type=Path, metavar="BINARY")
    modes.add_argument("--replay", action="store_true")
    args = parser.parse_args()
    run(args.output, args.collect.resolve(strict=True) if args.collect else None)
