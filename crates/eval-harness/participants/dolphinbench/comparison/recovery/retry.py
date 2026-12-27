"""Separately authorized recovery for interrupted Terra HTTP 429 checks only."""

import argparse
import asyncio
import json
import sys
from pathlib import Path
from time import monotonic

from action_choice_live import export, read
from checkpoint import inventory
from codex_backend import TERRA
from comparison.actions import contrast
from comparison.prepare import INPUTS, histories, views
from comparison.run import (
    check_plan,
    manifest,
    reading,
    record,
    report,
    schedule,
    upstream_revision,
    validate_keys,
)
from native_transport import preflight
from pilot import UPSTREAM
from release import sha
from study import isolated_env

BUDGET = 40
REGISTERED = "2ee1d0ee5779f552ee9f32503fdb39d42cffc63fd62b194ee03ab3387ebde68d"


def bind(out, costs):
    return {
        slot: read(out / "attempts" / slot / "native.json")["text"]
        for slot in eligible(costs)
    }


def audit(folder, prompts):
    root = folder / "attempts"
    log = folder / "reservations"
    reserved = log.read_text().splitlines()
    if (
        root.is_symlink()
        or log.is_symlink()
        or len(reserved) > BUDGET
        or any(p.is_symlink() or not p.is_dir() for p in root.iterdir())
        or set(reserved) != {p.name for p in root.iterdir()}
    ):
        raise ValueError("Invalid recovery reservation ledger")
    signals = {k: [] for k in prompts}
    recovered = {}
    costs = []
    for name in reserved:
        allowed = pending(signals)
        if not allowed or name != allowed[0]:
            raise ValueError("Unexpected recovery reservation")
        _, slot = name.split("-", 1)
        reply, cost = reading(root / name, "judge", prompts[slot])
        signals[slot].append(cost)
        costs.append({"name": name, **cost})
        if reply is not None:
            recovered[slot] = reply["supported"]
    return pending(signals), costs, recovered


def supplemental(rows, recovered):
    pairs = {}
    remaining = dict(recovered)
    for row in rows:
        i, arm = row["case"], row["arm"]
        slot = f"{i:02}-{arm}-judge"
        supported, combined = row["supported"], row["combined"]
        if slot in remaining:
            if supported is not None or row["direct"] is None:
                raise ValueError("Cannot replace original decision")
            supported = remaining.pop(slot)
            combined = (
                row["direct"] and supported == "yes"
                if supported in ("yes", "no")
                else None
            )
        pair = pairs.setdefault(i, {"case": i})
        pair[arm + "_support"] = supported
        pair[arm] = combined
    if remaining:
        raise ValueError("Unknown original decision")
    return [
        dict(p, combined=contrast(p["ranked"], p["overlap"])) for p in pairs.values()
    ]


def pending(signals):
    if 2 * len(signals) > BUDGET:
        raise ValueError("Exceeded recovery budget")
    first = [f"1-{s}" for s, attempts in signals.items() if not attempts]
    return first or [
        f"2-{s}"
        for s, attempts in signals.items()
        if len(attempts) == 1
        and attempts[0]["status"] == "interrupted"
        and attempts[0].get("failure") == "http429"
    ]


def eligible(costs):
    pending = {
        f"{r['case']:02}-{r['arm']}-judge"
        for r in costs
        if r["role"] == "judge"
        and r["status"] == "interrupted"
        and r.get("failure") == "http429"
    }
    return [name for i, a in schedule() if (name := f"{i:02}-{a}-judge") in pending]


def original(out, cli):
    if sha(out / "plan.json") != REGISTERED:
        raise ValueError("Not the registered primary comparison")
    panel = views(out)
    plan = manifest(out, cli, panel)
    check_plan(out / "plan.json", plan, plan)
    keys = read(INPUTS / "expectations.json")
    validate_keys(histories(), keys)
    rows, costs, pairs = report(out / "attempts", panel, keys)
    if len(costs) != 96 or any(c["status"] == "unstarted" for c in costs):
        raise ValueError("Expected the closed primary comparison")
    columns = dict.fromkeys(k for row in costs for k in row)
    for name, table in (
        ("costs", [columns | r for r in costs]),
        ("actions", rows),
        ("pairs", pairs),
    ):
        path = INPUTS / (name + ".csv")
        if not path.is_file() or sha(path) != sha(out / path.name):
            raise ValueError("Primary report changed")
        export(out / path.name, table)
    # Rebuild the actor inputs and judge prompts in report before taking
    # the exact original bytes from the interrupted judge journals.
    prompts = bind(out, costs)
    pending(dict.fromkeys(prompts, ()))
    freeze = {
        "controller": sha(Path(__file__)),
        "original": sha(out / "plan.json"),
        "budget": BUDGET,
        "queue": list(prompts),
        "attempts": inventory(out / "attempts"),
        "failures": inventory(out / "failures"),
        "ledger": sha(out / "reservations"),
    }
    return freeze, rows, prompts


async def execute(folder, prompts, cli, auth, verify):
    if not auth.is_file() or (folder / "reservations").exists():
        raise ValueError("Missing authorization or existing recovery ledger")
    await preflight(cli, auth, model=TERRA)
    (folder / "attempts").mkdir(mode=0o700)
    (folder / "reservations").touch(exist_ok=False)
    earliest = 0
    while True:
        queue, _, _ = audit(folder, prompts)
        if not queue:
            return
        name = queue[0]
        _, slot = name.split("-", 1)
        await asyncio.sleep(max(0, earliest - monotonic()))
        verify()
        started = monotonic()
        reply = await record(
            folder / "attempts" / name, "judge", prompts[slot], cli, auth
        )
        earliest = started + 20 if reply else monotonic() + 45
        print("Closed recovery", name, flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--output", type=Path, required=True)
    modes = parser.add_mutually_exclusive_group(required=True)
    for mode in ("freeze", "execute", "replay"):
        modes.add_argument("--" + mode, action="store_true")
    args = parser.parse_args()
    out = args.output.resolve(strict=True)
    folder = out / "recovery"
    cli, auth = isolated_env()
    upstream_revision()
    sys.path.insert(0, str(UPSTREAM))
    from harness.runner import run_lock

    with run_lock(out):
        plan, rows, prompts = original(out, cli)
        path = folder / "plan.json"
        if args.freeze:
            folder.mkdir(mode=0o700)
            with path.open("x") as f:
                json.dump(plan, f, sort_keys=True)
            print("Eligible Terra interruptions", len(prompts))
            return

        def verify():
            current, _, _ = original(out, cli)
            check_plan(path, plan, current)

        verify()
        if args.execute:
            asyncio.run(execute(folder, prompts, cli, auth, verify))
        queue, costs, recovered = audit(folder, prompts)
        verify()
        if queue:
            raise ValueError("Recovery incomplete")
        if costs:
            fields = dict.fromkeys(k for row in costs for k in row)
            export(folder / "costs.csv", [fields | r for r in costs])
        export(folder / "pairs.csv", supplemental(rows, recovered))
        print(
            "Supplemental reservations and recovered judgments",
            len(costs),
            len(recovered),
        )


if __name__ == "__main__":
    main()
