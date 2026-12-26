"""Build and check private, raw-message MCP checkpoints without an agent or judge."""

import argparse
import json
import os
import sys
from contextlib import contextmanager
from datetime import datetime
from pathlib import Path
from tempfile import TemporaryDirectory

if __name__ == "__main__":
    sys.path.insert(0, str(Path(__file__).resolve().parent))

from checkpoint import ENV, Server, accepted, clone, inventory
from pilot import UPSTREAM
from release import PIN, sha, verify

BATCH = 32


def materialize(session):
    (content,) = session["messages"]
    return {
        "content": content,
        "observed_at": session["narrative_date"],
        "origin": "user_statement",
    }


def validate_history(sessions, mapping, batches):
    observed = {}
    rejected = {}
    offset = 0
    for start, rows in batches:
        if start != offset or not rows or start + len(rows) > len(sessions):
            raise ValueError("Incomplete history")
        accepted(len(rows), rows)
        for row in rows:
            key = sessions[start + row["index"]]["id"]
            if row["status"] == "stored":
                if row["id"] in observed:
                    raise ValueError("Repeated source")
                observed[row["id"]] = key
            else:
                rejected[key] = row["error"]["code"]
        offset += len(rows)
    if offset != len(sessions) or observed != mapping:
        raise ValueError("Incomplete history")
    return rejected


def inspect_history(store, sessions):
    from harness.runner import digest
    from harness.submission import load_json

    receipt = load_json((store / "freeze.json").read_bytes())
    mapping = load_json((store / "mapping.json").read_bytes())
    if load_json((store / "sessions.json").read_bytes()) != sessions:
        raise ValueError("History differs from release")
    paths = sorted((store / "receipts").glob("*.json"), key=lambda p: int(p.stem))
    rejected = validate_history(
        sessions, mapping, ((int(p.stem), load_json(p.read_bytes())) for p in paths)
    )
    ids = {s["id"] for s in sessions}
    if (
        not mapping
        or len(ids) != len(sessions)
        or len(mapping) != receipt["stored"]
        or len(set(mapping.values())) != len(mapping)
        or not set(mapping.values()) <= ids
        or inventory(store / "store/db") != receipt["files"]
        or receipt.get("rejected", rejected) != rejected
    ):
        raise ValueError("Invalid frozen history")
    return {
        "inventory": receipt["files"],
        "stored": len(mapping),
        "sessions": len(ids),
        "mapping": digest(mapping),
        "rejected": rejected,
    }


def verify_contents(server, sessions, mapping):
    """Check all stored text and observation times, including continuations."""
    by_key = {s["id"]: s for s in sessions}
    when = max((s["narrative_date"] for s in sessions), key=datetime.fromisoformat)
    sources = list(mapping)
    for start in range(0, len(sources), BATCH):
        ids = sources[start : start + BATCH]
        actual = dict.fromkeys(ids, "")
        args = {"ids": ids, "detail": "full", "valid_at": when}
        seen = set()
        for _ in range(512):
            response = server.call("recall", args)
            page = response["structuredContent"]
            if datetime.fromisoformat(page["valid_at"]) != datetime.fromisoformat(when):
                raise ValueError("Readback clock mismatch")
            for item in page["items"]:
                source = item.get("id")
                if source not in actual:
                    raise ValueError("Missing or unexpected source")
                session = by_key[mapping[source]]
                if datetime.fromisoformat(
                    item["observed_at"]
                ) != datetime.fromisoformat(session["narrative_date"]):
                    raise ValueError("Observation time mismatch")
                actual[source] += item["content"]
            cursor = page.get("cursor")
            if not cursor:
                break
            if cursor in seen:
                raise ValueError("Repeated readback cursor")
            seen.add(cursor)
            args = {"cursor": cursor}
        else:
            raise ValueError("Readback exceeded page limit")
        for source, text in actual.items():
            session = by_key[mapping[source]]
            if not text or text != materialize(session)["content"]:
                raise ValueError(f"History content mismatch at session {session['id']}")


@contextmanager
def open_read_only(binary, base, files, *, empty=False):
    if not empty:
        with clone(binary, base, files) as (server, _):
            yield server
        return
    with TemporaryDirectory() as tmp:
        server = Server(binary, Path(tmp) / "db", False)
        try:
            yield server
        finally:
            server.close()


def build(store, binary, name, sessions):
    from harness.runner import save

    from study_timing import measure

    store.mkdir(mode=0o700)
    timing = store / "import.json"
    with measure(timing):
        receipt = _build(store, binary, name, sessions)
    save(store / "freeze.json", {**receipt, "import_sha256": sha(timing)})


def _build(store, binary, name, sessions):
    from harness.runner import save

    (store / "store").mkdir()
    (store / "receipts").mkdir()
    save(store / "sessions.json", sessions)
    server = Server(binary, store / "store/db", True)
    mapping = {}
    rejected = {}
    try:
        for i in range(0, len(sessions), BATCH):
            rows = sessions[i : i + BATCH]
            result = server.call(
                "remember",
                {
                    "idempotency_key": f"raw-{name}-{i}",
                    "items": [materialize(s) for s in rows],
                },
                timeout=180,
            )
            receipts = result["structuredContent"]["results"]
            save(store / "receipts" / f"{i}.json", receipts)
            accepted(len(rows), receipts)
            for s, r in zip(rows, receipts, strict=True):
                if r["status"] == "stored":
                    mapping[r["id"]] = s["id"]
                else:
                    rejected[s["id"]] = r["error"]["code"]
            if i % 512 == 0:
                print(name, i + len(rows), len(rejected), flush=True)
    finally:
        server.close()
    files = inventory(store / "store/db")
    save(store / "mapping.json", mapping)
    with clone(binary, store / "store/db", files) as (reader, _):
        verify_contents(reader, sessions, mapping)
    return {
        "release": PIN["commit"],
        "binary": sha(binary),
        "files": files,
        "stored": len(mapping),
        "rejected": rejected,
        "readback": len(mapping),
        "profile": {
            "embeddings": ENV["EMBEDDINGS_ENABLED"],
            "ner": ENV["NER_EXTRACTOR"],
        },
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--persona", choices=PIN["personas"], required=True)
    parser.add_argument("--store", type=Path, required=True)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--verify-only", action="store_true")
    args = parser.parse_args()
    os.environ.clear()
    os.environ.update(
        PATH="/usr/bin:/bin",
        HOME="/nonexistent",
        DOLPHINBENCH_OPENAI_CONFIG="/dev/null",
        GIT_NO_LAZY_FETCH="1",
        PYTHONDONTWRITEBYTECODE="1",
    )
    store, binary = args.store.resolve(), args.binary.resolve(strict=True)
    sessions = verify(UPSTREAM)[args.persona]["sessions"]
    if not args.verify_only:
        build(store, binary, args.persona, sessions)
    summary = inspect_history(store, sessions)
    if args.verify_only:
        mapping = json.loads((store / "mapping.json").read_bytes())
        with clone(binary, store / "store/db", summary["inventory"]) as (reader, _):
            verify_contents(reader, sessions, mapping)
    print(json.dumps({k: v for k, v in summary.items() if k != "inventory"}))


if __name__ == "__main__":
    main()
