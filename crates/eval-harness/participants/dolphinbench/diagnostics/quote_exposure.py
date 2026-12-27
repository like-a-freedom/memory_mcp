"""Screen saved recall requests for quote exposure without running or grading tasks."""

import argparse
import hashlib
import json
import re
import unicodedata
from collections import Counter, defaultdict
from pathlib import Path


def pinned(path, expected):
    data = path.read_bytes()
    if hashlib.sha256(data).hexdigest() != expected:
        raise ValueError(f"{path.name} digest mismatch")
    return json.loads(data)


STYLES = {"straight": '"', "curly": "“”", "guillemet": "«»"}
QUOTES = "".join(STYLES.values())


def markers(args):
    flags = {"recall"}
    fields = [field for field in ("query", "hints") if field in args]
    if bool(fields) + ("cursor" in args) + ("ids" in args) != 1:
        raise ValueError("Unrecognized recall selector")
    if not fields:
        flags.add("cursor" if "cursor" in args else "ids")
        return flags
    flags.add("both" if len(fields) == 2 else fields[0])
    for field in fields:
        text = args[field]
        if not isinstance(text, str):
            raise TypeError("Non-text search selector")
        for style, marks in STYLES.items():
            if any(mark in text for mark in marks):
                flags.update(("marked", field + "." + style))
        folded = unicodedata.normalize("NFKC", text)
        if any(folded.count(mark) > text.count(mark) for mark in QUOTES):
            flags.update(("marked", field + ".compatibility"))
    # Even include_partial=false allows descriptive search on a strict miss.
    # With hints the client takes a separate path, including strict hints.
    if args.get("include_partial") is True:
        flags.add("expansion")
    if "marked" in flags and fields == ["query"]:
        flags.add("fallback_candidate")
        if "expansion" in flags:
            flags.add("marked_expansion")
    return flags


def totals():
    return {"calls": Counter(), "tasks": Counter()}


def summarize(groups):
    summary = totals()
    histories = Counter()
    for group in groups.values():
        summary["calls"].update(group["calls"])
        summary["tasks"].update(group["tasks"])
        histories.update(group["tasks"].keys())
    return {**summary, "histories": histories, "by_history": dict(groups)}


def attempt_flags(attempt, journal, calls, limit):
    if len(calls) > limit - 1:
        raise ValueError("Exceeded the scheduled tool budget")
    flags = {"assigned"}
    if attempt["status"] == "executed":
        if (
            journal.get("completed") is not True
            or [c["tool"] for c in calls] != attempt["tools"]
        ):
            raise ValueError("Tool sequence mismatch")
    elif attempt["status"] == "incomplete" and not journal.get("completed"):
        reason = attempt["reason"]
        if reason == "tool_limit" and len(calls) != limit - 1:
            raise ValueError("Incomplete tool journal")
        if reason not in ("tool_limit", "uncertain"):
            raise ValueError("Unknown interruption")
        flags.update(("incomplete", reason))
    else:
        raise ValueError("Unsettled attempt")
    return flags


def inventory(root, plan, attempts):
    rows = {}
    seen = set()
    for row in plan["schedule"]:
        persona, task = row["task"]
        if (persona, task) in seen or not row["order"]:
            raise ValueError("Invalid task inventory")
        seen.add((persona, task))
        for arm in row["order"]:
            if not all(
                re.fullmatch(r"[a-zA-Z0-9_]+", item) for item in (persona, task, arm)
            ):
                raise ValueError("Invalid assignment label")
            label = f"{persona}-{task}/{arm}"
            path = root / label / "private" / persona / task / "native.json"
            if label in rows:
                raise ValueError("Duplicate arm in inventory")
            rows[label] = (persona, arm, path)
    if (
        not seen
        or sorted(seen) != sorted(map(tuple, plan["tasks"]))
        or rows.keys() != attempts.keys()
        or {path for _, _, path in rows.values()}
        != set(root.glob("*/*/private/*/*/native.json"))
    ):
        raise ValueError("Schedule, ledger and journal inventory disagree")
    return rows


def audit(root, schedule_sha256, attempts_sha256, requests_sha256=None):
    plan = pinned(root / "schedule.json", schedule_sha256)
    attempts = pinned(root / "attempts.json", attempts_sha256)
    arms = defaultdict(lambda: defaultdict(totals))
    digest = hashlib.sha256()
    for label, (persona, arm, path) in inventory(root, plan, attempts).items():
        journal = json.loads(path.read_bytes())
        calls = [e["call"] for e in journal["events"] if "call" in e]
        flags = attempt_flags(attempts[label], journal, calls, plan["limit"])
        # Pin the order of every tool, but only the arguments of memory reads.
        requests = [
            (c["tool"], c["arguments"] if c["tool"] == "recall" else None)
            for c in calls
        ]
        digest.update(
            json.dumps([label, requests], sort_keys=True, allow_nan=False).encode()
            + b"\n"
        )
        counts = Counter()
        for call in calls:
            counts["all"] += 1
            if call["tool"] == "recall":
                counts.update(markers(call["arguments"]))
        flags.update(counts)
        if flags.intersection({"marked", "incomplete"}):
            flags.add("ceiling")
        group = arms[arm][persona]
        group["calls"].update(counts)
        group["tasks"].update(flags)
    if requests_sha256 is not None and digest.hexdigest() != requests_sha256:
        raise ValueError("Request digest mismatch")
    return {
        "requests_sha256": digest.hexdigest(),
        "arms": {arm: summarize(groups) for arm, groups in arms.items()},
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--schedule-sha256", required=True)
    parser.add_argument("--attempts-sha256", required=True)
    parser.add_argument(
        "--requests-sha256", help="Verify a previously measured request stream"
    )
    try:
        report = audit(**vars(parser.parse_args()))
    except (OSError, ValueError, TypeError, KeyError) as error:
        parser.error(f"Cannot verify frozen inputs ({type(error).__name__})")
    print(json.dumps(report, indent=2, sort_keys=True))
