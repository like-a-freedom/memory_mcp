"""Offline measurements for verified paired studies. No scoring or dispatch."""

import math
from collections import Counter, defaultdict
from statistics import median

from native_codex import COUNTERS
from release import sha
from study import cells

COMPLETE = {"pass", "fail"}


def _tokens(totals, responses):
    return {
        **totals,
        "responses": responses,
        "total_tokens": totals["input_tokens"] + totals["output_tokens"],
    }


def _validated_counts(counts):
    values = {"cacheWriteInputTokens": 0, **counts}
    for field in (*COUNTERS, "totalTokens"):
        value = values.get(field)
        if type(value) is not int or value < 0:
            raise ValueError("Invalid partial usage")
    return values


def partial_usage(events, *, limit):
    """Include persisted native usage even if the final receipt never settled."""
    totals = dict.fromkeys(COUNTERS.values(), 0)
    responses = 0
    for index, event in enumerate(events):
        if "usage" not in event:
            continue
        last = _validated_counts(event["usage"]["last"])
        total = _validated_counts(event["usage"]["total"])
        # A repeated notification has no new cumulative usage. This is
        # accounting for an unfinished interaction, never a settled answer.
        if index and event == events[index - 1]:
            continue
        responses += 1
        for field, column in COUNTERS.items():
            totals[column] += last[field]
            if total[field] != totals[column]:
                raise ValueError("Cumulative usage drift")
        if (
            responses > limit
            or last["totalTokens"] != last["inputTokens"] + last["outputTokens"]
            or total["totalTokens"] != totals["input_tokens"] + totals["output_tokens"]
            or last["cachedInputTokens"] > last["inputTokens"]
            or last["reasoningOutputTokens"] > last["outputTokens"]
            or totals["cache_write_input_tokens"]
        ):
            raise ValueError("Invalid partial counters")
    return _tokens(totals, responses) if responses else None


def _distribution(values):
    observed = sorted(x for x in values if x is not None)
    if not observed:
        return {"n": 0, "median": None, "p95": None}
    return {
        "n": len(observed),
        "median": median(observed),
        "p95": observed[math.ceil(0.95 * len(observed)) - 1],
    }


def _groups(rows):
    groups = defaultdict(list)
    for r in rows:
        groups[r["outcome"]].append(r)
        if r["outcome"] in COMPLETE:
            groups["completed"].append(r)
    return {
        status: {
            "attempts": len(group),
            "interaction_ms": _distribution(r["interaction_ms"] for r in group),
            "grading_ms": _distribution(r["grading_ms"] for r in group),
            "grading_failed_ms": _distribution(
                ms for r in group for ms in r.get("grading_failed_ms", [])
            ),
            "grading_timeout_ms": _distribution(
                ms for r in group for ms in r.get("grading_timeout_ms", [])
            ),
            "combined_tokens": _distribution(
                r["actor"]["total_tokens"] + r["judge"]["total_tokens"]
                for r in group
                if r.get("actor") and r.get("judge") is not None
            ),
            "actor_tokens": _distribution(
                r["actor"]["total_tokens"] for r in group if r.get("actor")
            ),
        }
        for status, group in groups.items()
    }


def summarize(rows):
    result = {}
    for name in sorted({r["persona"] for r in rows}):
        subset = [r for r in rows if r["persona"] == name]
        pairs = defaultdict(dict)
        for r in subset:
            pair = pairs[r["task"]]
            if r["arm"] in pair:
                raise ValueError("Duplicate arm")
            pair[r["arm"]] = r["outcome"]
        counts = Counter()
        for pair in pairs.values():
            if set(pair) != {"history", "empty"}:
                raise ValueError("Missing or unexpected arm")
            if not set(pair.values()) <= COMPLETE:
                counts["unresolved"] += 1
            elif pair["history"] == pair["empty"]:
                counts["both_" + pair["history"]] += 1
            else:
                counts["win" if pair["history"] == "pass" else "loss"] += 1
        result[name] = {"pairs": dict(counts)}
        for arm in ("history", "empty"):
            result[name][arm] = _groups(r for r in subset if r["arm"] == arm)
    return result


def measurement_digest(root, plan):
    """Bind partial journals and phase timers to the first grade."""
    from harness.runner import digest

    hashes = {}
    for label, name, key, _ in cells(plan):
        private = root / label / "private" / name / key
        for path in (
            private / "native.json",
            private / "interaction.json",
            root / label / "grading.json",
        ):
            if path.exists():
                hashes[str(path.relative_to(root))] = sha(path)
    return digest(hashes)


def _read(path):
    from harness.submission import load_json

    return load_json(path.read_bytes())


def _phase(path):
    if not path.exists():
        return []
    records = _read(path)
    if not records or any(
        r["state"] not in ("complete", "failed", "timeout")
        or type(r["ms"]) not in (int, float)
        or not math.isfinite(r["ms"])
        or r["ms"] < 0
        for r in records
    ):
        raise ValueError("Invalid phase timing")
    return records


def _imports(stores, plan):
    durations = {}
    for name, history in plan["histories"].items():
        receipt = stores / name / "freeze.json"
        if sha(receipt) != history["freeze_sha256"]:
            raise ValueError("Changed import receipt")
        expected = _read(receipt).get("import_sha256")
        durations[name] = None
        if expected is not None:
            path = stores / name / "import.json"
            if sha(path) != expected:
                raise ValueError("Changed import timing")
            (record,) = _phase(path)
            if record["state"] != "complete":
                raise ValueError("Incomplete import")
            durations[name] = record["ms"]
    return durations


def _sum(measurements):
    totals = dict.fromkeys([*COUNTERS.values(), "total_tokens", "responses"], 0)
    for item in measurements:
        for field in totals:
            totals[field] += item[field]
    return totals


