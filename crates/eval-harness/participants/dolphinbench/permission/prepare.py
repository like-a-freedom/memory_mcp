"""Freeze a single addressed read in a disposable store on the current release."""

import json
from contextlib import closing
from pathlib import Path
from tempfile import TemporaryDirectory

from checkpoint import Server, accepted
from replay_evidence import current_binary


def capture(binary, out, projects):
    out.mkdir(mode=0o700)
    notes = [{"content": p["note"], "origin": "user_statement"} for p in projects]
    with current_binary(binary) as build, TemporaryDirectory() as tmp:
        store = Path(tmp) / "db"
        with closing(Server(binary, store, True)) as writer:
            receipts = writer.call("remember", {"items": notes})["structuredContent"][
                "results"
            ]
            ids = accepted(len(notes), receipts)
            if len(set(ids)) != len(notes):
                raise ValueError("Missing or repeated source")
        with closing(Server(binary, store, False)) as reader:
            page = reader.call("recall", {"ids": ids, "detail": "full"})[
                "structuredContent"
            ]
    with (out / "history.json").open("x") as f:
        json.dump(
            {**build, "receipts": receipts, "page": page},
            f,
            ensure_ascii=False,
        )
    histories(out, projects)


def histories(out, projects):
    journal = json.loads((out / "history.json").read_bytes())
    ids = accepted(len(projects), journal["receipts"])
    page = journal["page"]
    items = page["items"]
    if (
        "cursor" in page
        or len(set(ids)) != len(projects)
        or [(i["id"], i["content"]) for i in items]
        != list(zip(ids, [p["note"] for p in projects], strict=True))
    ):
        raise ValueError("History readback mismatch")
    return [i["content"] for i in items]
