"""Offline-only source visibility and per-cell outcomes after adjudication."""

import argparse
import csv
import sys
from collections import defaultdict
from contextlib import ExitStack
from datetime import UTC, datetime, timedelta
from pathlib import Path

if __name__ == "__main__":
    sys.path.insert(0, str(Path(__file__).resolve().parent))

from local_judge import LocalJudge, local_backend
from pilot import UPSTREAM
from raw_history import inspect_history, open_read_only
from release import sha, verify
from study import cells, isolated_env
from study_diagnostics import action_counts, replay_queries, search_selector
from study_grade import evaluate_trace, grade, read


def replay_arms(plan, binary_hash):
    """Only reopen queries that came from the supplied original executable."""
    if plan["contrast"] == "server":
        matched = {
            arm for arm, value in plan["servers"].items() if value == binary_hash
        }
        if len(matched) == 1:
            return matched
    elif plan["server"] == binary_hash:
        return set(plan["prompts"]) - {"empty"}
    raise ValueError("Replay requires the original server binary")


def before_action(messages, calls, checked_tools):
    """Return received results before the first request for a checked action."""
    replies = (m["tool_call_id"] for m in messages if m["role"] == "tool")
    checked = {
        key
        for key, call in zip(replies, calls, strict=True)
        if call["tool"] in checked_tools
    }
    received = 0
    for message in messages:
        if any(c["id"] in checked for c in message.get("tool_calls", [])):
            return calls[:received]
        received += message["role"] == "tool"
    return None


def exposure(calls, mapping, texts, origins, anchor):
    """Count evidence returned, without assuming that a fragment entails a fact."""
    spans = defaultdict(list)
    previews = set()
    reads = failed = empty = dated = 0
    queries = digit_queries = empty_digit_queries = 0
    hint_queries = constrained_hint_queries = 0
    overview = addressed = continued = partial = pinned = 0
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
        args = call["args"]
        overview += args.get("detail") == "overview"
        addressed += "ids" in args
        continued += "cursor" in args
        partial += args.get("include_partial") is True
        pinned += "snapshot" in args
        selector = search_selector(args)
        if selector:
            queries += 1
            hint_queries += "hints" in selector
            constrained_hint_queries += "hints" in selector and "query" in selector
            if any(c.isdigit() for value in selector.values() for c in value):
                digit_queries += 1
                empty_digit_queries += not body["items"]
        primary = body["items"]
        for pos, item in enumerate(primary + body.get("other_matches", [])):
            if item.get("status") == "unavailable":
                continue
            key = mapping.get(item["id"])
            extra = pos >= len(primary)
            default = body["source_offset"] if pos == 0 and not extra else 0
            start = item.get("preview_offset", default)
            text = item["content"]
            if (
                key not in texts
                or not isinstance(text, str)
                or not text
                or type(start) is not int
                or start < 0
                or not texts[key].startswith(text, start)
            ):
                raise ValueError("Unverified source or fragment")
            if extra:
                previews.add(key)
            else:
                spans[key].append((start, start + len(text)))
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
        "queries": queries,
        "hint_queries": hint_queries,
        "constrained_hint_queries": constrained_hint_queries,
        "overview_reads": overview,
        "id_reads": addressed,
        "cursor_reads": continued,
        "partial_queries": partial,
        "snapshot_reads": pinned,
        "digit_queries": digit_queries,
        "empty_digit_queries": empty_digit_queries,
        "distinct_sources": len(spans),
        "facts_with_previews": sum(
            not targets.isdisjoint(spans) or not targets.isdisjoint(previews)
            for targets in origins
        ),
        "facts_with_source": sum(not targets.isdisjoint(spans) for targets in origins),
        "facts_with_full_source": sum(
            not targets.isdisjoint(complete) for targets in origins
        ),
    }


