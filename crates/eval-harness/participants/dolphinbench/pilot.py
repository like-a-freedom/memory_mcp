"""Plan or rehearse DolphinBench locally. No credential, provider or submission flags."""

import argparse
import json
import math
import os
import sys
from collections import Counter
from pathlib import Path
from time import monotonic

if __name__ == "__main__":
    # Never inherit provider credentials, judge overrides or a personal config file.
    os.environ.clear()
    os.environ.update(
        PATH="/usr/bin:/bin",
        HOME="/nonexistent",
        DOLPHINBENCH_OPENAI_CONFIG="/dev/null",
        GIT_NO_LAZY_FETCH="1",
        PYTHONDONTWRITEBYTECODE="1",
    )
    sys.path.insert(0, str(Path(__file__).resolve().parent))

    def deny_network(event, args):
        if event in {"socket.connect", "socket.getaddrinfo", "socket.sendto"}:
            raise PermissionError("Pilot runs offline")

    sys.addaudithook(deny_network)

from release import HERE, PIN, verify

UPSTREAM = HERE.parents[3] / "target/dolphin-p0/upstream"
TARGETS = {
    "ingestion": sum(p["messages"] for p in PIN["personas"].values()),
    "tests": sum(p["tests"] for p in PIN["personas"].values()),
}


def plan():
    from checkpoint import ENV
    from codex_backend import LIMIT as STEPS
    from codex_backend import MAX_BYTES, MODEL, SYSTEM

    return {
        "schema_version": "dolphinbench-pilot/v1",
        "mode": "offline",
        "paid_ready": False,
        "authorized_usd": {"agent": 0, "judge": 0, "infrastructure": 0},
        "blocked_by": [
            "no full-run spending approval",
            "provider access and billing unverified",
            "Azure judge access and rates unverified",
            "full-history checkpoint qualification pending",
        ],
        "release": PIN["commit"],
        "memory": {
            k: v
            for k, v in ENV.items()
            if k not in ("SURREALDB_USERNAME", "SURREALDB_PASSWORD")
        },
        "model": MODEL,
        "system": SYSTEM,
        "backend": "codex-cli",
        "pricing": None,
        "max_prompt_bytes": MAX_BYTES,
        "reasoning_effort": "low",
        "max_steps": STEPS,
        "retries": 0,
        "judge": {
            "backend": "azure",
            "deployment": "gpt-5.6-sol",
            "reasoning_effort": "medium",
            "rates": None,
            "max_live_requests": 0,
        },
        "phases": {
            phase: {
                "interactions": n,
                "max_requests": n * STEPS,
                "model_ceiling_nanousd": None,
            }
            for phase, n in TARGETS.items()
        },
    }


def summarize(records, rates, target):
    from provider import STEPS, usage_counts

    if not records:
        raise ValueError("Missing pilot phase")
    elapsed = cost = responses = 0
    tokens = Counter()
    for row in records:
        duration = row["duration_ms"]
        turns = [m for m in row["messages"] if m["role"] == "assistant"]
        if not 1 <= len(turns) <= STEPS or not math.isfinite(duration) or duration < 0:
            raise ValueError("Invalid pilot measurement")
        elapsed += duration
        for turn in turns:
            usage = turn.get("usage")
            tokens.update(usage_counts(usage))
            cost += rates.cost(usage)
        responses += len(turns)
    return {
        "interactions": len(records),
        "fixture_responses": responses,
        "retries": 0,
        "fixture_responses_per_interaction": responses / len(records),
        "fixture_usage": dict(tokens),
        "duration_ms": elapsed,
        "fixture_nanousd": cost,
        "scaled_fixture_nanousd": round(cost * target / len(records)),
        "scaled_fixture_duration_ms": elapsed * target / len(records),
        "actual_provider_usd": 0,
    }


def subset(releases):
    # Fixed by position before any grading. Skip the worked example in the design.
    return {
        name: {**data, "sessions": data["sessions"][:1], "tests": data["tests"][1:2]}
        for name, data in releases.items()
    }


