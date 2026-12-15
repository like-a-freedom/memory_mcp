"""Offline-only source visibility and per-cell outcomes after adjudication."""

import argparse
import csv
import sys
from collections import defaultdict
from datetime import datetime
from pathlib import Path

if __name__ == "__main__":
    sys.path.insert(0, str(Path(__file__).resolve().parent))

from local_judge import LocalJudge, local_backend
from pilot import UPSTREAM
from raw_history import inspect_history
from release import sha, verify
from study import cells, isolated_env
from study_grade import grade, read


def exposure(calls, mapping, texts, origins, anchor):
    """Count evidence returned, without assuming that a fragment entails a fact."""
    spans = defaultdict(list)
    reads = failed = empty = dated = 0
    for call in calls:
        if call["tool"] != "recall":
            continue
        reads += 1
        body = call["result"]
        if body.get("isError"):
            failed += 1
            continue
        dated += datetime.fromisoformat(body["valid_at"]).date().isoformat() == anchor
        empty += not body["items"]
        for pos, item in enumerate(body["items"]):
            if item.get("status") == "unavailable":
                continue
            key = mapping.get(item["id"])
            start = body["source_offset"] if pos == 0 else 0
            text = item["content"]
            end = start + len(text)
            if (
                key not in texts
                or not text
                or type(start) is not int
                or start < 0
                or texts[key][start:end] != text
            ):
                raise ValueError("Unverified source or fragment")
            spans[key].append((start, end))
    complete = set()
    for key, parts in spans.items():
        until = 0
        for start, end in sorted(parts):
            if start > until:
                break
            until = max(until, end)
        if until == len(texts[key]):
            complete.add(key)
    return {
        "reads": reads,
        "empty_reads": empty,
        "failed_reads": failed,
        "anchor_date_reads": dated,
        "distinct_sources": len(spans),
        "facts_with_source": sum(not targets.isdisjoint(spans) for targets in origins),
        "facts_with_full_source": sum(
            not targets.isdisjoint(complete) for targets in origins
        ),
    }


def rows(out, stores, plan, report, releases):
    from harness.runner import digest
    from harness.submission import check_messages

    histories = {}
    for name, identity in plan["histories"].items():
        source = stores / name
        sessions = releases[name]["sessions"]
        mapping = read(source / "mapping.json")
        info = inspect_history(source, sessions)
        if (
            digest(info) != identity["identity"]
            or digest(mapping) != info["mapping"]
            or sha(source / "freeze.json") != identity["freeze_sha256"]
        ):
            raise ValueError("Wrong source mapping or store")
        histories[name] = (mapping, {row["id"]: row["messages"][0] for row in sessions})
    tasks = {
        (n, str(t["id"]).zfill(3)): t for n, r in releases.items() for t in r["tests"]
    }
    for label, name, key, arm in cells(plan):
        case = report["cases"][label]
        task = tasks[name, key]
        mapping, texts = histories[name]
        origins = [
            set(releases[name]["facts"][k]["source_session_ids"])
            for k in task["load_bearing_facts"]
        ]
        result = {
            "persona": name,
            "task": key,
            "arm": arm,
            "status": case["status"],
            "reason": case.get("reason", ""),
            "facts": len(origins),
            "checks": len(task["grade"]["config"]["assertions"]),
            "responses_or_reserved": case.get("turns", case.get("reserved", 0)),
        }
        if case["status"] == "complete":
            evidence = read(out / label / "tests" / name / f"{key}.json")
            if digest(evidence) != case["evidence"]:
                raise ValueError("Changed evidence")
            calls = check_messages(evidence["row"]["messages"], label)
            result.update(
                passed=int(case["passed"]),
                checks_passed=sum(c["passed"] for c in case["checks"]),
                app_calls=case["app_calls"],
                **exposure(
                    calls, mapping, texts, origins, task["narrative_anchor_date"]
                ),
            )
        yield result


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--stores", type=Path, required=True)
    args = parser.parse_args()
    isolated_env()
    releases = verify(UPSTREAM)
    out = args.output.resolve(strict=True)
    if not (out / "grades.json").is_file():
        raise ValueError("Grade and close the study first")
    plan = read(out / "schedule.json")
    judge = LocalJudge(out / "judge", plan["max_responses"], None, None, paid=False)
    with local_backend(judge):
        from harness.runner import run_lock

        with run_lock(out):
            if (
                read(out / "schedule.json") != plan
                or not (out / "grades.json").is_file()
            ):
                raise ValueError("Changed study")
            attempts = read(out / "attempts.json")
            report = grade(out, plan, attempts, releases, judge)
            results = list(rows(out, args.stores, plan, report, releases))
    columns = dict.fromkeys(k for result in results for k in result)
    writer = csv.DictWriter(sys.stdout, fieldnames=columns, lineterminator="\n")
    writer.writeheader()
    writer.writerows(results)


if __name__ == "__main__":
    main()
