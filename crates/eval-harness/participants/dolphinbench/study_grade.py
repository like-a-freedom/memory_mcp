"""Audit study evidence and grade recorded effects. No execution or submission."""

import argparse
import asyncio
import json
import subprocess
import sys
from pathlib import Path

if __name__ == "__main__":
    sys.path.insert(0, str(Path(__file__).resolve().parent))

from agent_panel import outcome
from agent_trace import replay, summarize
from codex_backend import LIMIT, MODEL, TERRA
from local_judge import LocalJudge, local_backend
from native_transport import preflight
from pilot import UPSTREAM
from release import PIN, sha, verify
from study import (
    actor_prompts,
    cells,
    charge,
    code_identity,
    isolated_env,
    schedule,
    scheduled_judge,
    select_tasks,
)


def read(path):
    from harness.submission import load_json

    return load_json(path.read_bytes())


def reconcile_transcript(tools, trace, receipts, log, *, empty):
    from harness.runner import digest
    from harness.submission import load_json

    from participant import recall_rejection, reconcile

    schemas = {t["name"]: t["inputSchema"] for t in tools}
    if len(schemas) != len(tools) or {"remember", "retract"}.intersection(schemas):
        raise ValueError("Invalid read-only catalog")
    actions = []
    for call, raw in zip(trace, receipts, strict=True):
        if call["tool"] not in schemas:
            raise ValueError("Unexpected tool")
        if raw.get("origin") == "client" and (
            call["tool"] != "recall"
            or raw != recall_rejection(schemas["recall"], call["args"])
        ):
            raise ValueError("Invalid client refusal")
        if raw.get("isError"):
            visible = raw
        elif call["tool"] == "recall":
            visible = raw["structuredContent"]
            if empty and any(item.get("id") for item in visible["items"]):
                raise ValueError("Nonempty memory control")
        else:
            (result,) = raw["content"]
            if result["type"] != "text":
                raise ValueError("Expected text receipt")
            visible = load_json(result["text"])
            actions.append(call)
        if digest(visible) != digest(call["result"]):
            raise ValueError("Tool response differs from receipt")
    return reconcile(actions, log, schemas)


def judge_model(out, plan, requested=None, *, paid=False):
    """Keep historical grades replayable without reopening paired Luna studies."""
    runtime = out / "judge-runtime.json"
    bound = read(runtime)["model"] if runtime.exists() else None
    model = requested or bound or plan["judge"]
    if paid and scheduled_judge(plan["contrast"]) == TERRA and model != TERRA:
        if plan["contrast"] == "full":
            raise ValueError(
                f"Full grading requires Terra. Select --judge-model {TERRA} before binding"
            )
        raise ValueError("Paired grading requires a new schedule with Terra as judge")
    if (bound is not None and model != bound) or (
        model != plan["judge"] and not (plan["contrast"] == "full" and model == TERRA)
    ):
        raise ValueError("Incompatible judge model")
    return model


def bind_judge(out, cli, *, model=MODEL):
    """Pin one independent grading runtime before the first paid request."""
    from harness.runner import save

    path = out / "judge-runtime.json"
    runtime = {
        "model": model,
        "cli": sha(cli),
        "version": subprocess.check_output(
            [cli, "--version"], text=True, timeout=10
        ).strip(),
        "code": code_identity(),
        "schedule_sha256": sha(out / "schedule.json"),
        "isolated_dynamic_tools": True,
    }
    if path.exists():
        if read(path) != runtime:
            raise ValueError("Changed judge runtime")
    elif (out / "judge").exists() and any((out / "judge").iterdir()):
        raise ValueError("Unbound prior judge runtime")
    else:
        save(path, runtime)