def check_judge():
    """Exercise exact prompt matching and fixed configuration without a provider."""
    from graders import llm_judge
    from graders.judge_recording import replay_judge
    from harness.runner import JUDGE

    if (
        llm_judge.BACKEND,
        llm_judge.AZURE_DEPLOYMENT,
        llm_judge.JUDGE_REASONING_EFFORT,
        llm_judge.DEFAULT_MAX_TOKENS,
    ) != ("azure", "gpt-5.6-sol", "medium", 8000):
        raise ValueError("Wrong pinned judge")
    transcript = [
        {"role": "system", "content": llm_judge.FIELD_JUDGE_SYSTEM_PROMPT},
        {
            "role": "user",
            "content": 'VALUE (as JSON):\n"red"\n\nCRITERION:\nRed.\n\nReturn the JSON verdict now.',
        },
        {"role": "assistant", "content": '{"passed":true,"reason":"fixture"}'},
    ]
    with replay_judge(transcript, JUDGE):
        result = llm_judge.judge_field_value(
            "red", "Red.", config={"raise_on_error": True}
        )
    if result["ok"] is not True:
        raise ValueError("Invalid offline judge")
    return "replay_only"


def rehearse(root, binary, releases, rates):
    from harness.runner import Runner, save
    from participant import Participant
    from provider import STEPS, Budget, RehearsalChat, reconcile_turns

    judge_check = check_judge()
    data = subset(releases)
    document = {"backend": "offline-chat-fixture", "steps": STEPS, "rates": vars(rates)}
    count = STEPS * len(data)
    budgets = {
        phase: Budget(rates, rates.ceiling() * count, count) for phase in TARGETS
    }

    class Pilot(Participant):
        def backend(self, phase, folder):
            return RehearsalChat(budgets[phase], folder)

        def identity(self):
            return {**super().identity(), "model": "mock-chat", "policy": document}

    root.mkdir(mode=0o700)
    agent = Pilot(root, binary, data)
    identity = agent.identity()
    runner = Runner(data, root, agent, identity=identity, allow_paid=False)
    report = {
        "schema_version": "dolphinbench-rehearsal/v1",
        "official": False,
        "forecast": None,
        "judge_check": judge_check,
        "identity": identity,
        "phases": {},
    }
    try:
        for phase, execute in (
            ("ingestion", runner.ingest),
            ("tests", runner.evaluate),
        ):
            started = monotonic()
            execute()
            wall = (monotonic() - started) * 1000
            records = []
            for name in data:
                key = "000001" if phase == "ingestion" else "002"
                folder = root / "private" / phase / name / key
                row = json.loads((root / phase / name / (key + ".json")).read_bytes())[
                    "row"
                ]
                simulated = json.loads((folder / "simulation.json").read_bytes())
                controller = json.loads((folder / "controller.json").read_bytes())
                reconcile_turns(
                    simulated,
                    [json.loads(i) for i in controller["inputs"]],
                    [m for m in row["messages"] if m["role"] == "assistant"],
                    rates,
                )
                if phase == "ingestion" and not any(
                    r["status"] == "stored" for r in controller["receipts"]
                ):
                    raise ValueError("Rehearsal did not exercise a stored source")
                records.append(row)
            stats = summarize(records, rates, TARGETS[phase])
            if (
                budgets[phase].uncertain
                or budgets[phase].calls + stats["fixture_responses"] != count
                or budgets[phase].remaining + stats["fixture_nanousd"]
                != rates.ceiling() * count
            ):
                raise ValueError("Reservation mismatch")
            stats["wall_ms"] = wall
            stats["memory_calls"] = sum(
                c["name"] in ("remember", "recall")
                for row in records
                for m in row["messages"]
                for c in m.get("tool_calls", [])
            )
            report["phases"][phase] = stats
    finally:
        agent.close()
    if agent.identity() != identity:
        raise ValueError("Pilot identity drift")
    save(root / "rehearsal.json", report)
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    commands = parser.add_subparsers(dest="action", required=True)
    commands.add_parser("plan")
    dry = commands.add_parser("rehearse")
    dry.add_argument("--binary", required=True, type=Path)
    dry.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    releases = verify(UPSTREAM)
    if args.action == "plan":
        print(json.dumps({**plan(), "judge_check": check_judge()}, indent=2))
    else:
        from provider import Rates

        rates = Rates.from_release(UPSTREAM)
        report = rehearse(
            args.output.resolve(), args.binary.resolve(strict=True), releases, rates
        )
        print(json.dumps(report["phases"], indent=2))


if __name__ == "__main__":
    main()
