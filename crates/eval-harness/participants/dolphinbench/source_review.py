"""Join private masked readings to public counts after both readers finish."""

import argparse
import csv
import sys
from pathlib import Path

from harness.runner import digest
from harness.submission import load_json

STAGES = {
    "access",
    "delivery",
    "excerpt",
    "app",
    "route",
    "use",
    "supported",
    "unresolved",
}


def _check(packet, reading, recorded_effect):
    if reading["stage"] not in STAGES or not reading["reason"].strip():
        raise ValueError("Invalid stage or missing reason")
    steps = packet["steps"]
    effect = reading["effect"]
    if effect != recorded_effect:
        raise ValueError("Resolve effect cutoff disagreement before export")
    if effect is not None and (
        type(effect) is not int or not 1 <= effect <= len(steps)
    ):
        raise ValueError("Invalid effect position")
    for field in ("sources", "equivalent"):
        codes = reading[field]
        if not isinstance(codes, list) or not set(codes) <= packet["sources"].keys():
            raise ValueError("Unrecognized source reference")
    # A returned span makes a substitute possible. Check its meaning separately.
    before = steps[: effect - 1] if effect is not None else steps
    seen = {span[0] for step in before for span in step.get("spans", [])}
    return len(set(reading["equivalent"]) - seen)


def reconcile(case, packet, a, b):
    """Keep the original labels separate for subsequent adjudication."""
    first = case["first"]
    effect = next(iter(case["effects"]), None)
    boundaries = {point["step"]: point for point in case["boundaries"]}
    row = {
        "persona": case["key"][0],
        "task": case["key"][1],
        "group": case["group"],
        "anchor": "-".join(case.get("anchor", [])),
        "facts": case["facts"],
        "stored": case["stored"],
        "search_scopes": case["probes"] - 1,
        "available": int(case["available"]),
    }
    for label, step in (("first", first), ("effect", effect)):
        row[label] = step
        for field in ("reads", "linked", "full"):
            row[f"{label}_{field}"] = boundaries[step][field] if step else None
    for name, reading in (("a", a), ("b", b)):
        row[f"{name}_unseen"] = _check(packet, reading, effect)
        row[name] = reading["stage"]
        row[f"{name}_effect"] = reading["effect"]
    return row


def compare(cases, packets, a, b):
    if not cases or not (cases.keys() == a.keys() == b.keys() == packets.keys()):
        raise ValueError("Incomplete review inventory")
    rows = []
    for code, case in cases.items():
        if digest(packets[code]) != case["digest"]:
            raise ValueError("Changed review packet")
        rows.append(reconcile(case, packets[code], a[code], b[code]))
    return sorted(rows, key=lambda r: (r["persona"], r["task"]))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    root = parser.parse_args().folder
    inputs = {
        path.stem: load_json(path.read_bytes())
        for path in (root / "packets").glob("*.json")
    }
    key, first, second = (
        load_json((root / f"{name}.json").read_bytes()) for name in ("key", "a", "b")
    )
    results = compare(key, inputs, first, second)
    writer = csv.DictWriter(
        sys.stdout, fieldnames=list(results[0]), lineterminator="\n"
    )
    writer.writeheader()
    writer.writerows(results)