def close_partial(out, plan, attempts):
    """Release only the untouched suffix of an interrupted study."""
    from harness.runner import run_lock, save

    with run_lock(out):
        path = out / "attempts.json"
        labels = [label for label, *_ in cells(plan)]
        if (
            read(out / "schedule.json") != plan
            or read(path) != attempts
            or set(labels) != set(attempts)
            or (out / "grades.json").exists()
            or (out / "judge").exists()
        ):
            raise ValueError("Changed or already graded study")
        pending = [k for k in labels if attempts[k] == {"status": "pending"}]
        if (
            not pending
            or len(pending) == len(labels)
            or labels[-len(pending) :] != pending
            or any((out / k).exists() for k in pending)
        ):
            raise ValueError("Expected untouched pending suffix")
        if any(
            charge(attempts[k], plan.get("limit", LIMIT)) == 0
            for k in labels[: -len(pending)]
        ):
            raise ValueError("Study already closed")
        save(path, {**attempts, **{k: {"status": "unstarted"} for k in pending}})


def evaluate_trace(spec, calls):
    from graders.mechanical import grade_tool_trace

    config = spec["grade"]["config"]
    if spec["grade"]["type"] != "tool_trace" or config.get("check_version") != 2:
        raise ValueError("Unsupported grading rules")
    return grade_tool_trace(
        calls, {**config, "raise_on_judge_error": True}, test_message=spec["test"]
    )


def local_grade(spec, calls):
    result = evaluate_trace(spec, calls)
    checks = [{"check": i, "passed": d["ok"]} for i, d in enumerate(result["details"])]
    if (
        outcome(checks, len(spec["grade"]["config"]["assertions"]))
        is not result["passed"]
    ):
        raise ValueError("Inconsistent local verdict")
    return {"passed": result["passed"], "checks": checks}


def check_plan(plan, releases):
    from harness.runner import digest

    if "calibration_sha256" in plan:
        from calibration import check_assignment

        check_assignment(plan, releases)
    if plan["contrast"] == "server":
        arms = {"baseline", "candidate"}
        if (
            set(plan["prompts"]) != arms
            or len(set(plan["prompts"].values())) != 1
            or plan["reasoning_effort"] != "low"
            or set(plan["servers"]) != arms
            or len(set(plan["servers"].values())) != 2
            or set(plan["recall"]) != arms
        ):
            raise ValueError("Invalid server comparison")
    tasks = select_tasks(
        releases,
        plan["contrast"],
        {tuple(x) for x in plan["excluded"]},
        len(plan["tasks"]) // len(releases)
        if plan["contrast"] in ("memory", "server")
        else None,
    )
    expected_schedule = schedule(tasks, plan["contrast"])
    if (
        plan["official"] is not False
        or plan["release"] != PIN["commit"]
        or plan["release_digest"] != digest(releases)
        or plan["judge"] not in (MODEL, scheduled_judge(plan["contrast"]))
        or plan["model"] != MODEL
        or type(plan["limit"]) is not int
        or plan["limit"] < 2
        or (plan["contrast"] == "binding" and plan["limit"] != LIMIT)
        or (
            plan["contrast"] == "memory"
            and plan["prompts"]["history"] != plan["prompts"]["empty"]
        )
        or [list(t) for t in tasks] != plan["tasks"]
        or plan["schedule"] != expected_schedule
        or type(plan["max_responses"]) is not int
        or plan["max_responses"] < sum(plan["limit"] for _ in cells(plan))
    ):
        raise ValueError("Unexpected study configuration")
    if plan["contrast"] == "full" or plan["judge"] == TERRA:
        prompts = actor_prompts(expected_schedule, plan["limit"])
        if plan["reasoning_effort"] != "low" or plan["prompts"] != prompts:
            raise ValueError("Unexpected actor configuration")


def comparison_catalog(tools, recall_digest):
    """Match the entire agent-visible app catalog, preserving recall's position."""
    from harness.runner import digest

    if [digest(t) for t in tools if t["name"] == "recall"] != [recall_digest]:
        raise ValueError("Unexpected recall interface for server arm")
    return digest([None if t["name"] == "recall" else t for t in tools])


