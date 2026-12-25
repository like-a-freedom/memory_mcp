"""Offline-only source visibility and per-cell outcomes after adjudication."""

import argparse
import csv
import sys
from contextlib import ExitStack
from datetime import UTC, datetime, timedelta
from pathlib import Path

if __name__ == "__main__":
    sys.path.insert(0, str(Path(__file__).resolve().parent))

from local_judge import LocalJudge, local_backend
from pilot import UPSTREAM
from raw_history import inspect_history, open_read_only
from release import sha, verify
from replay_evidence import replay_binary
from study import cells, isolated_env
from study_diagnostics import (
    DEFAULT_WINDOW_PAGES,
    action_counts,
    check_counts,
    check_rows,
    replay_queries,
    visibility_rows,
)
from study_grade import evaluate_trace, grade, judge_model, read
from study_reads import continuation_rows, exposure, opening_rows, read_rows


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


def annotations(origins, stored):
    """Describe listed source overlap without assuming any passage suffices."""
    listed = set().union(*origins)
    return {
        "listed_sources": len(listed),
        "stored_listed_sources": len(listed & stored),
        "facts_with_stored_source": sum(not ids.isdisjoint(stored) for ids in origins),
        "shared_source": int(bool(origins and set.intersection(*origins))),
    }


def rows(
    out,
    stores,
    plan,
    report,
    releases,
    *,
    votes,
    servers=None,
    arms=None,
    candidate_detail=None,
    candidate_stages=False,
    window_page_budget=DEFAULT_WINDOW_PAGES,
    replay_before_action=False,
    probe_openings=False,
    probe_continuations=False,
    probe_visibility=False,
    by_read=False,
    by_check=False,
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
            set(mapping.values()),
            {row["id"]: row["messages"][0] for row in sessions},
            info["inventory"],
        )
    tasks = {
        (n, str(t["id"]).zfill(3)): t for n, r in releases.items() for t in r["tests"]
    }
    probe = continuation_rows if probe_continuations else opening_rows
    probing = probe_openings or probe_continuations
    for label, name, key, arm in cells(plan):
        case = report["cases"][label]
        if (by_read or by_check or probing) and case["status"] != "complete":
            continue
        task = tasks[name, key]
        checks = task["grade"]["config"]["assertions"]
        tools = {
            c["action_id"]: c["tool"] for c in checks if c.get("action_id") is not None
        }
        mapping, stored, texts, inventory = histories[name]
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
            **annotations(origins, stored),
            "checks": len(checks),
            "required_actions": len(tools),
            "required_tools": " ".join(tools.values()),
            "semantic_checks": sum(c["type"] == "field_llm_judge" for c in checks),
            "responses_or_reserved": case.get("turns", case.get("reserved", 0)),
        }
        calls, prior = [], None
        if case["status"] == "complete":
            evidence = read(out / label / "tests" / name / f"{key}.json")
            if digest(evidence) != case["evidence"]:
                raise ValueError("Changed evidence")
            calls = check_messages(evidence["row"]["messages"], label)
            prior = before_action(
                evidence["row"]["messages"], calls, set(tools.values())
            )
        if probe_visibility:
            if arm != "empty":
                _, server = servers(name, inventory)
                for event in visibility_rows(
                    server,
                    calls,
                    mapping,
                    texts,
                    origins,
                    task["narrative_anchor_date"],
                    prior=prior,
                ):
                    yield {"persona": name, "task": key, "arm": arm, **event}
            continue
        if case["status"] == "complete":
            if probing:
                if prior:
                    _, server = servers(name, inventory)
                    for event in probe(
                        server,
                        prior,
                        mapping,
                        texts,
                        origins,
                        task["narrative_anchor_date"],
                    ):
                        yield {"persona": name, "task": key, "arm": arm, **event}
                continue
            if by_read:
                for event in read_rows(
                    calls,
                    mapping,
                    texts,
                    origins,
                    task["narrative_anchor_date"],
                    prior=prior,
                ):
                    yield {"persona": name, "task": key, "arm": arm, **event}
                continue
            details = evaluate_trace(task, evidence["row"]["app_calls"])["details"]
            if [d["ok"] for d in details] != [c["passed"] for c in case["checks"]]:
                raise ValueError("Diagnostic replay differs from the verified grade")
            if by_check:
                for event in check_rows(
                    details,
                    case["judge_requests"],
                    votes,
                    evidence["row"]["app_calls"],
                    offered={tool["name"] for tool in evidence["settings"]["tools"]},
                ):
                    yield {"persona": name, "task": key, "arm": arm, **event}
                continue
            result.update(
                passed=int(case["passed"]),
                checks_passed=sum(c["passed"] for c in case["checks"]),
                app_calls=case["app_calls"],
                unfollowed_pages=case["trace"]["unfollowed_pages"],
                **action_counts(details),
                **check_counts(
                    details, case["judge_requests"], votes, evidence["row"]["app_calls"]
                ),
                **exposure(
                    calls, mapping, texts, origins, task["narrative_anchor_date"]
                ),
            )
            result["checked_action_requested"] = int(prior is not None)
            if prior is not None:
                early = exposure(
                    prior, mapping, texts, origins, task["narrative_anchor_date"]
                )
                result.update((f"prior_{key}", value) for key, value in early.items())
            selected = prior if replay_before_action else calls
            if servers is not None and arm in arms and selected is not None:
                original, candidate = servers(name, inventory)
                result.update(
                    replay_queries(
                        original,
                        candidate,
                        selected,
                        mapping,
                        origins,
                        texts=texts,
                        candidate_detail=candidate_detail,
                        candidate_stages=candidate_stages,
                        observation_days=bounds.get(name),
                        window_page_budget=window_page_budget,
                    )
                )
        yield result


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--stores", type=Path, required=True)
    detail = parser.add_mutually_exclusive_group()
    detail.add_argument(
        "--by-read",
        action="store_true",
        help="Emit one row per recorded recall in graded tasks without text or identifiers",
    )
    detail.add_argument(
        "--by-check",
        action="store_true",
        help="Emit one row per check in graded tasks without field values or criteria",
    )
    detail.add_argument(
        "--probe-openings",
        type=Path,
        metavar="BINARY",
        help="Compare overview, optional clues and one cursor on first pre-action query openings",
    )
    detail.add_argument(
        "--probe-continuations",
        type=Path,
        metavar="BINARY",
        help="Take one extra page on each unfinished pre-action search",
    )
    detail.add_argument(
        "--probe-visibility",
        type=Path,
        metavar="BINARY",
        help="Read listed sources by ID at each task date and successful search scope",
    )
    detail.add_argument(
        "--replay-binary",
        type=Path,
        help="Reopen queries on the original server and follow cursors",
    )
    parser.add_argument(
        "--replay-before-action",
        action="store_true",
        help="Replay only search replies received before the first request for a checked action",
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
    parser.add_argument(
        "--window-page-budget",
        type=int,
        help=f"Maximum pages per query for the offline time partition probe (default {DEFAULT_WINDOW_PAGES})",
    )
    args = parser.parse_args()
    if args.replay_before_action and not args.replay_binary:
        parser.error("--replay-before-action requires --replay-binary")
    if args.window_page_budget is not None:
        if not args.candidate_stages:
            parser.error("--window-page-budget requires --candidate-stages")
        if args.window_page_budget < 1:
            parser.error("--window-page-budget must be positive")
    if args.candidate_stages and not args.candidate_binary:
        parser.error("--candidate-stages requires --candidate-binary")
    if args.candidate_detail and not args.candidate_binary:
        parser.error("--candidate-detail requires --candidate-binary")
    if args.candidate_binary and not args.replay_binary:
        parser.error("--candidate-binary requires --replay-binary")
    candidate = (
        args.candidate_binary
        or args.probe_openings
        or args.probe_continuations
        or args.probe_visibility
    )
    isolated_env()
    releases = verify(UPSTREAM)
    out = args.output.resolve(strict=True)
    if not (out / "grades.json").is_file():
        raise ValueError("Grade and close the study first")
    plan = read(out / "schedule.json")
    judge = LocalJudge(
        out / "judge",
        plan["max_responses"],
        None,
        None,
        paid=False,
        model=judge_model(out, plan),
    )
    with local_backend(judge):
        from harness.runner import run_lock

        with run_lock(out), ExitStack() as stack:
            if (
                read(out / "schedule.json") != plan
                or not (out / "grades.json").is_file()
            ):
                raise ValueError("Changed study")
            pins = {}
            arms = set()
            if args.replay_binary:
                pins["original_sha256"] = stack.enter_context(
                    replay_binary(args.replay_binary)
                )
                arms = replay_arms(plan, pins["original_sha256"])
            if candidate:
                pins["candidate_sha256"] = stack.enter_context(replay_binary(candidate))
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
                        for path in (args.replay_binary, candidate)
                    )
                return opened[name]

            results = []
            searches = 0
            for result in rows(
                out,
                args.stores,
                plan,
                report,
                releases,
                votes=judge.votes,
                servers=servers if pins else None,
                arms=arms,
                candidate_detail=args.candidate_detail,
                candidate_stages=args.candidate_stages,
                window_page_budget=args.window_page_budget or DEFAULT_WINDOW_PAGES,
                replay_before_action=args.replay_before_action,
                probe_openings=bool(args.probe_openings),
                probe_continuations=bool(args.probe_continuations),
                probe_visibility=bool(args.probe_visibility),
                by_read=args.by_read,
                by_check=args.by_check,
            ):
                if args.probe_visibility:
                    result.update(pins)
                    searches += result["order"] != 0
                elif args.probe_openings or args.probe_continuations:
                    result.update(pins)
                    searches += (
                        bool(args.probe_continuations) or result["probe"] == "original"
                    )
                elif "replayed_queries" in result:
                    if args.replay_before_action:
                        result["replay_scope"] = "before_action"
                    result.update(pins)
                    searches += result["replayed_queries"]
                results.append(result)
                if pins:
                    print(
                        f"Replay {len(results)} rows | {searches} searches",
                        file=sys.stderr,
                        flush=True,
                    )
    columns = dict.fromkeys(k for result in results for k in result)
    writer = csv.DictWriter(sys.stdout, fieldnames=columns, lineterminator="\n")
    writer.writeheader()
    writer.writerows(results)


if __name__ == "__main__":
    main()
