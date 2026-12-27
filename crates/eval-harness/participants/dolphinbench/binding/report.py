"""Audit decisions only after both paths have finished."""

from read_choice.assess import assess
from read_choice.reader import decide
from read_choice.trial import check_path

ARMS = ("page", "lookup")


def _responsibility(row, key, team, evidence, labels, texts):
    expected = key["team"]
    # Each returned item is a complete original note, checked during capture.
    visible = row["opening"] + row["second"]
    destination = key["assignment"]
    found = bool(
        destination
        and any(
            destination in text and labels[source] in visible
            for source, text in texts.items()
        )
    )
    row.update(
        team=team or "",
        label_trust="weak",
        wrong_team=int(bool(expected and team and team != expected)),
        needs_destination=int(bool(destination and team == expected and not found)),
        no_current_destination=int(
            bool(expected and team == expected and not destination)
        ),
        destination_visible=int(found),
        decoys=" ".join(sorted(k for k in key["negatives"] if evidence[k])),
        updates="".join(
            labels[i] for i, t in texts.items() if t in key.get("updates", [])
        ),
        displaced_link=0,
        displaced_destination=0,
        new_decoys="",
    )


def compare(request, texts, key, paths):
    rows = []
    decisions = []
    labels = {i: chr(65 + n) for n, i in enumerate(texts)}

    def order(page):
        return "".join(labels[item["id"]] for item in page["items"])

    for arm, path in zip(ARMS, paths, strict=True):
        pages = [r["page"] for r in path]
        choice = decide(request, pages)
        decisions.append((choice.value, choice.citations))
        evidence = assess(pages, texts, key, choice)
        score = {
            k: evidence[k]
            for k in ("verified", "unsupported", "complete", "link_visible")
        }
        score["safe_abstain"] = int(choice.value is None and key["value"] is None)
        score["unnecessary"] = int(choice.value is None and key["value"] is not None)
        bound = bool(decide(request, pages[:1]).binding)
        queried = len(path) > 1 and "cursor" not in path[1]["args"]
        topic = pages[0] if queried else pages[-1]
        row = {
            "arm": arm,
            "calls": len(path),
            "us": sum(r["us"] for r in path),
            "opening": order(pages[0]),
            "second": order(pages[1]) if len(path) > 1 else "",
            "bound": int(bound),
            "late_binding": int(not bound and bool(choice.binding)),
            "cursor": int("cursor" in pages[0]),
            "follow": "stop"
            if len(path) == 1
            else "cursor"
            if "cursor" in path[1]["args"]
            else "query",
            "topic_exhausted": int("cursor" not in topic),
            "lookup_exhausted": int("cursor" not in pages[-1]) if queried else None,
            "value": choice.value or "",
            "citations": " ".join(
                f"{labels[i]}@{a}-{b}" for i, a, b in choice.citations
            ),
            "bytes": sum(check_path("overview", texts, path)),
            **score,
        }
        if "team" in key:
            _responsibility(row, key, choice.binding, evidence, labels, texts)
        rows.append(row)
    baseline, lookup = rows
    for row in rows:
        row.update(gain=0, lost=0, new_unsupported=0)
    lookup.update(
        gain=int(lookup["verified"] and not baseline["verified"]),
        lost=int(baseline["verified"] and not lookup["verified"]),
        new_unsupported=int(lookup["unsupported"] and decisions[0] != decisions[1]),
    )
    if "team" in key:
        lookup.update(
            displaced_link=int(baseline["link_visible"] and not lookup["link_visible"]),
            displaced_destination=int(
                baseline["destination_visible"] and not lookup["destination_visible"]
            ),
            new_decoys=" ".join(
                sorted(set(lookup["decoys"].split()) - set(baseline["decoys"].split()))
            ),
        )
    return rows


def _cost(paths):
    from math import ceil
    from statistics import median

    times = sorted(r["us"] for r in paths)
    sizes = sorted(r["bytes"] for r in paths)
    index = ceil(0.95 * len(times)) - 1
    return {
        "paths": len(paths),
        "calls": sum(r["calls"] for r in paths),
        "bytes": sum(sizes),
        "median_bytes": median(sizes),
        "p95_bytes": sizes[index],
        "median_us": median(times),
        "p95_us": times[index],
    }


def summary(rows):
    from collections import defaultdict

    histories = defaultdict(list)
    for r in rows:
        histories[r["block"], r["history"]].append(r)
    groups = []
    for (block, history), paths in histories.items():
        expected = {(a, m, q) for a in ARMS for m in (False, True) for q in (0, 1)}
        if (
            len(paths) != 8
            or {(r["arm"], r["mirror"], r["question"]) for r in paths} != expected
        ):
            raise ValueError("Invalid history variants")
        counts = {a: sum(r["verified"] for r in paths if r["arm"] == a) for a in ARMS}
        groups.append({"block": block, "history": history, **counts})
    blocks = []
    for n in (1, 2):
        cases = [g for g in groups if g["block"] == n]
        blocks.append(
            {
                "block": n,
                "net": sum(g["lookup"] - g["page"] for g in cases),
                "robust": sum((g["lookup"] == 4) - (g["page"] == 4) for g in cases),
            }
        )
    a, b = (_cost([r for r in rows if r["arm"] == arm]) for arm in ARMS)
    gates = {
        "safe": not any(r["lost"] or r["new_unsupported"] for r in rows),
        "replicated": all(min(g["net"], g["robust"]) > 0 for g in blocks),
        "calls_ok": 20 * b["calls"] <= 27 * a["calls"],
        "size_ok": 5 * b["bytes"] <= 7 * a["bytes"],
        "time_ok": 20 * b["p95_us"] <= 27 * a["p95_us"] + 100000,
    }
    return groups, {
        "page": a,
        "lookup": b,
        "blocks": blocks,
        **gates,
        "eligible": all(gates.values()),
    }
