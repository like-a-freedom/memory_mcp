"""Offline-only reciprocal rank fusion within the server-authorized preview pool."""

from math import isfinite


def compare_ranks(items, scores):
    """Combine stable server order and cosine rank separately in each match tier."""
    if len(scores) != len(items) or not all(isfinite(x) for x in scores):
        raise ValueError("Missing or non-finite score")
    if len({item["id"] for item in items}) != len(items):
        raise ValueError("Duplicate candidate")
    result = []
    for partial in (False, True):
        pool = [
            i
            for i, item in enumerate(items)
            if item.get("partial_match", False) == partial
        ]
        semantic = sorted(pool, key=lambda i: -scores[i])
        dense = {i: rank for rank, i in enumerate(semantic, 1)}
        fused = {
            i: 1 / (60 + rank) + 1 / (60 + dense[i]) for rank, i in enumerate(pool, 1)
        }
        result.extend(items[i]["id"] for i in sorted(pool, key=lambda i: -fused[i]))
    return result


def measure(record):
    """Return one-based first target ranks, leaving absent targets blank."""
    scores = record["scores"]
    strict = record["strict"]
    if type(strict) is not int or not 0 <= strict <= len(scores):
        raise ValueError("Invalid match boundary")
    positions = range(1, len(scores) + 1)
    items = [{"id": i, "partial_match": i > strict} for i in positions]
    fused = compare_ranks(items, scores)
    targets = set(record["targets"])
    if any(type(i) is not int or i not in positions for i in targets):
        raise ValueError("Invalid target position")
    return min(targets, default=None), next(
        (i for i, key in enumerate(fused, 1) if key in targets), None
    )


if __name__ == "__main__":
    import csv
    import json
    import sys

    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow(["panel", "opening", "lexical_rank", "fusion_rank"])
    for opening, line in enumerate(sys.stdin, 1):
        row = json.loads(line)
        writer.writerow([row["panel"], opening, *measure(row)])
