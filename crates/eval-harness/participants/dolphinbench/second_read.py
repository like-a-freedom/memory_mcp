"""Compare evidence visible after at most two recall calls, without an actor."""

import json
from collections import defaultdict
from time import monotonic

from replay_evidence import check_scope, verified_fragments

BYTE_LIMIT = 16384


def _read(server, args, first=None):
    start = monotonic()
    result = server.call("recall", args)
    elapsed = (monotonic() - start) * 1000
    if result.get("isError"):
        raise ValueError("Recall refused in a two-read comparison")
    page = result["structuredContent"]
    check_scope(page, args, {}, within=first["page"] if first else None)
    size = len(json.dumps(page, ensure_ascii=False, separators=(",", ":")).encode())
    if size + (first["bytes"] if first else 0) > BYTE_LIMIT:
        raise ValueError("Exceeded the common byte budget")
    return {"args": args, "page": page, "bytes": size, "ms": elapsed}


def compare(server, anchor, terms, *, reverse=False, rotation=0):
    """Run fixed searches without receiving a source mapping or annotations."""
    initial, next_need = ("qualifier", "base") if reverse else ("base", "qualifier")
    opening = {"query": f"{anchor} {terms[initial]}", "detail": "brief"}
    first = _read(server, opening)
    scope = {"snapshot": first["page"]["snapshot"], "detail": "brief"}
    paths = {"stop": [first], "cursor": [first]}
    searches = [
        ("hints", {**scope, "query": anchor, "hints": terms[next_need]}),
        ("strict", {**scope, "query": f"{anchor} {terms[next_need]}"}),
        ("whole", {**scope, "query": f"{anchor} {terms['whole']}"}),
    ]
    if "cursor" in first["page"]:
        searches.append(("cursor", {"cursor": first["page"]["cursor"]}))
    shift = rotation % len(searches)
    for arm, args in searches[shift:] + searches[:shift]:
        paths[arm] = [first, _read(server, args, first)]
    return paths


def score(pages, mapping, texts, notes):
    """Score only the annotated passage, in its own source."""
    seen = dict.fromkeys(("base", "qualifier", "wrong", "obsolete"), 0)
    visible = defaultdict(set)
    for page in pages:
        for key, start, end, _ in verified_fragments(page, mapping, texts):
            visible[key].update(range(start, end))
    for key, offsets in visible.items():
        if key in {"wrong", "namesake", "obsolete"}:
            seen["obsolete" if key == "obsolete" else "wrong"] = 1
            continue
        roles = ("base", "qualifier") if key == "joint" else (key,)
        for role in roles:
            start = texts[key].index(notes[role])
            if offsets.issuperset(range(start, start + len(notes[role]))):
                seen["qualifier" if role == "substitute" else role] = 1
    return seen
