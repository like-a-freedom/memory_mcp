"""Replay a diagnostic probe panel against one private raw-history checkpoint."""

import argparse
import csv
import json
import os
import sys
from datetime import datetime
from pathlib import Path

if __name__ == "__main__":
    sys.path.insert(0, str(Path(__file__).resolve().parent))

from checkpoint import clone
from pilot import UPSTREAM
from release import PIN, sha, verify


def anchor(persona):
    dates = {case["narrative_anchor_date"] for case in persona["tests"]}
    if len(dates) != 1:
        raise ValueError("Panel requires a single narrative anchor per persona")
    when = f"{dates.pop()}T00:00:00Z"
    end = datetime.fromisoformat(when)
    if any(
        datetime.fromisoformat(row["narrative_date"]) > end
        for row in persona["sessions"]
    ):
        raise ValueError("History extends beyond the evaluation clock")
    return when


def probe(server, mapping, query, when):
    args = {"query": query, "valid_at": when}
    seen = set()
    sources = {}
    for _ in range(200):
        reply = server.call("recall", args)
        if reply.get("isError"):
            raise ValueError("Recall failed")
        page = reply["structuredContent"]
        if datetime.fromisoformat(page["valid_at"]) != datetime.fromisoformat(when):
            raise ValueError("Unexpected recall clock")
        for item in page["items"]:
            sources[mapping[item["id"]]] = None
            if len(sources) == 5:
                return list(sources)
        cursor = page.get("cursor")
        if not cursor:
            return list(sources)
        if cursor in seen:
            raise ValueError("Repeated cursor")
        seen.add(cursor)
        args = {"cursor": cursor}
    raise ValueError("Incomplete recall traversal")


def replay(binary, store, panel, name):
    persona = verify(UPSTREAM)[name]
    when = anchor(persona)
    mapping = json.loads((store / "mapping.json").read_bytes())
    frozen = json.loads((store / "freeze.json").read_bytes())
    sessions = {row["id"] for row in persona["sessions"]}
    if (
        len(set(mapping.values())) != len(mapping)
        or len(mapping) != frozen["stored"]
        or not set(mapping.values()) <= sessions
    ):
        raise ValueError("Invalid source map")
    results = {}
    with (
        panel.open(newline="") as stream,
        clone(binary, store / "store/db", frozen["files"]) as (server, _),
    ):
        for row in csv.DictReader(stream):
            key = row["case"]
            if not key.startswith(name + "-"):
                continue
            targets = set(
                persona["facts"][int(key.split("-")[1])]["source_session_ids"]
            )
            if not targets or not targets <= set(mapping.values()) or key in results:
                raise ValueError("Missing target or duplicate case")
            hits = probe(server, mapping, row["query"], when)
            results[key] = {
                "empty": not hits,
                "rank": next(
                    (i for i, sid in enumerate(hits, 1) if sid in targets), None
                ),
            }
    if not results:
        raise ValueError("No matching cases")
    return {
        "official": False,
        "release": PIN["commit"],
        "valid_at": when,
        "binary": sha(binary),
        "panel": sha(panel),
        "cases": results,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--store", type=Path, required=True)
    parser.add_argument("--panel", type=Path, required=True)
    parser.add_argument("--persona", choices=PIN["personas"], required=True)
    args = parser.parse_args()
    os.environ.clear()
    os.environ.update(
        PATH="/usr/bin:/bin",
        HOME="/nonexistent",
        DOLPHINBENCH_OPENAI_CONFIG="/dev/null",
        GIT_NO_LAZY_FETCH="1",
    )
    print(
        json.dumps(
            replay(
                args.binary.resolve(), args.store.resolve(), args.panel, args.persona
            )
        )
    )