def _journal(path, plan, *, arm=None, request_digest=None):
    from harness.runner import digest

    from local_judge import judge_settings

    if not path.exists():
        return None
    data = _read(path)
    limit = plan["limit"] if arm else 1
    settings = data["settings"]
    if (
        settings["model"] != plan["model" if arm else "judge"]
        or settings["reasoning_effort"] != plan["reasoning_effort"]
        or data["response_limit"] != limit
        or (arm and settings["system_prompt"] != plan["prompts"][arm])
        or (not arm and settings["tools"] != [])
        or (data["events"] and data.get("isolated_dynamic_tools") is not True)
    ):
        raise ValueError("Unconfirmed journal identity")
    if arm:
        if digest(data["text"]) != request_digest:
            raise ValueError("Changed actor request")
    else:
        request = _read(path.parent / "request.json")
        if (
            digest(request) != path.parent.name
            or settings != judge_settings(request, model=plan["judge"])
            or data["text"] != request["messages"][1]["content"]
        ):
            raise ValueError("Changed judge reservation")
    return partial_usage(data["events"], limit=limit)


def _attempt(path, case, name, key, arm, plan):
    folder = path / "private" / name / key
    interaction = _phase(folder / "interaction.json")
    grading = _phase(path / "grading.json")
    elapsed = None
    if case["status"] in ("complete", "executed"):
        outcome = (
            "ungraded"
            if case["status"] == "executed"
            else ("pass" if case["passed"] else "fail")
        )
        actor = _tokens(case["usage"], case["turns"])
        slots = case["turns"]
        elapsed = _read(path / "tests" / name / f"{key}.json")["row"]["duration_ms"]
        if (
            type(elapsed) not in (int, float)
            or not math.isfinite(elapsed)
            or elapsed < 0
            or interaction
            and (len(interaction) != 1 or interaction[0]["state"] != "complete")
            or case["status"] == "complete"
            and grading
            and grading[-1]["state"] != "complete"
        ):
            raise ValueError("Invalid completed duration or phase")
    elif case["status"] == "incomplete":
        slots = case["reserved"]
        outcome = "incomplete"
        if interaction:
            (record,) = interaction
            elapsed = record["ms"]
            if record["state"] == "timeout":
                outcome = "timeout"
        actor = _journal(
            folder / "native.json",
            plan,
            arm=arm,
            request_digest=case.get("request_digest"),
        )
    elif case["status"] == "unstarted":
        outcome, actor, slots = "unstarted", None, 0
    else:
        raise ValueError("Expected a closed study")
    return {
        "outcome": outcome,
        "reason": case.get("reason"),
        "interaction_ms": elapsed,
        "grading_ms": next(
            (r["ms"] for r in grading if r["state"] == "complete"), None
        ),
        "grading_timeout_ms": [r["ms"] for r in grading if r["state"] == "timeout"],
        "grading_failed_ms": [r["ms"] for r in grading if r["state"] == "failed"],
        "grading_retries": max(0, len(grading) - 1),
        "grading_timeouts": sum(r["state"] == "timeout" for r in grading),
        "actor": actor,
        "actor_slots": slots,
        "unobserved_slots": slots - (actor["responses"] if actor else 0),
    }


def interrupted_report(root, plan, cases, stores):
    """Conservative costs only. No verdict is final without sealed grades."""
    rows = []
    for label, name, key, arm in cells(plan):
        row = _attempt(root / label, cases[label], name, key, arm, plan)
        rows.append({"persona": name, "task": key, "arm": arm, **row})
    reservations = list((root / "judge").iterdir())
    costs = [_journal(folder / "native.json", plan) for folder in reservations]
    judge = _sum(c for c in costs if c)
    actor = _sum(r["actor"] for r in rows if r["actor"])
    accounted = sum(r["actor_slots"] for r in rows) + len(reservations)
    if accounted > plan["max_responses"]:
        raise ValueError("Excessive reservations")
    return {
        "closed": False,
        "usd": None,
        "import_ms": _imports(stores, plan),
        "actor": actor,
        "judge": judge,
        "judge_slots": len(reservations),
        "accounted": accounted,
        "attempts": rows,
        "summary": summarize(rows),
        "unobserved_slots": accounted - actor["responses"] - judge["responses"],
    }


def paired_report(root, plan, verified, stores):
    """Consume only the result of study_grade.grade after offline replay."""
    seen = set()
    rows = []
    for label, name, key, arm in cells(plan):
        case = verified["cases"][label]
        row = _attempt(root / label, case, name, key, arm, plan)
        requests = case.get("judge_requests", [])
        new = []
        for request in requests:
            if request not in seen:
                (entry,) = _read(root / "judge" / request / "cli.json")
                new.append(_tokens(entry["usage"], 1))
                seen.add(request)
        rows.append(
            {
                "persona": name,
                "task": key,
                "arm": arm,
                **row,
                "judge": _sum(new),
                "judge_reused": len(requests) - len(new),
            }
        )
    if (
        len(seen) != verified["judge_responses"]
        or sum(r["actor_slots"] for r in rows) + len(seen) != verified["accounted"]
    ):
        raise ValueError("Unreconciled responses")
    return {
        "closed": True,
        "accounted": verified["accounted"],
        "judge_slots": len(seen),
        "usd": None,
        "import_ms": _imports(stores, plan),
        "attempts": rows,
        "summary": summarize(rows),
        "actor": _sum(r["actor"] for r in rows if r["actor"]),
        "judge": _sum(r["judge"] for r in rows),
        "unobserved_slots": sum(r["unobserved_slots"] for r in rows),
    }
