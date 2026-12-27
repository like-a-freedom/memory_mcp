"""Two fixed searches over the same read-only MCP snapshot. No scoring inputs."""

import json
from contextlib import closing
from dataclasses import dataclass
from pathlib import Path
from tempfile import TemporaryDirectory
from time import perf_counter_ns

from checkpoint import Server, accepted
from lexical_control import lexical_search
from replay_evidence import applied_window, check_scope

ARMS = ("ranked", "overlap")
LETTERS = "ABCDEF"
VALID = "2025-02-28T00:00:00Z"
WINDOW = {
    "axis": "observation",
    "from": "2025-02-01T00:00:00Z",
    "before": "2025-04-01T00:00:00Z",
}


def _items(history):
    topic = history["topic"]
    rows = [(f"2025-02-0{i}", text) for i, text in enumerate(history["messages"], 1)]
    rows.extend(
        [
            ("2025-01-31", f"{topic} old entry is M01."),
            ("2025-03-01", f"{topic} later entry is M02."),
            ("2025-02-07", f"{topic} draft entry is M03."),
        ]
    )
    return [
        {"content": text, "observed_at": day + "T00:00:00Z", "origin": "user_statement"}
        for day, text in rows
    ]


@dataclass(frozen=True)
class Page:
    text: str
    visible: str
    record_bytes: int
    calls: int
    response_bytes: int
    search_us: int


def _json(obj):
    return json.dumps(obj, ensure_ascii=False, separators=(",", ":"))


def _page(history, records, wire):
    chosen = records[:3]
    slots = [_json(r) for r in chosen]
    if any(len(s.encode()) > 256 for s in slots):
        raise ValueError("Exceeded record byte budget")
    used = sum(len(s.encode()) for s in slots)
    slots.extend(["null"] * (3 - len(slots)))
    fields = _json({"topic": history["topic"], "request": history["request"]})
    padded = [s + " " * (256 - len(s.encode())) for s in slots]
    text = fields[:-1] + ',"records":[' + ",".join(padded) + "]}"
    return Page(
        text,
        "".join(r["id"] for r in chosen),
        used,
        len(wire["pages"]),
        len(_json(wire["pages"]).encode()),
        wire["search_us"],
    )


class _Search:
    def __init__(self, reader):
        self.reader = reader
        self.pages = []

    def call(self, name, args):
        if self.pages:
            raise ValueError("Exceeded one-page allowance")
        self.request = args
        response = self.reader.call(name, args)
        if response.get("isError"):
            raise ValueError("Search failed")
        self.pages.append(response["structuredContent"])
        return response

    def run(self, arm, ids, topic, scope):
        start = perf_counter_ns()
        if arm == "overlap":
            hits = lexical_search(self, ids, topic, scope)
            order = [key for key, _ in hits]
        else:
            body = self.call("recall", {"hints": topic, "detail": "full", **scope})[
                "structuredContent"
            ]
            order = [row["id"] for row in body["items"]]
        return {
            "pages": self.pages,
            "request": self.request,
            "order": order,
            "search_us": (perf_counter_ns() - start) // 1000,
        }


def capture(binary, history, first="ranked"):
    items = _items(history)
    with TemporaryDirectory(prefix="search-pair-") as root:
        db = Path(root) / "db"
        with closing(Server(binary, db, True, retract=True)) as writer:
            start = perf_counter_ns()
            receipts = writer.call("remember", {"items": items})["structuredContent"][
                "results"
            ]
            ids = accepted(len(items), receipts)
            withdrawal = writer.call(
                "retract", {"ids": [ids[-1]], "reason": "Draft removed"}
            )["structuredContent"]["results"]
            import_us = (perf_counter_ns() - start) // 1000
        with closing(Server(binary, db, False)) as reader:
            reference = reader.call(
                "recall",
                {"ids": ids, "detail": "full", "valid_at": VALID, "window": WINDOW},
            )["structuredContent"]
            scope = {"snapshot": reference["snapshot"], "window": WINDOW}
            searches = {
                arm: _Search(reader).run(arm, ids, history["topic"], scope)
                for arm in sorted(ARMS, key=lambda a: a != first)
            }
            return {
                "receipts": receipts,
                "import_us": import_us,
                "withdrawal": withdrawal,
                "reference": reference,
                "searches": searches,
            }


def _single_page(page):
    if page.get("window", {}).get("inferred") is not False:
        raise ValueError("Expected explicit observation window")
    if (
        "cursor" in page
        or "next_source_offset" in page
        or page["start_index"] != 0
        or page["source_offset"] != 0
        or page.get("other_matches")
    ):
        raise ValueError("Unexpected recall page")


class _RecordedRead:
    def __init__(self, page):
        self.page = page

    def call(self, name, args):
        return {"structuredContent": self.page}


def packets(history, wire):
    reference = wire["reference"]
    _single_page(reference)
    check_scope(reference, {"window": WINDOW}, {"valid_at": VALID})
    if applied_window(reference) != WINDOW:
        raise ValueError("Unexpected observation window")
    ids = accepted(9, wire["receipts"])
    if len(set(ids)) != 9 or wire["withdrawal"] != [
        {"id": ids[-1], "status": "retracted"}
    ]:
        raise ValueError("Invalid history receipts")
    labels = dict(zip(ids[:6], LETTERS, strict=True))
    originals = dict(zip(labels, reference["items"][:6], strict=True))
    expected = {
        key: (row["content"], row["observed_at"])
        for key, row in zip(ids[:6], _items(history)[:6], strict=True)
    }
    if [r.get("id") for r in reference["items"][:6]] != ids[:6] or reference["items"][
        6:
    ] != [{"status": "unavailable"}] * 3:
        raise ValueError("Unexpected addressed visibility")
    result = {}
    for arm in ARMS:
        search = wire["searches"][arm]
        (page,) = search["pages"]
        _single_page(page)
        check_scope(page, {"window": WINDOW}, {}, within=reference)
        if arm == "overlap" and page["items"] != reference["items"]:
            raise ValueError("Addressed visibility changed")
        if any(
            row.get("id") not in expected
            or (row.get("content"), row.get("observed_at")) != expected[row["id"]]
            for row in page["items"]
            if row != {"status": "unavailable"}
        ):
            raise ValueError("Unexpected source visibility")
        if any(
            row.get("preview_offset", 0)
            or row.get("recorded_at") != originals[row["id"]].get("recorded_at")
            or row.get("attribution") != originals[row["id"]].get("attribution")
            for row in page["items"]
            if "id" in row
        ):
            raise ValueError("Different source metadata")
        scope = {"snapshot": reference["snapshot"], "window": WINDOW}
        replay = _Search(_RecordedRead(page)).run(arm, ids, history["topic"], scope)
        if replay["request"] != search["request"]:
            raise ValueError("Changed search request")
        order = replay["order"]
        if search["order"] != order or len(order) != len(set(order)):
            raise ValueError("Unexpected search order")
        records = {
            r["id"]: {
                "id": labels[r["id"]],
                "date": r["observed_at"][:10],
                "text": r["content"],
            }
            for r in page["items"]
            if "id" in r
        }
        result[arm] = _page(history, [records[k] for k in search["order"]], search)
    return result
