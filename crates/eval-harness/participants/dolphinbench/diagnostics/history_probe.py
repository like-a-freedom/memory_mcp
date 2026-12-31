"""Paired, model-free recall measurements on short synthetic observations."""

import argparse
import json
import os
from contextlib import closing, contextmanager
from datetime import date, timedelta
from pathlib import Path
from tempfile import TemporaryDirectory
from time import perf_counter_ns

from checkpoint import Server, accepted
from release import HERE
from replay_evidence import (
    applied_window,
    check_scope,
    current_binary,
    verified_fragments,
)

CROWDED = HERE.parents[3] / "docs/evals/crowded"


def day(index):
    return (date(2015, 1, 1) + timedelta(days=index)).isoformat() + "T00:00:00Z"


def period(start, stop):
    return {"axis": "observation", "from": day(start), "before": day(stop)}


def project(name):
    cases = json.loads((CROWDED / "projects.json").read_bytes())
    return next(case for case in cases if case["project"] == name)


def history(case, count, changes):
    """Replace routine rows at specific observation times, before reordering writes."""
    patterns = json.loads((CROWDED / "repetitions.json").read_bytes())[case["language"]]
    head = case["project"] + " · " + case["topic"]
    terms = " / ".join(case["roles"]) + ". "
    rows = []
    for i in range(count):
        routine = patterns[i % len(patterns)].format(
            head=head, terms=terms if case["dense"] or 28 <= i < 50 else "", n=i + 1
        )
        rows.append(
            {
                "content": changes.get(i, routine),
                "observed_at": day(i),
                "origin": "user_statement",
            }
        )
    return rows


@contextmanager
def isolated(binary):
    with (
        TemporaryDirectory(prefix="dolphin-history-") as work,
        closing(Server(binary, Path(work) / "db", True, retract=True)) as server,
    ):
        yield server


def call(server, tool, args):
    reply = server.call(tool, args)
    if reply.get("isError"):
        code = reply.get("structuredContent", {}).get("code", "protocol error")
        raise ValueError(f"{tool} refused the fixture: {code}")
    return reply["structuredContent"]


def record(server, rows):
    ids = []
    for offset in range(0, len(rows), 64):
        batch = rows[offset : offset + 64]
        result = call(server, "remember", {"items": batch})
        ids.extend(accepted(len(batch), result["results"]))
    if not len(rows) == len(ids) == len(set(ids)):
        raise ValueError("Missing or repeated source id")
    return ids


def scan(server, sources, args, *, pin=None):
    """Check every returned excerpt and cursor against the same source set and clocks."""
    request = dict(args)
    if pin is not None:
        request["snapshot"] = pin["snapshot"]
    mapping = {uid: uid for uid in sources}
    ids = []
    first = None
    limited = False
    # Short sources, at most 64 items, at least one result per nonterminal page.
    for _ in range(64):
        page = call(server, "recall", request)
        check_scope(page, request, pin or args, within=first)
        if first is None:
            first = page
            if applied_window(page) != args.get("window", {}):
                raise ValueError("Requested observation window did not apply")
        if (
            page["start_index"] != len(ids)
            or page.get("next_source_offset")
            or page.get("other_matches")
        ):
            raise ValueError("Expected complete pages of short sources")
        fragments = verified_fragments(page, mapping, sources)
        if ("ids" in args or args.get("detail") == "full") and any(
            start != 0 or end != len(sources[source])
            for source, start, end, _ in fragments
        ):
            raise ValueError("Incomplete short source")
        ids.extend(source for source, *_ in fragments)
        if len(set(ids)) != len(ids) or len(ids) > 64:
            raise ValueError("Duplicate or excess source across pages")
        limited |= "selection_limit" in page["limitations"]
        if "cursor" not in page:
            return ids, first, limited
        if not fragments:
            raise ValueError("Cursor advanced without a match")
        request = {"cursor": page["cursor"]}
    raise ValueError("Unexpected continuation depth")


def ranks(hits, pair):
    return {
        "selected": len(hits),
        "assignment": hits.index(pair[0]) + 1 if pair[0] in hits else None,
        "correction": hits.index(pair[1]) + 1 if pair[1] in hits else None,
    }


