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


def partial_usage(events, *, limit):
    """Include persisted native usage even if the final receipt never settled."""
    totals = dict.fromkeys(COUNTERS.values(), 0)
    responses = 0
    for event in events:
        if "usage" not in event:
            continue
        last, total = event["usage"]["last"], event["usage"]["total"]
        responses += 1
        for field, column in COUNTERS.items():
            default = 0 if field == "cacheWriteInputTokens" else None
            delta = last.get(field, default)
            if type(delta) is not int or delta < 0:
                raise ValueError("Invalid partial usage")
            totals[column] += delta
            if total.get(field, default) != totals[column]:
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
    return _tokens(totals, responses)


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


def _attempt(path, case, name, key, limit):
    folder = path / "private" / name / key
    interaction = _phase(folder / "interaction.json")
    grading = _phase(path / "grading.json")
    elapsed = None
    if case["status"] == "complete":
        outcome = "pass" if case["passed"] else "fail"
        actor = _tokens(case["usage"], case["turns"])
        slots = case["turns"]
        elapsed = _read(path / "tests" / name / f"{key}.json")["row"]["duration_ms"]
    elif case["status"] == "incomplete":
        slots = case["reserved"]
        outcome = "incomplete"
        if interaction:
            (record,) = interaction
            elapsed = record["ms"]
            if record["state"] == "timeout":
                outcome = "timeout"
        journal = folder / "native.json"
        actor = (
            partial_usage(_read(journal)["events"], limit=limit)
            if journal.exists()
            else None
        )
    elif case["status"] == "unstarted":
        outcome, actor, slots = "unstarted", None, 0
    else:
        raise ValueError("Expected a closed study")
    return {
        "outcome": outcome,
        "reason": case.get("reason"),
        "interaction_ms": elapsed,
        "grading_ms": sum(r["ms"] for r in grading) if grading else None,
        "grading_retries": max(0, len(grading) - 1),
        "grading_timeouts": sum(r["state"] == "timeout" for r in grading),
        "actor": actor,
        "actor_slots": slots,
        "unobserved_slots": slots - (actor["responses"] if actor else 0),
    }


def paired_report(root, plan, verified, stores):
    """Consume only the result of study_grade.grade after offline replay."""
    seen = set()
    rows = []
    for label, name, key, arm in cells(plan):
        case = verified["cases"][label]
        row = _attempt(root / label, case, name, key, plan["limit"])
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
        "usd": None,
        "import_ms": _imports(stores, plan),
        "attempts": rows,
        "summary": summarize(rows),
        "actor": _sum(r["actor"] for r in rows if r["actor"]),
        "judge": _sum(r["judge"] for r in rows),
        "unobserved_slots": sum(r["unobserved_slots"] for r in rows),
    }