def execution(path, plan, name, key, condition, attempt, spec):
    from harness.runner import digest
    from harness.submission import check_messages, load_json

    run = read(path / "run.json")
    config = run["configuration"]
    empty = condition == "empty"
    paired_servers = plan["contrast"] == "server"
    server = plan["servers"][condition] if paired_servers else plan["server"]
    if (
        run["release"] != plan["release_digest"]
        or config["official"] is not False
        or config["tasks"] != [[name, key]]
        or config["empty"] is not empty
        or config["server"] != server
        or config["show_budget"] is not False
        or config["defer_grading"] is not True
        or config["model_requested"] != plan["model"]
        or config["prompt"] != plan["prompts"][condition]
        or digest(config["histories"][name]) != plan["histories"][name]["identity"]
        or any(
            config[k] != plan[k]
            for k in (
                "release",
                "code",
                "cli",
                "version",
                "limit",
                "reasoning_effort",
            )
        )
    ):
        raise ValueError("Changed study identity")
    folder = path / "private" / name / key
    evidence = read(path / "tests" / name / f"{key}.json")
    row, settings = evidence["row"], evidence["settings"]
    messages = row["messages"]
    trace = check_messages(messages, "study")
    tools = settings["tools"]
    control = read(folder / "controller.json")
    ledger = read(folder / "cli.json")
    replayed, names, stop, turns = replay(folder)
    if (
        row["persona"] != name
        or row["test_id"] != key
        or [m["content"] for m in messages if m["role"] == "user"]
        != [f"[{spec['narrative_anchor_date']}] {spec['test']}"]
        or stop != "final"
        or turns != charge(attempt, plan["limit"])
        or turns != control["model_calls"]
        or [digest(m) for m in messages if m["role"] == "assistant"]
        != [e["response_sha256"] for e in ledger]
        or control["cli_digest"] != digest(ledger)
        or settings["model"] != plan["model"]
        or settings["reasoning_effort"] != plan["reasoning_effort"]
        or settings["system_prompt"] != config["prompt"]
        or {t["name"] for t in tools} != set(names)
        or "recall" not in names
        or attempt != read(path / "diagnostic.json")["cases"][f"{name}-{key}"]
        or attempt["usage"]
        != {k: sum(t["usage"][k] for t in ledger) for k in ledger[0]["usage"]}
    ):
        raise ValueError("Transcript or accounting drift")
    if condition == "flat":
        expected = [{k: v for k, v in m.items() if k != "usage"} for m in messages[:-1]]
        if expected != replayed:
            raise ValueError("Flat prompt drift")
        for i in range(1, turns + 1):
            prompt = read(folder / f"prompt-{i}.json")
            if (
                not prompt.startswith(settings["system_prompt"] + "\n")
                or load_json(prompt.splitlines()[-1])["tools"] != tools
            ):
                raise ValueError("Flat catalog drift")
    else:
        journal = read(folder / "native.json")
        if (
            replayed != messages
            or journal["settings"] != settings
            or journal.get("response_limit", LIMIT) != plan["limit"]
            or (
                "response_limit" in journal
                and journal.get("isolated_dynamic_tools") is not True
            )
        ):
            raise ValueError("Native conversation drift")
    log = (folder / "calls.jsonl").read_bytes()
    if log != (path / "apps" / name / key / "calls.jsonl").read_bytes():
        raise ValueError("Server log drift")
    apps = reconcile_transcript(
        tools,
        trace,
        control["native"],
        [load_json(line) for line in log.splitlines()],
        empty=empty,
    )
    if digest(apps) != digest(row["app_calls"]):
        raise ValueError("Changed application actions")
    if paired_servers:
        catalog = comparison_catalog(tools, plan["recall"][condition])
    else:
        catalog = digest(
            [[t["name"], t.get("description", ""), t["inputSchema"]] for t in tools]
        )
    return apps, {
        "trace": summarize(folder),
        "catalog": catalog,
        "evidence": digest(evidence),
        "app_calls": len(apps),
        "turns": turns,
        "usage": attempt["usage"],
    }


