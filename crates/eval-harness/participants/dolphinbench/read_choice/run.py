"""Capture offline, then verify every recorded study path before exporting."""

import argparse
import json
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from action_choice_live import export, read
from read_choice.capture import capture, measurements
from read_choice.panel import scenarios
from release import sha
from replay_evidence import replay_binary

INPUTS = Path(__file__).resolve().parents[5] / "docs/evals/read-choice"


def schedule():
    requests, notes, values = (
        read(INPUTS / (name + ".json")) for name in ("requests", "notes", "values")
    )
    for q, n in zip(requests, notes, strict=True):
        if q["target"] != n["target"]:
            raise ValueError("Different topics")
        key = values[q["target"]]
        for case in scenarios(q, n, key):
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
            group[case["layout"]] = _signature(wire["paths"]["overview"][0]["page"])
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
    if manifest["cases"] != list(schedule()) or manifest["journal"] != sha(journal):
        raise ValueError("Changed inputs or observations")
    with journal.open() as f:
        rows = recount(manifest["cases"], (json.loads(line) for line in f))
    export(out / "results.csv", rows)
    print("Verified pairs", len(rows) // 2)


def run(out, binary):
    out.mkdir(mode=0o700, exist_ok=False)
    cases = list(schedule())
    journal = out / "observations.jsonl"
    with (
        replay_binary(binary) as digest,
        journal.open("x") as f,
        ThreadPoolExecutor(max_workers=6) as pool,
    ):
        for i, wire in enumerate(pool.map(lambda c: capture(binary, c), cases), 1):
            f.write(json.dumps(wire, ensure_ascii=False) + "\n")
            f.flush()
            if i % 10 == 0:
                print("Captured", i, "of", len(cases), flush=True)
    with (out / "manifest.json").open("x") as f:
        json.dump(
            {"server": digest, "cases": cases, "journal": sha(journal)},
            f,
            ensure_ascii=False,
        )
    replay(out)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--output", type=Path, required=True)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--replay", action="store_true")
    mode.add_argument("--binary", type=Path)
    args = parser.parse_args()
    if args.replay:
        replay(args.output)
    else:
        run(args.output, args.binary.resolve(strict=True))
