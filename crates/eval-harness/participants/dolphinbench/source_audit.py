"""Prepare private retrospective evidence for two independent readers."""

import argparse
import csv
import hashlib
import json
import re
from collections import defaultdict
from pathlib import Path

from raw_history import inspect_history
from release import PIN, sha, verify
from replay_evidence import applied_window, verified_fragments
from study_diagnostics import search_selector
from study_reads import exposure


def _key(row):
    return row["persona"], row["task"]


def _rank(key):
    return hashlib.sha256(":".join((PIN["commit"], *key)).encode()).digest()


def _index(rows):
    result = {_key(row): row for row in rows}
    if len(result) != len(rows):
        raise ValueError("Duplicate case")
    return result


def select_cases(tables):
    """Stratify failures at the first required effect and match without replacement."""
    tasks = _index(tables["tasks"])
    routes = _index(tables["routes"])
    gaps = _index(tables["effect"])
    complete = _index(tables["observations"])
    effects = defaultdict(list)
    for action in tables["actions"]:
        if action["kind"] == "effect":
            effects[_key(action)].append(action["tool"])

    groups = {name: [] for name in ("routing", "zero", "partial", "full")}
    controls = set()
    for key in sorted(tasks, key=_rank):
        row = tasks[key]
        if int(row["facts"]) < 2 or row["shared_source"] != "0" or not row["passed"]:
            continue
        if not effects[key]:
            raise ValueError("No required effect")
        if row["passed"] == "1":
            controls.add(key)
            continue
        if row["passed"] != "0" or sum(key in s for s in (routes, gaps, complete)) != 1:
            raise ValueError("Unclassified or overlapping failure")
        if key in routes:
            group = "routing"
        elif key in gaps:
            seen = int(gaps[key]["seen"])
            if not 0 <= seen < int(row["facts"]):
                raise ValueError("Expected incomplete links")
            group = "zero" if not seen else "partial"
        elif complete[key]["full"] == row["facts"]:
            group = "full"
        else:
            raise ValueError("Expected complete messages")
        groups[group].append(key)

    if min(map(len, groups.values())) < 6 or len(controls) < 6:
        raise ValueError("Insufficient sampling pool")
    sample = {
        key: {"group": group} for group, keys in groups.items() for key in keys[:6]
    }
    anchors = {keys[0] for keys in groups.values()}
    anchors.update(sorted(sample.keys() - anchors, key=_rank)[:2])

    def distance(anchor, key):
        return (
            anchor[0] != key[0],
            set(effects[anchor]) != set(effects[key]),
            abs(int(tasks[anchor]["facts"]) - int(tasks[key]["facts"])),
            abs(len(effects[anchor]) - len(effects[key])),
            _rank(key),
        )

    for anchor in sorted(anchors, key=_rank):
        match = min(controls, key=lambda key: distance(anchor, key))
        sample[match] = {"group": "control", "anchor": anchor}
        controls.remove(match)
    return sample


def _words(text):
    return set(re.findall(r"\w{4,}", text.casefold()))


def verify_access(rows, calls, listed, anchor):
    """Require the existing direct-read control at every eligible search."""
    searches = [
        i
        for i, c in enumerate(calls, 1)
        if c["tool"] == "recall"
        and search_selector(c["args"])
        and not c["result"].get("isError")
    ]
    if sorted(int(r["order"]) for r in rows) != [0, *searches]:
        raise ValueError("Incomplete scope probes")
    for row in rows:
        order = int(row["order"])
        reply = calls[order - 1]["result"] if order else {"valid_at": anchor}
        if int(row["filtered"]) != bool(applied_window(reply)) or int(
            row["same_day"]
        ) != (reply["valid_at"][:10] == anchor):
            raise ValueError("Inconsistent scope probe")
        if not (
            int(row["listed_sources"])
            == int(row["stored_sources"])
            == int(row["readable_sources"])
            == len(listed)
        ):
            raise ValueError("Incomplete access, inspect separately")


