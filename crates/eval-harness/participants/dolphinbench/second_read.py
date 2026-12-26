"""Compare evidence visible after at most two recall calls, without an actor."""

import argparse
import csv
import json
import sys
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor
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


def supplement(notes, namesake, neutral):
    """Mirror original writes. Replace one qualifier in place for absence checks."""
    answer = notes["qualifier"]
    if len(neutral) != len(answer) or len(neutral.encode()) != len(answer.encode()):
        raise ValueError("Neutral length must match in characters and bytes")
    for (layout, length), texts in histories(notes, namesake):
        yield (layout, length, "mirror"), dict(reversed(texts.items()))
        if layout == "split":
            condition = texts.pop("qualifier")
            texts["neutral"] = neutral + condition[len(answer) :]
            yield ("neutral", length, "original"), texts
            yield ("neutral", length, "mirror"), dict(reversed(texts.items()))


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


def _items(page):
    return page["items"] + page.get("other_matches", [])


def score(pages, mapping, texts, notes, *, exclude_partial=False):
    """Score only the annotated passage, in its own source."""
    seen = dict.fromkeys(("base", "qualifier", "wrong", "obsolete"), 0)
    visible = defaultdict(set)
    for page in pages:
        fragments = verified_fragments(page, mapping, texts)
        for item, (key, start, end, _) in zip(_items(page), fragments, strict=True):
            if exclude_partial and item.get("partial_match"):
                continue
            visible[key].update(range(start, end))
    for key, offsets in visible.items():
        if key == "neutral":
            continue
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
        accepted = score(pages, mapping, texts, notes, exclude_partial=True)
        yield {
            "policy": policy,
            "opening_empty": int(not pages[0]["items"]),
            "cursor": int("cursor" in pages[0]),
            "calls": len(reads),
            "bytes": sum(read["bytes"] for read in reads),
            "ms": round(sum(read["ms"] for read in reads), 3),
            **evidence,
            "complete": evidence["base"] * evidence["qualifier"],
            "partial_pages": sum(
                any(item.get("partial_match") for item in _items(p)) for p in pages
            ),
            "partial_only_pages": sum(
                "partial_matches_only" in p.get("limitations", []) for p in pages
            ),
            **{f"accepted_{key}": value for key, value in accepted.items()},
            "accepted_complete": accepted["base"] * accepted["qualifier"],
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


def schedule(inputs):
    rotation = 0
    for family in inputs["requests"]:
        notes = inputs["notes"][family]
        namesake = inputs["namesakes"][family]
        if "neutral" in inputs:
            variants = supplement(notes, namesake, inputs["neutral"][family])
        else:
            variants = (
                ((*key, "original"), texts) for key, texts in histories(notes, namesake)
            )
        for (layout, length, order), texts in variants:
            yield {
                "family": family,
                "layout": layout,
                "length": length,
                "order": order,
                "rotation": rotation,
                "texts": texts,
            }
            rotation += 2 if layout == "split" else 1


def measurements(sample, notes):
    case = {k: sample[k] for k in ("family", "layout", "length", "order")}
    for field, first in (("paths", "base"), ("reversed", "qualifier")):
        if field in sample:
            for row in results(
                sample[field], sample["mapping"], sample["texts"], notes
            ):
                yield {**case, "first": first, **row}


def run(binary, output, *, supplemental=False):
    output.mkdir(parents=True, exist_ok=False)
    binary = binary.resolve(strict=True)
    keys = ["requests", "queries", "notes", "namesakes"]
    if supplemental:
        keys.append("neutral")
    inputs = {k: json.loads((INPUTS / f"{k}.json").read_bytes()) for k in keys}

    def execute(case):
        name = case["family"]
        sample = observe(
            binary,
            case["texts"],
            inputs["requests"][name]["anchor"],
            inputs["queries"][name],
            reverse=case["layout"] == "split",
            rotation=case["rotation"],
        )
        return {**case, **sample}

    rows = []
    with replay_binary(binary) as digest:
        plan = {"server": digest, "byte_limit": BYTE_LIMIT, **inputs}
        (output / "plan.json").write_text(json.dumps(plan, ensure_ascii=False))
        with (
            (output / "observations.jsonl").open("x") as journal,
            ThreadPoolExecutor(max_workers=4 if supplemental else 1) as pool,
        ):
            for sample in pool.map(execute, schedule(inputs)):
                journal.write(json.dumps(sample, ensure_ascii=False) + "\n")
                journal.flush()
                rows.extend(measurements(sample, inputs["notes"][sample["family"]]))
                print(
                    sample["family"],
                    sample["layout"],
                    sample["length"],
                    sample["order"],
                    flush=True,
                )
    with (output / "results.csv").open("x", newline="") as out:
        writer = csv.DictWriter(out, fieldnames=rows[0], lineterminator="\n")
        writer.writeheader()
        writer.writerows(rows)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    parser.add_argument("--supplement", action="store_true")
    run(args.binary, args.output, supplemental=args.supplement)
