"""Capture offline, then verify every recorded study path before exporting."""

import argparse
import json
import subprocess
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from action_choice_live import export, read
from read_choice.capture import capture, measurements
from read_choice.panel import controls, scenarios
from release import sha
from replay_evidence import replay_binary

INPUTS = Path(__file__).resolve().parents[5] / "docs/evals/read-choice"


def schedule(*, controls_only=False):
    requests, notes, values = (
        read(INPUTS / (name + ".json")) for name in ("requests", "notes", "values")
    )
    for q, n in zip(requests, notes, strict=True):
        if q["target"] != n["target"]:
            raise ValueError("Different topics")
        key = values[q["target"]]
        layout_source = controls if controls_only else scenarios
        for case in layout_source(q, n, key):
            probe = key["group"] if case["layout"] in TRIPLE else None
            for order in ("forward", "mirror"):
                texts = case["texts"]
                yield {
                    **case,
                    "request": q,
                    "probe": probe,
                    "order": order,
                    "texts": texts if order == "forward" else texts[::-1],
                }


TRIPLE = ("current", "next", "outside")


def _signature(page):
    return (
        tuple(
            (r["content"], r.get("preview_offset", 0), r.get("partial_match", False))
            for r in page["items"]
        ),
        "source_preview" in page.get("limitations", []),
        "cursor" in page,
        page.get("next_source_offset"),
    )


def recount(cases, wires):
    rows = []
    groups = {}
    for case, wire in zip(cases, wires, strict=True):
        rows.extend(measurements(case, wire))
        if case["layout"] in TRIPLE:
            group = groups.setdefault((case["request"]["target"], case["order"]), {})
            page = wire["paths"]["overview"][0]["page"]
            visible = [i["content"] for i in page["items"]]
            key = case["key"]
            old = key["negatives"].get("stale", key["assignment"])
            if (
                len(visible) == 8
                and "source_preview" not in page.get("limitations", [])
                and any(key["link"] in t and old in t for t in visible)
            ):
                group[case["layout"]] = _signature(page)
    for row in rows:
        row["matched"] = None
        if row["layout"] in TRIPLE:
            group = groups[row["target"], row["order"]]
            row["matched"] = int(
                len(group) == 3
                and len(set(group.values())) == 1
                and row["cursor"] == "source"
            )
    return rows


def replay(out):
    manifest = read(out / "manifest.json")
    journal = out / "observations.jsonl"
    cases = list(schedule(controls_only=manifest.get("controls_only", False)))
    if manifest["cases"] != cases or manifest["journal"] != sha(journal):
        raise ValueError("Changed inputs or observations")
    with journal.open() as f:
        rows = recount(manifest["cases"], (json.loads(line) for line in f))
    export(out / "results.csv", rows)
    print("Verified pairs", len(rows) // 2)


def collect(cases, observe, journal, *, workers=6):
    """Keep only one batch in flight. Validate each store before starting another."""

    def checked(case):
        wire = observe(case)
        measurements(case, wire)
        return wire

    with ThreadPoolExecutor(max_workers=workers) as pool:
        for start in range(0, len(cases), workers):
            batch = cases[start : start + workers]
            for wire in pool.map(checked, batch):
                journal.write(json.dumps(wire, ensure_ascii=False) + "\n")
                journal.flush()
            print("Captured", start + len(batch), "of", len(cases), flush=True)


def run(out, binary, *, controls_only=False):
    out.mkdir(mode=0o700, exist_ok=False)
    cases = list(schedule(controls_only=controls_only))
    journal = out / "observations.jsonl"
    with replay_binary(binary) as digest, journal.open("x") as f:
        version = subprocess.check_output(
            [binary, "--version"], env={}, timeout=10, text=True
        )
        if version.strip() != "memory_mcp 3.5.0":
            raise ValueError("Unexpected server version")
        collect(cases, lambda c: capture(binary, c), f)
    with (out / "manifest.json").open("x") as f:
        json.dump(
            {
                "server": digest,
                "cases": cases,
                "journal": sha(journal),
                "controls_only": controls_only,
            },
            f,
            ensure_ascii=False,
        )
    replay(out)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--controls-only", action="store_true")
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--replay", action="store_true")
    mode.add_argument("--binary", type=Path)
    args = parser.parse_args()
    if args.replay:
        replay(args.output)
    else:
        run(
            args.output,
            args.binary.resolve(strict=True),
            controls_only=args.controls_only,
        )
