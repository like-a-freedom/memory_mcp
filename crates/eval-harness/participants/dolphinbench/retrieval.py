"""Replay a diagnostic probe panel against one private raw-history checkpoint."""

import argparse
import csv
import hashlib
import io
import json
import os
import sys
from datetime import datetime
from pathlib import Path

if __name__ == "__main__":
    sys.path.insert(0, str(Path(__file__).resolve().parent))

from checkpoint import clone
from pilot import UPSTREAM
from release import PIN, verify
from replay_evidence import check_scope, replay_binary, verified_fragments


def anchor(persona):
    dates = {case["narrative_anchor_date"] for case in persona["tests"]}
    if len(dates) != 1:
        raise ValueError("Panel requires a single narrative anchor per persona")
    when = f"{dates.pop()}T00:00:00Z"
    end = datetime.fromisoformat(when)
    if any(
        datetime.fromisoformat(row["narrative_date"]) > end
        for row in persona["sessions"]
    ):
        raise ValueError("History extends beyond the evaluation clock")
    return when


def probe(server, mapping, query, when, *, texts, retry_partial=False):
    args = {"query": query, "valid_at": when}
    hits, first = _collect(server, mapping, texts, args, when)
    if not retry_partial or not 0 < len(hits) < 5:
        return hits
    args = {"query": query, "snapshot": first["snapshot"], "include_partial": True}
    expanded, _ = _collect(server, mapping, texts, args, when, within=first)
    if expanded[: len(hits)] != hits:
        raise ValueError("Partial retry changed the original prefix")
    return expanded


def _page(server, mapping, texts, args, when, *, within=None):
    reply = server.call("recall", args)
    if reply.get("isError"):
        raise ValueError("Recall failed")
    page = reply["structuredContent"]
    check_scope(page, args, {"valid_at": when}, within=within)
    verified_fragments(page, mapping, texts)
    return page


def first_page(server, mapping, query, when, detail, targets, *, texts):
    """Report source visibility in a single response, before any cursor followup."""
    args = {"query": query, "valid_at": when, "detail": detail}
    page = _page(server, mapping, texts, args, when)
    ids = dict.fromkeys(mapping[item["id"]] for item in page["items"])
    rank = next((i for i, sid in enumerate(ids, 1) if sid in targets), None)
    return {
        "empty": not ids,
        "rank": rank if rank and rank <= 5 else None,
        "first_page_rank": rank,
        "sources": len(ids),
        "has_cursor": bool(page.get("cursor")),
        "continued_source": bool(page.get("next_source_offset")),
        "content_bytes": len(
            json.dumps(page, ensure_ascii=False, separators=(",", ":")).encode()
        ),
    }


def _collect(server, mapping, texts, args, when, *, within=None):
    seen = set()
    sources = {}
    for _ in range(200):
        page = _page(server, mapping, texts, args, when, within=within)
        if within is None:
            within = page
        for item in page["items"]:
            sources[mapping[item["id"]]] = None
            if len(sources) == 5:
                return list(sources), within
        cursor = page.get("cursor")
        if not cursor:
            return list(sources), within
        if cursor in seen:
            raise ValueError("Repeated cursor")
        seen.add(cursor)
        args = {"cursor": cursor}
    raise ValueError("Incomplete recall traversal")


def replay(binary, store, panel, name, *, retry_partial=False, page_detail=None):
    if page_detail and retry_partial:
        raise ValueError("First-page measurement excludes retries")
    persona = verify(UPSTREAM)[name]
    when = anchor(persona)
    mapping = json.loads((store / "mapping.json").read_bytes())
    frozen = json.loads((store / "freeze.json").read_bytes())
    texts = {row["id"]: row["messages"][0] for row in persona["sessions"]}
    if (
        len(set(mapping.values())) != len(mapping)
        or len(mapping) != frozen["stored"]
        or not set(mapping.values()) <= texts.keys()
    ):
        raise ValueError("Invalid source map")
    panel_bytes = panel.read_bytes()
    results = {}
    with (
        replay_binary(binary) as binary_hash,
        io.StringIO(panel_bytes.decode("utf-8"), newline="") as stream,
        clone(binary, store / "store/db", frozen["files"]) as (server, _),
    ):
        for row in csv.DictReader(stream):
            key = row["case"]
            if not key.startswith(name + "-"):
                continue
            targets = set(
                persona["facts"][int(key.split("-")[1])]["source_session_ids"]
            )
            if not targets or not targets <= set(mapping.values()) or key in results:
                raise ValueError("Missing target or duplicate case")
            if page_detail:
                results[key] = first_page(
                    server,
                    mapping,
                    row["query"],
                    when,
                    page_detail,
                    targets,
                    texts=texts,
                )
                continue
            hits = probe(
                server,
                mapping,
                row["query"],
                when,
                texts=texts,
                retry_partial=retry_partial,
            )
            results[key] = {
                "empty": not hits,
                "rank": next(
                    (i for i, sid in enumerate(hits, 1) if sid in targets), None
                ),
            }
    if not results:
        raise ValueError("No matching cases")
    return {
        "official": False,
        "retry_partial": retry_partial,
        **({"first_page": page_detail} if page_detail else {}),
        "release": PIN["commit"],
        "valid_at": when,
        "binary": binary_hash,
        "panel": hashlib.sha256(panel_bytes).hexdigest(),
        "cases": results,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--store", type=Path, required=True)
    parser.add_argument("--panel", type=Path, required=True)
    parser.add_argument("--persona", choices=PIN["personas"], required=True)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument(
        "--first-page",
        choices=("brief", "standard", "full", "overview"),
        help="Measure the first response without following cursors",
    )
    mode.add_argument(
        "--retry-partial",
        action="store_true",
        help="Retry 1–4 distinct results once on the same snapshot with include_partial",
    )
    args = parser.parse_args()
    os.environ.clear()
    os.environ.update(
        PATH="/usr/bin:/bin",
        HOME="/nonexistent",
        DOLPHINBENCH_OPENAI_CONFIG="/dev/null",
        GIT_NO_LAZY_FETCH="1",
    )
    print(
        json.dumps(
            replay(
                args.binary.resolve(),
                args.store.resolve(),
                args.panel,
                args.persona,
                retry_partial=args.retry_partial,
                page_detail=args.first_page,
            )
        )
    )
