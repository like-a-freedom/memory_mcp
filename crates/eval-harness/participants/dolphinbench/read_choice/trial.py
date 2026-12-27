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


def _check_cursor(first, second):
    offset = first["next_source_offset"]
    items = first["items"]
    more = second["items"]
    if (
        not items
        or not more
        or second["source_offset"] != offset
        or second["start_index"] != len(items) - int(offset > 0)
    ):
        raise ValueError("Invalid continuation position")
    seen = {i["id"] for i in items}
    if offset and (
        items[-1]["id"] != more[0]["id"] or len(items[-1]["content"]) != offset
    ):
        raise ValueError("Invalid text continuation")
    if seen.intersection(i["id"] for i in more[int(offset > 0) :]):
        raise ValueError("Repeated continuation source")


def _validate(request, detail, texts, wire):
    pages = [r["page"] for r in wire]
    initial = pages[0]
    for r in wire:
        check_scope(r["page"], r["args"], {}, within=initial)
        p = r["page"]
        if ("cursor" in p) != ("next_source_offset" in p):
            raise ValueError("Missing or orphaned continuation offset")
        level = r["args"].get("detail", detail)
        if level == "overview" and (p["source_offset"] or p.get("next_source_offset")):
            raise ValueError("Invalid overview text offset")
        if "cursor" not in r["args"] and (p["start_index"] or p["source_offset"]):
            raise ValueError("Unexpected initial read position")
        if len({i["id"] for i in p["items"]}) != len(p["items"]) or p.get(
            "other_matches"
        ):
            raise ValueError("Unexpected evidence set")
        if type(r["us"]) is not int or r["us"] < 0:
            raise ValueError("Invalid elapsed time")
    before = decide(request, [initial])
    follow = before.next_read
    expected = [opening(request, detail, initial["snapshot"])]
    if follow:
        expected.append(follow)
    if expected != [r["args"] for r in wire]:
        raise ValueError("Unexpected requests or number of reads")
    if follow and "cursor" in follow:
        _check_cursor(initial, pages[1])
    if (
        follow
        and "ids" in follow
        and (
            [(i["id"], i["content"]) for i in pages[1]["items"]]
            != [(k, texts[k]) for k in follow["ids"]]
            or pages[1]["source_offset"]
            or pages[1]["start_index"]
            or "cursor" in pages[1]
        )
    ):
        raise ValueError("Unexpected addressed sources")
    return before


def _metadata(initial):
    cursor = "none"
    if "cursor" in initial:
        cursor = "text" if initial["next_source_offset"] else "source"
    return {
        "cursor": cursor,
        "empty": int(not initial["items"]),
        "offset": int(any(i.get("preview_offset", 0) > 0 for i in initial["items"])),
        "shortened": int(
            cursor == "text" or "source_preview" in initial.get("limitations", [])
        ),
    }


def compare(request, detail, texts, key, wire):
    before = _validate(request, detail, texts, wire)
    follow = before.next_read
    meta = _metadata(wire[0]["page"])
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