def citation_pair(binary, linked):
    """V11 varies only the update's reference. Leave both observed ranks in the report."""
    with isolated(binary) as server:
        original = {"content": "Orchard log 100", "observed_at": day(0)}
        (basis,) = record(server, [original])
        rows = [
            {"content": f"Orchard log {i}", "observed_at": day(0)} for i in range(63)
        ]
        update = {"content": "Orchard log 101", "observed_at": day(2)}
        if linked:
            update["based_on"] = [basis]
        rows.append(update)
        ids = record(server, rows)
        pair = [basis, ids[-1]]
        sources = {i: row["content"] for i, row in zip(ids, rows, strict=True)}
        sources[basis] = original["content"]
        direct, pin, _ = scan(
            server, sources, {"ids": pair, "valid_at": day(3), "detail": "full"}
        )
        if direct != pair or pin["items"][1].get("attribution", {}).get(
            "based_on"
        ) != update.get("based_on"):
            raise ValueError("Unexpected update or citation in direct read")
        observed = {}
        for field in ("query", "hints"):
            args = {field: "Orchard", "detail": "overview", "page_size": 64}
            hits, _, limited = scan(server, sources, args, pin=pin)
            if len(hits) != 64 or not limited:
                raise ValueError("Expected bounded selection for 65 matching sources")
            observed[field] = ranks(hits, pair)
        return observed


def compare(binary, count, order, repeats):
    case = project("Iveroak")
    changes = {10: case["notes"][0], count - 10: case["notes"][2]}
    rows = history(case, count, changes)
    positions = list(range(count))
    if order == "reverse":
        positions.reverse()
    elif order == "last":
        positions = [i for i in positions if i not in changes] + list(changes)
    with isolated(binary) as server:
        ids = record(server, [rows[i] for i in positions])
        mapping = dict(zip(positions, ids, strict=True))
        sources = {uid: rows[i]["content"] for i, uid in mapping.items()}
        pair = [mapping[i] for i in changes]
        visible, pin, _ = scan(
            server, sources, {"ids": pair, "valid_at": day(count), "detail": "full"}
        )
        if visible != pair:
            raise ValueError("Assignment or correction unavailable by id")

        topic = {"query": case["project"], "hints": case["topic"], "detail": "overview"}
        role = {**topic, "hints": case["topic"] + " " + case["roles"][0]}
        variants = {"topic": topic, "role": role}
        results = {}
        first_pages = {}
        for name, request in variants.items():
            hits, page, limited = scan(server, sources, request, pin=pin)
            first_pages[name] = page["items"]
            results[name] = {
                **ranks(hits, pair),
                "limited": limited,
                "first": len(page["items"]),
            }
        for i in changes:
            local, _, _ = scan(
                server, sources, {**topic, "window": period(i - 4, i + 5)}, pin=pin
            )
            if mapping[i] not in local:
                raise ValueError("Dated control missing from its narrow window")

        # Cross first-page call order within each store. Leave interpretation to the reader.
        samples = []
        for _ in range(repeats):
            for name in ("role", "topic", "topic", "role"):
                args = {**variants[name], "snapshot": pin["snapshot"]}
                start = perf_counter_ns()
                page = call(server, "recall", args)
                elapsed = (perf_counter_ns() - start) // 1000
                check_scope(page, args, pin)
                if page["items"] != first_pages[name]:
                    raise ValueError(
                        "Repeated measurements returned different evidence"
                    )
                samples.append(
                    {
                        "arm": name,
                        "us": elapsed,
                        "bytes": len(
                            json.dumps(
                                page, ensure_ascii=False, separators=(",", ":")
                            ).encode()
                        ),
                    }
                )
        return {"order": order, "results": results, "samples": samples}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--size", type=int, choices=(600, 3000), default=3000)
    parser.add_argument("--repeats", type=int, choices=range(1, 11), default=3)
    args = parser.parse_args()
    binary = Path(os.environ["MEMORY_MCP_BINARY"]).resolve(strict=True)
    with current_binary(binary) as build:
        citations = {
            "independent": citation_pair(binary, False),
            "linked": citation_pair(binary, True),
        }
        pairs = [
            compare(binary, args.size, order, args.repeats)
            for order in ("forward", "reverse", "last")
        ]
    print(
        json.dumps(
            {**build, "size": args.size, "citations": citations, "pairs": pairs},
            indent=2,
        )
    )


if __name__ == "__main__":
    main()