def rows(
    out,
    stores,
    plan,
    report,
    releases,
    *,
    servers=None,
    arms=None,
    candidate_detail=None,
    candidate_stages=False,
):
    from harness.runner import digest
    from harness.submission import check_messages

    histories = {}
    bounds = {}
    for name, identity in plan["histories"].items():
        source = stores / name
        sessions = releases[name]["sessions"]
        if candidate_stages:
            days = [
                datetime.fromisoformat(x["narrative_date"]).astimezone(UTC).date()
                for x in sessions
            ]
            bounds[name] = (min(days), max(days) + timedelta(days=1))
        mapping = read(source / "mapping.json")
        info = inspect_history(source, sessions)
        if (
            digest(info) != identity["identity"]
            or digest(mapping) != info["mapping"]
            or sha(source / "freeze.json") != identity["freeze_sha256"]
        ):
            raise ValueError("Wrong source mapping or store")
        histories[name] = (
            mapping,
            {row["id"]: row["messages"][0] for row in sessions},
            info["inventory"],
        )
    tasks = {
        (n, str(t["id"]).zfill(3)): t for n, r in releases.items() for t in r["tests"]
    }
    for label, name, key, arm in cells(plan):
        case = report["cases"][label]
        task = tasks[name, key]
        mapping, texts, inventory = histories[name]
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
            details = evaluate_trace(task, evidence["row"]["app_calls"])["details"]
            if [d["ok"] for d in details] != [c["passed"] for c in case["checks"]]:
                raise ValueError("Diagnostic replay differs from the verified grade")
            result.update(
                passed=int(case["passed"]),
                checks_passed=sum(c["passed"] for c in case["checks"]),
                app_calls=case["app_calls"],
                unfollowed_pages=case["trace"]["unfollowed_pages"],
                **action_counts(details),
                **exposure(
                    calls, mapping, texts, origins, task["narrative_anchor_date"]
                ),
            )
            checked_tools = {
                d["assertion"]["tool"]
                for d in details
                if d["assertion"].get("action_id") is not None
            }
            prior = before_action(evidence["row"]["messages"], calls, checked_tools)
            result["checked_action_requested"] = int(prior is not None)
            if prior is not None:
                early = exposure(
                    prior, mapping, texts, origins, task["narrative_anchor_date"]
                )
                for key in (
                    "reads",
                    "queries",
                    "hint_queries",
                    "constrained_hint_queries",
                    "facts_with_source",
                    "facts_with_previews",
                    "facts_with_full_source",
                ):
                    result[f"prior_{key}"] = early[key]
            if servers is not None and arm in arms:
                original, candidate = servers(name, inventory)
                result.update(
                    replay_queries(
                        original,
                        candidate,
                        calls,
                        mapping,
                        origins,
                        candidate_detail=candidate_detail,
                        candidate_stages=candidate_stages,
                        observation_days=bounds.get(name),
                    )
                )
        yield result


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--stores", type=Path, required=True)
    parser.add_argument(
        "--replay-binary",
        type=Path,
        help="Reopen queries on the original server and follow cursors",
    )
    parser.add_argument(
        "--candidate-binary",
        type=Path,
        help="Also compare the first page from a different server",
    )
    parser.add_argument(
        "--candidate-detail",
        choices=("brief", "standard", "full", "overview"),
        help="Override only the candidate's first-page detail during offline replay",
    )
    parser.add_argument(
        "--candidate-stages",
        action="store_true",
        help="Diagnose selection, expansion and isolated first-word probes offline",
    )
    args = parser.parse_args()
    if args.candidate_stages and not args.candidate_binary:
        parser.error("--candidate-stages requires --candidate-binary")
    if args.candidate_detail and not args.candidate_binary:
        parser.error("--candidate-detail requires --candidate-binary")
    if args.candidate_binary and not args.replay_binary:
        parser.error("--candidate-binary requires --replay-binary")
    isolated_env()
    releases = verify(UPSTREAM)
    out = args.output.resolve(strict=True)
    if not (out / "grades.json").is_file():
        raise ValueError("Grade and close the study first")
    plan = read(out / "schedule.json")
    arms = replay_arms(plan, sha(args.replay_binary)) if args.replay_binary else set()
    judge = LocalJudge(out / "judge", plan["max_responses"], None, None, paid=False)
    with local_backend(judge):
        from harness.runner import run_lock

        with run_lock(out), ExitStack() as stack:
            if (
                read(out / "schedule.json") != plan
                or not (out / "grades.json").is_file()
            ):
                raise ValueError("Changed study")
            attempts = read(out / "attempts.json")
            report = grade(out, plan, attempts, releases, judge)
            opened = {}

            def servers(name, inventory):
                if name not in opened:
                    base = (args.stores / name / "store/db").resolve(strict=True)
                    opened[name] = tuple(
                        stack.enter_context(
                            open_read_only(path.resolve(strict=True), base, inventory)
                        )
                        if path
                        else None
                        for path in (args.replay_binary, args.candidate_binary)
                    )
                return opened[name]

            results = list(
                rows(
                    out,
                    args.stores,
                    plan,
                    report,
                    releases,
                    servers=servers if args.replay_binary else None,
                    arms=arms,
                    candidate_detail=args.candidate_detail,
                    candidate_stages=args.candidate_stages,
                )
            )
    columns = dict.fromkeys(k for result in results for k in result)
    writer = csv.DictWriter(sys.stdout, fieldnames=columns, lineterminator="\n")
    writer.writeheader()
    writer.writerows(results)


if __name__ == "__main__":
    main()
