"""Run or replay the same pair on a disposable read-only connection."""

from contextlib import closing
from pathlib import Path
from tempfile import TemporaryDirectory
from time import perf_counter_ns

from binding.paths import check_citations, explore
from checkpoint import Server, accepted
from comparison.evidence import VALID, WINDOW
from replay_evidence import applied_window, check_scope


def observations(story, mirror):
    topic = story["control"]
    entries = [(f"2025-02-{n:02}", t) for n, t in enumerate(story["texts"], 1)]
    entries.extend(
        [
            ("2025-01-31", topic + " early."),
            ("2025-03-01", topic + " future."),
            ("2025-02-19", story["withdrawn"]),
        ]
    )
    if mirror:
        entries.reverse()
    return [
        {"content": t, "origin": "user_statement", "observed_at": d + "T00:00:00Z"}
        for d, t in entries
    ]


def _ids(story, mirror, receipts):
    size = len(story["texts"]) + 3
    ids = accepted(size, receipts)
    if len(set(ids)) != size:
        raise ValueError("Incomplete register")
    return ids[::-1] if mirror else ids


def _address(ids):
    return {"ids": ids, "detail": "full", "valid_at": VALID, "window": WINDOW}


def lookup_first(lookup_before_page, question):
    """The other wording reverses the order of the two follow-ups."""
    return lookup_before_page if question == 0 else not lookup_before_page


def _observe(session, story, mirror, lookup_before_page, read):
    ids = _ids(story, mirror, session["receipts"])
    if session["withdrawn"] != [{"id": ids[-1], "status": "retracted"}]:
        raise ValueError("Invalid withdrawal")
    ref = session["reference"]
    check_scope(ref, _address(ids), {"valid_at": VALID})
    if (
        "cursor" in ref
        or "next_source_offset" in ref
        or {
            "selection_limit",
            "truncated",
            "source_preview",
            "incomplete_citation",
        }.intersection(ref.get("limitations", []))
        or ref.get("other_matches")
        or ref["start_index"]
        or ref["source_offset"]
        or applied_window(ref) != WINDOW
        or ref["window"].get("inferred") is not False
        or ref["items"][-3:] != [{"status": "unavailable"}] * 3
    ):
        raise ValueError("Unexpected addressed visibility")
    texts = dict(zip(ids[:-3], story["texts"], strict=True))
    for source, item, original in zip(
        texts, ref["items"][:-3], observations(story, False)[:-3], strict=True
    ):
        if (item.get("id"), item.get("content"), item.get("observed_at")) != (
            source,
            original["content"],
            original["observed_at"],
        ):
            raise ValueError("Unexpected addressed source")
    check_citations(ref, texts)
    pairs = {}
    for q in (1, 0) if mirror else (0, 1):
        pairs[q] = explore(
            story["requests"][q],
            ref,
            read,
            lookup_first=lookup_first(lookup_before_page, q),
        )
    return texts, (pairs[0], pairs[1])


def _call(server, name, args):
    reply = server.call(name, args)
    if reply.get("isError"):
        raise ValueError(f"{name} refused")
    return reply["structuredContent"]


def collect(binary, story, mirror, lookup_before_page):
    with TemporaryDirectory(prefix="binding-") as root:
        store = Path(root) / "db"
        with closing(Server(binary, store, True, retract=True)) as writer:
            receipts = _call(
                writer, "remember", {"items": observations(story, mirror)}
            )["results"]
            ids = _ids(story, mirror, receipts)
            withdrawn = _call(
                writer, "retract", {"ids": [ids[-1]], "reason": "Withdrawn"}
            )["results"]
        with closing(Server(binary, store, False)) as reader:
            ref = _call(reader, "recall", _address(ids))
            session = {
                "receipts": receipts,
                "withdrawn": withdrawn,
                "reference": ref,
                "reads": [],
            }

            def read(args):
                start = perf_counter_ns()
                page = _call(reader, "recall", args)
                record = {
                    "args": args,
                    "page": page,
                    "us": (perf_counter_ns() - start) // 1000,
                }
                session["reads"].append(record)
                return record

            _observe(session, story, mirror, lookup_before_page, read)
            return session


def replay(session, story, mirror, lookup_before_page):
    records = iter(session["reads"])

    def read(_):
        record = next(records, None)
        if record is None:
            raise ValueError("Missing read")
        return record

    result = _observe(session, story, mirror, lookup_before_page, read)
    if next(records, None) is not None:
        raise ValueError("Extra read")
    return result
