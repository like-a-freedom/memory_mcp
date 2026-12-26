"""Compare evidence visible after at most two recall calls, without an actor."""

import argparse
import csv
import json
import sys
from collections import defaultdict
from contextlib import closing
from pathlib import Path
from tempfile import TemporaryDirectory
from time import monotonic

if __name__ == "__main__":
    sys.path.insert(0, str(Path(__file__).resolve().parent))

from checkpoint import Server, accepted
from quote_probe import collect
from replay_evidence import check_scope, replay_binary, verified_fragments

BYTE_LIMIT = 16384
INPUTS = Path(__file__).resolve().parents[4] / "docs/evals/second-read"


def histories(notes, namesake):
    """Keep the same distractors and opening record across paired variants."""
    negatives = {
        "wrong": notes["wrong"],
        "namesake": namesake,
        "obsolete": notes["obsolete"],
    }
    for length, suffix in (("short", ""), ("extended", " " + notes["context"])):
        base = notes["base"] + suffix
        yield (
            ("together", length),
            {**negatives, "joint": base + " " + notes["qualifier"]},
        )
        for role, layout in (("qualifier", "split"), ("substitute", "substitute")):
            yield (
                (layout, length),
                {**negatives, "base": base, role: notes[role] + suffix},
            )
        yield ("absent", length), {**negatives, "base": base}


def _read(server, args, first=None):
    start = monotonic()
    result = server.call("recall", args)
    elapsed = (monotonic() - start) * 1000
    if result.get("isError"):
        raise ValueError("Recall refused in a two-read comparison")
    page = result["structuredContent"]
    check_scope(page, args, {}, within=first["page"] if first else None)
    size = len(json.dumps(page, ensure_ascii=False, separators=(",", ":")).encode())
    if size + (first["bytes"] if first else 0) > BYTE_LIMIT:
        raise ValueError("Exceeded the common byte budget")
    return {"args": args, "page": page, "bytes": size, "ms": elapsed}


def compare(server, anchor, terms, *, reverse=False, rotation=0):
    """Run fixed searches without receiving a source mapping or annotations."""
    initial, next_need = ("qualifier", "base") if reverse else ("base", "qualifier")
    opening = {"query": f"{anchor} {terms[initial]}", "detail": "brief"}
    first = _read(server, opening)
    scope = {"snapshot": first["page"]["snapshot"], "detail": "brief"}
    paths = {"stop": [first], "cursor": [first]}
    searches = [
        ("hints", {**scope, "query": anchor, "hints": terms[next_need]}),
        ("strict", {**scope, "query": f"{anchor} {terms[next_need]}"}),
        ("whole", {**scope, "query": f"{anchor} {terms['whole']}"}),
    ]
    if "cursor" in first["page"]:
        searches.append(("cursor", {"cursor": first["page"]["cursor"]}))
    shift = rotation % len(searches)
    for arm, args in searches[shift:] + searches[:shift]:
        paths[arm] = [first, _read(server, args, first)]
    return paths


def score(pages, mapping, texts, notes):
    """Score only the annotated passage, in its own source."""
    seen = dict.fromkeys(("base", "qualifier", "wrong", "obsolete"), 0)
    visible = defaultdict(set)
    for page in pages:
        for key, start, end, _ in verified_fragments(page, mapping, texts):
            visible[key].update(range(start, end))
    for key, offsets in visible.items():
        if key in {"wrong", "namesake", "obsolete"}:
            seen["obsolete" if key == "obsolete" else "wrong"] = 1
            continue
        roles = ("base", "qualifier") if key == "joint" else (key,)
        for role in roles:
            start = texts[key].index(notes[role])
            if offsets.issuperset(range(start, start + len(notes[role]))):
                seen["qualifier" if role == "substitute" else role] = 1
    return seen


def results(paths, mapping, texts, notes):
    for policy, reads in paths.items():
        pages = [read["page"] for read in reads]
        evidence = score(pages, mapping, texts, notes)
        yield {
            "policy": policy,
            "opening_empty": int(not pages[0]["items"]),
            "cursor": int("cursor" in pages[0]),
            "calls": len(reads),
            "bytes": sum(read["bytes"] for read in reads),
            "ms": round(sum(read["ms"] for read in reads), 3),
            **evidence,
            "complete": evidence["base"] * evidence["qualifier"],
        }


def observe(binary, texts, anchor, terms, *, reverse, rotation):
    """Verify the store out of band. Pass only public inputs to each search."""
    with TemporaryDirectory(prefix="second-read-") as tmp:
        db = Path(tmp) / "db"
        with closing(Server(binary, db, True)) as writer:
            items = [{"content": text} for text in texts.values()]
            receipt = writer.call("remember", {"items": items})
            ids = accepted(len(items), receipt["structuredContent"]["results"])
            mapping = dict(zip(ids, texts, strict=True))
            if len(mapping) != len(items):
                raise ValueError("Duplicate stored source")
        with closing(Server(binary, db, False)) as reader:
            direct = collect(reader, {"ids": ids, "detail": "full"}, mapping)
            actual = dict.fromkeys(texts, "")
            for result in direct["pages"]:
                for item in result["structuredContent"]["items"]:
                    actual[mapping[item["id"]]] += item["content"]
            if actual != texts:
                raise ValueError("Addressed readback mismatch")
            paths = compare(reader, anchor, terms, rotation=rotation)
            sample = {
                "receipt": receipt,
                "direct": direct,
                "mapping": mapping,
                "paths": paths,
            }
            if reverse:
                sample["reversed"] = compare(
                    reader, anchor, terms, reverse=True, rotation=rotation + 1
                )
            return sample


def run(binary, output):
    output.mkdir(parents=True, exist_ok=False)
    binary = binary.resolve(strict=True)
    inputs = {
        key: json.loads((INPUTS / f"{key}.json").read_bytes())
        for key in ("requests", "queries", "notes", "namesakes")
    }
    rows = []
    with replay_binary(binary) as digest:
        plan = {"server": digest, "byte_limit": BYTE_LIMIT, **inputs}
        (output / "plan.json").write_text(json.dumps(plan, ensure_ascii=False))
        with (output / "observations.jsonl").open("x") as journal:
            for name, request in inputs["requests"].items():
                notes = inputs["notes"][name]
                for (layout, length), texts in histories(
                    notes, inputs["namesakes"][name]
                ):
                    case = {"family": name, "layout": layout, "length": length}
                    sample = observe(
                        binary,
                        texts,
                        request["anchor"],
                        inputs["queries"][name],
                        reverse=layout == "split",
                        rotation=len(rows) // 5,
                    )
                    journal.write(
                        json.dumps(
                            {**case, "texts": texts, **sample}, ensure_ascii=False
                        )
                        + "\n"
                    )
                    journal.flush()
                    for field, first in (("paths", "base"), ("reversed", "qualifier")):
                        if field in sample:
                            for row in results(
                                sample[field], sample["mapping"], texts, notes
                            ):
                                rows.append({**case, "first": first, **row})
                    print(name, layout, length, flush=True)
    with (output / "results.csv").open("x", newline="") as out:
        writer = csv.DictWriter(out, fieldnames=rows[0], lineterminator="\n")
        writer.writeheader()
        writer.writerows(rows)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    run(args.binary, args.output)