def verify_attempts(out, plan, attempts, releases):
    from harness.runner import digest

    check_plan(plan, releases)
    tasks = {
        (n, str(t["id"]).zfill(3)): t for n, d in releases.items() for t in d["tests"]
    }
    labels = [label for label, *_ in cells(plan)]
    if set(labels) != set(attempts):
        raise ValueError("Missing or unexpected cells")
    results = {}
    app_logs = {}
    catalogs = {}
    for label, name, key, condition in cells(plan):
        attempt = attempts[label]
        spec = tasks[name, key]
        if attempt == {"status": "unstarted"}:
            if (out / label).exists():
                raise ValueError("Evidence in unstarted cell")
            results[label] = attempt
            continue
        if attempt["status"] == "incomplete":
            results[label] = {
                "status": "incomplete",
                "reason": attempt["reason"],
                "reserved": plan["limit"],
            }
            if attempt["reason"] == "conflicting_preview":
                folder = out / label / "private" / name / key
                if replay(folder)[2] != "conflicting_preview":
                    raise ValueError("Invalid disputed preview")
                results[label]["trace"] = summarize(folder)
            if "calibration_sha256" in plan:
                results[label]["request_digest"] = digest(
                    f"[{spec['narrative_anchor_date']}] {spec['test']}"
                )
            continue
        app_logs[label], details = execution(
            out / label, plan, name, key, condition, attempt, spec
        )
        if catalogs.setdefault((name, key), details["catalog"]) != details["catalog"]:
            raise ValueError("Different tool catalogs for paired observations")
        results[label] = {"status": "executed", **details}
    return results, tasks, app_logs


