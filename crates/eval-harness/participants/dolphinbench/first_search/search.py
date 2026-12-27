"""Capture the public inputs and validate the read-only, one-call views."""

import json
from contextlib import closing
from dataclasses import dataclass
from pathlib import Path
from tempfile import TemporaryDirectory
from time import perf_counter_ns

from checkpoint import Server, accepted
from comparison.evidence import LETTERS, VALID, WINDOW
from replay_evidence import applied_window, check_scope


def _items(history, mirror):
    notes = [(f"2025-02-0{i}", t) for i, t in enumerate(history["messages"], 1)]
    topic = history["topic"]
    notes.extend(
        [
            ("2025-01-31", topic + " before the observation window."),
            ("2025-03-01", topic + " later revision."),
            ("2025-02-07", topic + " withdrawn statement."),
        ]
    )
    if mirror:
        notes.reverse()
    return [
        {"content": t, "origin": "user_statement", "observed_at": d + "T00:00:00Z"}
        for d, t in notes
    ]


def _requests(history, snapshot, mirror, topic_first):
    for index in (1, 0) if mirror else (0, 1):
        plain = history["topic"]
        queries = (plain, plain + " " + history["questions"][index])
        for arm in (0, 1) if topic_first != (index == 1) else (1, 0):
            yield (
                index,
                arm,
                {
                    "hints": queries[arm],
                    "detail": "full",
                    "snapshot": snapshot,
                    "window": WINDOW,
                },
            )


def _call(server, tool, args):
    result = server.call(tool, args)
    if result.get("isError"):
        raise ValueError(f"{tool} refused")
    return result["structuredContent"]


def _ids(receipts, mirror):
    ids = accepted(9, receipts)
    if len(set(ids)) != 9:
        raise ValueError("Missing or repeated source")
    return ids[::-1] if mirror else ids


def capture(binary, history, *, mirror, topic_first):
    with TemporaryDirectory(prefix="first-search-") as root:
        store = Path(root) / "db"
        with closing(Server(binary, store, True, retract=True)) as writer:
            receipts = _call(writer, "remember", {"items": _items(history, mirror)})[
                "results"
            ]
            ids = _ids(receipts, mirror)
            withdrawn = _call(
                writer, "retract", {"ids": [ids[-1]], "reason": "Withdrawn"}
            )["results"]
        with closing(Server(binary, store, False)) as reader:
            ref = _call(
                reader,
                "recall",
                {"ids": ids, "detail": "full", "valid_at": VALID, "window": WINDOW},
            )
            originals = _reference(history, ids, withdrawn, ref)
            searches = []
            for _, _, args in _requests(history, ref["snapshot"], mirror, topic_first):
                start = perf_counter_ns()
                page = _call(reader, "recall", args)
                us = (perf_counter_ns() - start) // 1000
                record = {"args": args, "page": page, "us": us}
                _validate(record, args, ref, originals)
                searches.append(record)
    return {
        "receipts": receipts,
        "withdrawn": withdrawn,
        "reference": ref,
        "searches": searches,
    }


def _compact(value):
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"))


@dataclass(frozen=True)
class View:
    order: str
    slots: tuple[str, ...]
    used: int
    request_bytes: int
    reply_bytes: int
    us: int


def _view(record, labels):
    items = record["page"]["items"]
    order = "".join(labels[item["id"]] for item in items)
    slots = [
        _compact({"id": letter, "date": r["observed_at"][:10], "text": r["content"]})
        for letter, r in zip(order[:3], items[:3], strict=True)
    ]
    used = sum(len(s.encode()) for s in slots)
    slots.extend(["null"] * (3 - len(slots)))
    padded = tuple(s + " " * (256 - len(s.encode())) for s in slots)
    if any(len(s.encode()) != 256 for s in padded):
        raise ValueError("Exceeded record byte limit")
    return View(
        order,
        padded,
        used,
        len(_compact(record["args"]).encode()),
        len(_compact(record["page"]).encode()),
        record["us"],
    )


def _single(page):
    if {"truncated", "selection_limit", "source_preview"}.intersection(
        page.get("limitations", [])
    ):
        raise ValueError("Unexpected search truncation")
    if (
        "cursor" in page
        or "next_source_offset" in page
        or page["start_index"]
        or page["source_offset"]
        or page.get("other_matches")
        or page["window"].get("inferred") is not False
    ):
        raise ValueError("Unexpected page boundary or window")


def _check_references(data, originals):
    if isinstance(data, list):
        for item in data:
            _check_references(item, originals)
    if isinstance(data, dict):
        if "source_id" in data:
            entry = originals.get(data["source_id"])
            if not entry or data.get("quote", "") not in entry["content"]:
                raise ValueError("Reference outside verified source scope")
        for value in data.values():
            _check_references(value, originals)


def _reference(history, ids, withdrawn, ref):
    check_scope(ref, {"window": WINDOW}, {"valid_at": VALID})
    _single(ref)
    if (
        withdrawn != [{"id": ids[-1], "status": "retracted"}]
        or applied_window(ref) != WINDOW
        or [x.get("id") for x in ref["items"][:6]] != ids[:6]
        or ref["items"][6:] != [{"status": "unavailable"}] * 3
    ):
        raise ValueError("Unexpected addressed visibility")
    for row, note in zip(ref["items"][:6], _items(history, False)[:6], strict=True):
        if (row["content"], row["observed_at"]) != (
            note["content"],
            note["observed_at"],
        ):
            raise ValueError("Changed source text or date")
    originals = {r["id"]: r for r in ref["items"][:6]}
    _check_references(ref, originals)
    return originals


def _validate(record, args, ref, originals):
    if type(record["us"]) is not int or record["us"] < 0:
        raise ValueError("Invalid search duration")
    if record["args"] != args:
        raise ValueError("Search arguments changed")
    page = record["page"]
    check_scope(page, args, {}, within=ref)
    _single(page)
    _check_references(page, originals)
    seen = set()
    for row in page["items"]:
        key = row.get("id")
        if (
            key not in originals
            or key in seen
            or row.get("preview_offset", 0)
            or any(
                row.get(k) != originals[key].get(k)
                for k in ("content", "observed_at", "recorded_at", "attribution")
            )
        ):
            raise ValueError("Unexpected search passage")
        seen.add(key)
    return _view(record, dict(zip(originals, LETTERS, strict=True)))


def verify(history, wire, *, mirror, topic_first):
    ids = _ids(wire["receipts"], mirror)
    ref = wire["reference"]
    originals = _reference(history, ids, wire["withdrawn"], ref)
    views = {}
    for (q, arm, args), record in zip(
        _requests(history, ref["snapshot"], mirror, topic_first),
        wire["searches"],
        strict=True,
    ):
        views[q, arm] = _validate(record, args, ref, originals)
    return [(views[q, 0], views[q, 1]) for q in (0, 1)]