def checkpoints(calls, required, mapping, history, origins, anchor):
    """Measure primary evidence before each proposal, excluding its own reply."""
    texts = {key: pair[1] for key, pair in history.items()}
    first = None
    boundaries = []
    for pos, call in enumerate(calls):
        kind = required.get(call["tool"])
        if not kind or (first is not None and kind != "effect"):
            continue
        if first is None:
            first = pos + 1
        stats = exposure(calls[:pos], mapping, texts, origins, anchor)
        boundaries.append(
            {
                "step": pos + 1,
                "reads": stats["reads"],
                "linked": stats["facts_with_source"],
                "full": stats["facts_with_full_source"],
            }
        )
    return {"first": first, "boundaries": boundaries}


def review_packet(request, calls, final, tools, history, mapping, listed, salt):
    """Keep proposals and replies in order. Separate hindsight from visible text."""
    texts = {key: pair[1] for key, pair in history.items()}
    wanted = set(listed)
    steps = []
    for call in calls:
        tool, args, reply = call["tool"], call["args"], call["result"]
        if tool != "recall":
            steps.append({"tool": tool, "args": args, "reply": reply})
            continue
        step = {
            "tool": tool,
            "args": {
                k: True if k in ("snapshot", "cursor") else v for k, v in args.items()
            },
        }
        steps.append(step)
        if reply.get("isError"):
            step["error"] = reply["structuredContent"]["code"]
            continue
        fragments = verified_fragments(
            reply, mapping, texts, allow_unavailable="ids" in args or "cursor" in args
        )
        step.update(
            valid_at=reply["valid_at"],
            known_at=reply["known_at"],
            window=reply.get("window"),
            more=bool(reply.get("cursor")),
            spans=[
                [k, start, end, "preview" if extra else "primary"]
                for k, start, end, extra in fragments
            ],
        )
        wanted.update(k for k, *_ in fragments)

    # Mix in additional history without using action text or grade information.
    terms = _words(request)
    others = sorted(
        texts.keys() - wanted, key=lambda k: (-len(terms & _words(texts[k])), k)
    )
    wanted.update(others[:4])
    ordered = sorted(
        wanted, key=lambda k: hashlib.sha256(f"{salt}:{k}".encode()).digest()
    )
    aliases = {key: f"S{i:02}" for i, key in enumerate(ordered, 1)}
    for step in steps:
        if step["tool"] == "recall" and "ids" in step["args"]:
            step["args"]["ids"] = [
                aliases.get(mapping.get(identity), "unavailable")
                for identity in step["args"]["ids"]
            ]
        for span in step.get("spans", []):
            span[0] = aliases[span[0]]
    return {
        "request": request,
        "tools": tools,
        "steps": steps,
        "final": final,
        "sources": {aliases[k]: history[k] for k in ordered},
    }


def _read_tables(folder):
    tables = {}
    for name in ("tasks", "actions", "observations", "routes", "effect", "visibility"):
        with (folder / f"{name}.csv").open(newline="") as stream:
            tables[name] = list(csv.DictReader(stream))
    return tables


def _validate_group(row):
    if row["group"] == "control":
        return
    boundary = next((b for b in row["boundaries"] if b["step"] in row["effects"]), None)
    if boundary is None or boundary["reads"] == 0:
        group = "routing"
    elif boundary["linked"] == 0:
        group = "zero"
    elif boundary["linked"] < row["facts"]:
        group = "partial"
    elif boundary["full"] == row["facts"]:
        group = "full"
    else:
        raise ValueError("Full passage coverage unverified")
    if group != row["group"]:
        raise ValueError("Sampling group differs from transcript")


