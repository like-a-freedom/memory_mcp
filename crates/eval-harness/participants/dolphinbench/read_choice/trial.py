"""Reconstruct paired paths and score the evidence, including the common read."""

import json

from read_choice.assess import assess
from read_choice.reader import decide
from replay_evidence import check_scope
from second_read import BYTE_LIMIT


def _choice(args):
    if not args:
        return "stop"
    if "cursor" in args:
        return "page"
    return "open" if "ids" in args else "query"


def opening(request, detail, snapshot):
    return {
        "query": request["target"],
        "hints": request["hints"],
        "detail": detail,
        "snapshot": snapshot,
    }


def compare(request, detail, texts, key, wire):
    pages = [r["page"] for r in wire]
    initial = pages[0]
    for r in wire:
        check_scope(r["page"], r["args"], {}, within=initial)
    before = decide(request, [initial])
    follow = before.next_read
    expected = [opening(request, detail, initial["snapshot"])]
    if follow:
        expected.append(follow)
    if expected != [r["args"] for r in wire]:
        raise ValueError("Unexpected requests or number of reads")
    if (
        follow
        and "ids" in follow
        and [i["id"] for i in pages[1]["items"]] != follow["ids"]
    ):
        raise ValueError("Unexpected addressed sources")
    cursor = "none"
    if "cursor" in initial:
        cursor = "text" if initial["next_source_offset"] else "source"
    meta = {
        "cursor": cursor,
        "empty": int(not initial["items"]),
        "offset": int(any(i.get("preview_offset", 0) > 0 for i in initial["items"])),
        "shortened": int(
            cursor == "text" or "source_preview" in initial.get("limitations", [])
        ),
    }
    rows = []
    for arm, path in (("stop", wire[:1]), ("choose", wire)):
        body = [r["page"] for r in path]
        spent = sum(
            len(json.dumps(p, ensure_ascii=False, separators=(",", ":")).encode())
            for p in body
        )
        if spent > BYTE_LIMIT:
            raise ValueError("Exceeded the paired byte budget")
        selection = decide(request, body)
        scores = assess(body, texts, key, selection)
        previous = rows[0] if rows else scores
        rows.append(
            {
                "arm": arm,
                "choice": "stop" if arm == "stop" else _choice(follow),
                **meta,
                "calls": len(body),
                "bytes": spent,
                "us": sum(r["us"] for r in path),
                **scores,
                "lost": int(previous["verified"] and not scores["verified"]),
                "new_unsupported": int(
                    scores["unsupported"]
                    and (not previous["unsupported"] or selection.value != before.value)
                ),
            }
        )
    return rows