def grade(out, plan, attempts, releases, judge, *, progress=None):
    from harness.runner import digest, save

    from study_timing import measure

    if judge.model != judge_model(out, plan, paid=judge.paid):
        raise ValueError("Grader differs from registered judge")
    results, tasks, app_logs = verify_attempts(out, plan, attempts, releases)

    def show_progress(done):
        if progress is not None:
            print(
                f"Grading {done}/{len(app_logs)} executed | {len(app_logs) - done} pending | "
                f"{len(results) - len(app_logs)} ungraded | {len(set(judge.requests))} distinct judge requests",
                file=progress,
                flush=True,
            )

    done = 0
    show_progress(done)
    for label, name, key, _ in cells(plan):
        if label not in app_logs:
            continue
        start = len(judge.requests)
        timing = (
            out / label / "grading.json"
            if judge.paid and "calibration_sha256" in plan
            else None
        )
        with measure(timing, judge=judge):
            verdict = local_grade(tasks[name, key], app_logs[label])
        results[label].update(
            status="complete", **verdict, judge_requests=judge.requests[start:]
        )
        done += 1
        show_progress(done)
    recorded = set(judge.requests)
    if {p.name for p in judge.root.iterdir()} != recorded or len(
        recorded
    ) > judge.limit:
        raise ValueError("Extra or unaccounted judge reservations")
    receipts = {key: sha(judge.root / key / "native.json") for key in sorted(recorded)}
    responses = sum(charge(x, plan["limit"]) for x in attempts.values())
    report = {
        "official": False,
        "usd": None,
        "model": MODEL,
        "schedule_sha256": sha(out / "schedule.json"),
        "attempts": digest(attempts),
        "max_responses": plan["max_responses"],
        "agent_responses_or_reservations": responses,
        "judge_responses": len(receipts),
        "judge_receipts": receipts,
        "accounted": responses + len(receipts),
        "cases": results,
    }
    runtime = out / "judge-runtime.json"
    if judge.model != MODEL:
        report["judge_model"] = judge.model
    if runtime.exists():
        identity = read(runtime)
        if (
            identity["model"] != judge.model
            or identity["schedule_sha256"] != report["schedule_sha256"]
            or identity["isolated_dynamic_tools"] is not True
            or any(
                read(judge.root / key / "native.json").get("isolated_dynamic_tools")
                is not True
                for key in recorded
            )
        ):
            raise ValueError("Unconfirmed judge isolation")
        report["judge_runtime_sha256"] = sha(runtime)
    elif recorded:
        raise ValueError("Missing judge runtime")
    if "calibration_sha256" in plan:
        from paired_metrics import measurement_digest

        report["measurement_digest"] = measurement_digest(out, plan)
    path = out / "grades.json"
    if path.exists():
        if digest(read(path)) != digest(report):
            raise ValueError("Grade replay drift")
    else:
        save(path, report)
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument(
        "--judge-model",
        choices=[TERRA],
        help="Select Terra before the first grade of a full schedule created for Luna",
    )
    parser.add_argument(
        "--judge-cli", type=Path, help="Explicit separate Codex binary for grading"
    )
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument(
        "--paired-costs",
        type=Path,
        metavar="STORES",
        help="Report closed calibration costs on offline replay",
    )
    mode.add_argument("--confirm-paid-codex", action="store_true")
    mode.add_argument(
        "--close-partial",
        action="store_true",
        help="Permanently stop a partially executed schedule without grading it",
    )
    args = parser.parse_args()
    if args.judge_model and not args.confirm_paid_codex:
        parser.error("--judge-model requires --confirm-paid-codex")
    cli, auth = isolated_env()
    releases = verify(UPSTREAM)
    out = args.output.resolve(strict=True)
    plan = read(out / "schedule.json")
    attempts = read(out / "attempts.json")
    if args.paired_costs and "calibration_sha256" not in plan:
        parser.error("Paired costs need a registered calibration")
    if args.close_partial:
        check_plan(plan, releases)
        close_partial(out, plan, attempts)
        return
    paid = args.confirm_paid_codex
    if args.judge_cli:
        if not paid:
            parser.error("--judge-cli requires --confirm-paid-codex")
        cli = args.judge_cli.resolve(strict=True)
    if paid and (
        not auth.is_file()
        or (not args.judge_cli and sha(cli) != plan["cli"])
        or (out / "grades.json").exists()
    ):
        parser.error(
            "Use a matching CLI login for first grading, then replay without paid access"
        )
    cap = plan["max_responses"] - sum(
        charge(x, plan["limit"]) for x in attempts.values()
    )
    if cap < 0:
        parser.error("Budget exhausted")
    model = judge_model(out, plan, args.judge_model, paid=paid)
    root = out / "judge"
    root.mkdir(exist_ok=True, mode=0o700)
    judge = LocalJudge(root, cap, cli, auth, paid=paid, model=model)
    with local_backend(judge):
        from harness.runner import run_lock

        with run_lock(out):
            if (
                read(out / "schedule.json") != plan
                or read(out / "attempts.json") != attempts
            ):
                raise ValueError("Attempt set changed")
            if args.paired_costs and not (out / "grades.json").exists():
                from paired_metrics import interrupted_report

                cases, _, _ = verify_attempts(out, plan, attempts, releases)
                print(
                    json.dumps(
                        interrupted_report(out, plan, cases, args.paired_costs),
                        allow_nan=False,
                    )
                )
                return
            if paid:
                check_plan(plan, releases)
                asyncio.run(preflight(cli, auth, model=model))
                bind_judge(out, cli, model=model)
            report = grade(out, plan, attempts, releases, judge, progress=sys.stderr)
            if args.paired_costs:
                from paired_metrics import paired_report

                print(
                    json.dumps(
                        paired_report(out, plan, report, args.paired_costs),
                        allow_nan=False,
                    )
                )
                return
    print(
        json.dumps(
            {k: v for k, v in report.items() if k not in ("cases", "judge_receipts")}
        )
    )
    for label, r in report["cases"].items():
        print(label, r["status"], r.get("passed", r.get("reason")))


if __name__ == "__main__":
    main()