def prepare(release, archive, stores, tables, output):
    """Use a trusted closed study. Never start the server, actor or grader."""
    data = verify(release)
    from harness.runner import digest
    from harness.submission import check_messages, load_json

    plan = load_json((archive / "schedule.json").read_bytes())
    grades = load_json((archive / "grades.json").read_bytes())
    if plan["release"] != PIN["commit"] or grades["schedule_sha256"] != sha(
        archive / "schedule.json"
    ):
        raise ValueError("Wrong schedule")
    histories = {}
    for name, run in plan["histories"].items():
        store = stores / name
        sessions = data[name]["sessions"]
        info = inspect_history(store, sessions)
        if (
            digest(info) != run["identity"]
            or sha(store / "freeze.json") != run["freeze_sha256"]
        ):
            raise ValueError("Wrong store")
        histories[name] = (
            {s["id"]: (s["narrative_date"], s["messages"][0]) for s in sessions},
            load_json((store / "mapping.json").read_bytes()),
        )

    tests = {
        (name, str(t["id"]).zfill(3)): t for name, d in data.items() for t in d["tests"]
    }
    sample = select_cases(tables)
    cases = {}
    packets = {}
    order = sorted(sample, key=lambda k: _rank(("masked", *k)))
    for i, key in enumerate(order, 1):
        name, number = key
        code = f"P{i:02}"
        task = tests[key]
        history, mapping = histories[name]
        label = f"{name}-{number}/history"
        case = grades["cases"][label]
        evidence = load_json(
            (archive / label / "tests" / name / f"{number}.json").read_bytes()
        )
        if (
            digest(evidence) != case["evidence"]
            or case["status"] != "complete"
            or case["passed"] != (sample[key]["group"] == "control")
        ):
            raise ValueError("Evidence or sample differs from closed grade")
        messages = evidence["row"]["messages"]
        calls = check_messages(messages, label)
        tools = [t["name"] for t in evidence["settings"]["tools"]]
        actions = [r for r in tables["actions"] if _key(r) == key]
        required = {r["tool"]: r["kind"] for r in actions}
        expected = [
            c["tool"]
            for c in task["grade"]["config"]["assertions"]
            if c.get("action_id") is not None
        ]
        if set(expected) != set(required):
            raise ValueError("Required tools differ from recorded actions")
        origins = [
            set(data[name]["facts"][k]["source_session_ids"])
            for k in task["load_bearing_facts"]
        ]
        listed = set.union(*origins)
        if len(origins) < 2 or set.intersection(*origins):
            raise ValueError("Expected a multi-source case")
        if not listed <= set(mapping.values()):
            raise ValueError("Unstored source")
        probes = [r for r in tables["visibility"] if _key(r) == key]
        verify_access(probes, calls, listed, task["narrative_anchor_date"])
        timing = checkpoints(
            calls, required, mapping, history, origins, task["narrative_anchor_date"]
        )
        packets[code] = review_packet(
            messages[0]["content"],
            calls,
            messages[-1].get("content"),
            tools,
            history,
            mapping,
            listed,
            code,
        )
        cases[code] = {
            "key": key,
            **sample[key],
            **timing,
            "facts": len(origins),
            "stored": len(listed),
            "probes": len(probes),
            "effects": [
                j for j, c in enumerate(calls, 1) if required.get(c["tool"]) == "effect"
            ],
            "available": set(required) <= set(tools),
            "digest": digest(packets[code]),
        }
        _validate_group(cases[code])

    output.mkdir(mode=0o700, parents=True, exist_ok=False)
    folder = output / "packets"
    folder.mkdir()
    for code, packet in packets.items():
        (folder / f"{code}.json").write_text(
            json.dumps(packet, ensure_ascii=False) + "\n"
        )
    (output / "key.json").write_text(json.dumps(cases, indent=2) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("release", "archive", "stores", "tables", "output"):
        parser.add_argument(f"--{name}", type=Path, required=True)
    args = parser.parse_args()
    prepare(
        args.release, args.archive, args.stores, _read_tables(args.tables), args.output
    )
