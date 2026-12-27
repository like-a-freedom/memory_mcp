"""One disposable read-only snapshot per insertion order."""

from contextlib import closing
from pathlib import Path
from tempfile import TemporaryDirectory
from time import perf_counter_ns

from checkpoint import Server, accepted
from read_choice.assess import assess
from read_choice.reader import decide
from read_choice.trial import check_path, compare, opening
from replay_evidence import check_scope


def _read(reader, args, within=None):
    start = perf_counter_ns()
    result = reader.call("recall", args)
    elapsed = (perf_counter_ns() - start) // 1000
    if result.get("isError"):
        raise ValueError("Recall refused")
    p = result["structuredContent"]
    check_scope(p, args, {}, within=within)
    return {"args": args, "page": p, "us": elapsed}


def _observe(reader, request, detail, reference, texts):
    first = _read(reader, opening(request, detail, reference["snapshot"]), reference)
    path = [first]
    check_path(detail, texts, path)
    follow = decide(request, [first["page"]]).next_read
    if follow:
        path.append(_read(reader, follow, reference))
        check_path(detail, texts, path)
    return path


def _details(case):
    if case["long"] and not case.get("overview_only"):
        return ("overview", "brief")
    return ("overview",)


def _probe(case, ref):
    return {
        "query": case["request"]["target"] + " " + case["probe"],
        "snapshot": ref["snapshot"],
        "detail": "full",
    }


def capture(binary, case):
    with TemporaryDirectory(prefix="choice-") as root:
        store = Path(root) / "db"
        with closing(Server(binary, store, True)) as writer:
            items = [{"content": t} for t in case["texts"]]
            receipts = writer.call("remember", {"items": items})["structuredContent"][
                "results"
            ]
            ids = accepted(len(items), receipts)
            if len(set(ids)) != len(items):
                raise ValueError("Missing or repeated source")
        with closing(Server(binary, store, False)) as reader:
            ref = _read(reader, {"ids": ids, "detail": "full"})
            texts = _reference(case, ids, ref)
            paths = {
                detail: _observe(reader, case["request"], detail, ref["page"], texts)
                for detail in _details(case)
            }
            probe = (
                _read(reader, _probe(case, ref["page"]), ref["page"])
                if case.get("probe")
                else None
            )
            return {
                "receipts": receipts,
                "reference": ref,
                "paths": paths,
                "probe": probe,
            }


def _reference(case, ids, record):
    texts = dict(zip(ids, case["texts"], strict=True))
    ref = record["page"]
    if (
        len(texts) != len(ids)
        or record["args"] != {"ids": ids, "detail": "full"}
        or "cursor" in ref
        or ref["start_index"]
        or ref["source_offset"]
        or ref.get("other_matches")
    ):
        raise ValueError("Invalid study capture")
    check_scope(ref, record["args"], {})
    if [(i["id"], i["content"]) for i in ref["items"]] != list(texts.items()):
        raise ValueError("Addressed readback mismatch")
    return texts


def measurements(case, wire):
    request = case["request"]
    ids = accepted(len(case["texts"]), wire["receipts"])
    texts = _reference(case, ids, wire["reference"])
    ref = wire["reference"]["page"]
    if set(wire["paths"]) != set(_details(case)):
        raise ValueError("Invalid study capture")
    probe = wire["probe"]
    diagnostic = None
    if case.get("probe"):
        if not probe or probe["args"] != _probe(case, ref):
            raise ValueError("Unexpected diagnostic query")
        check_scope(probe["page"], probe["args"], {}, within=ref)
        p = [probe["page"]]
        diagnostic = assess(p, texts, case["key"], decide(request, p))["complete"]
    elif probe is not None:
        raise ValueError("Unexpected diagnostic")
    rows = []
    for detail in _details(case):
        path = wire["paths"][detail]
        for r in path:
            check_scope(r["page"], r["args"], {}, within=ref)
        for row in compare(request, detail, texts, case["key"], path):
            rows.append(
                {
                    "target": request["target"],
                    "layout": case["layout"],
                    "order": case["order"],
                    "detail": detail,
                    **row,
                    "probe_complete": diagnostic,
                }
            )
    return rows
