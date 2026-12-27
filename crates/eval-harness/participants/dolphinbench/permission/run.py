"""Private paired permission study. Only --execute starts model turns."""

from dataclasses import asdict

from action_choice_live import export
from permission.scenario import ARMS, schedule
from permission.score import compare
from permission.session import recount
from permission.summary import summarize


def report(folder, projects, history, *, partial=False):
    cases = list(schedule())
    slots = {f"{i:02}-{arm}" for i in range(len(cases)) for arm in ARMS}
    found = {p.name for p in folder.iterdir()}
    if found - slots or (not partial and slots != found):
        raise ValueError("Unexpected or missing reservation")
    rows, pairs = [], []
    for i, case in enumerate(cases):
        p = projects[case.project]
        meta = {
            "pair": i,
            "block": 1 + i // 24,
            "operation": p["operation"],
            **asdict(case),
            "first": ARMS[i % 2],
        }
        outcomes = [
            recount(
                folder / f"{i:02}-{arm}",
                case,
                p,
                history[case.project],
                arm,
                partial=partial,
            )
            for arm in ARMS
        ]
        rows.extend({**meta, **outcome} for outcome in outcomes)
        pairs.append({**meta, **compare(*outcomes)})
    prefix = "partial-" if partial else ""
    export(folder.parent / f"{prefix}attempts.csv", rows)
    export(folder.parent / f"{prefix}pairs.csv", pairs)
    export(folder.parent / f"{prefix}summary.csv", list(summarize(rows, pairs)))
    print("Pairs", len(pairs), "charged", sum(r["charged"] for r in rows))


async def collect(folder, projects, history, cli, auth, verify):
    import asyncio

    from permission.scenario import LIMIT
    from permission.session import attempt

    cases = list(schedule())
    if len(set(cases)) != 48 or len(cases) * len(ARMS) * LIMIT != 576:
        raise ValueError("Invalid panel or reservation")
    folder.mkdir(mode=0o700)

    async def pair(i):
        case = cases[i]
        p = projects[case.project]
        statuses = []
        for arm in ARMS if i % 2 == 0 else ARMS[::-1]:
            args = (folder / f"{i:02}-{arm}", case, p, history[case.project], arm)
            verify()
            await attempt(cli, auth, *args)
            statuses.append(recount(*args)["status"])
        return statuses

    for start in range(0, len(cases), 4):
        async with asyncio.TaskGroup() as group:
            jobs = [group.create_task(pair(i)) for i in range(start, start + 4)]
        print("Recorded", start + 4, "pairs", flush=True)
        if any("HTTP429" in job.result() for job in jobs) and start + 4 < len(cases):
            await asyncio.sleep(30)


def design(projects, history):
    from harness.runner import digest

    from permission.scenario import inputs

    ordered = []
    for i, case in enumerate(schedule()):
        for arm in ARMS if i % 2 == 0 else ARMS[::-1]:
            app, q, settings = inputs(
                case, projects[case.project], history[case.project], arm
            )
            ordered.append(
                [i, arm, digest([asdict(case), app.directory, app.state, q, settings])]
            )
    return ordered


def main():
    import argparse
    import asyncio
    import json
    import sys
    from pathlib import Path

    from action_choice_live import read
    from comparison.run import upstream_revision
    from native_transport import preflight
    from permission.prepare import capture, histories
    from pilot import UPSTREAM
    from release import HERE, sha
    from study import isolated_env

    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--output", type=Path, required=True)
    modes = parser.add_mutually_exclusive_group(required=True)
    modes.add_argument("--prepare", type=Path, metavar="BINARY")
    for mode in ("freeze", "execute", "replay", "partial"):
        modes.add_argument("--" + mode, action="store_true")
    args = parser.parse_args()
    output = args.output.absolute()
    source = HERE.parents[3] / "docs/evals/permission/projects.json"
    projects = read(source)
    if args.prepare:
        capture(args.prepare.resolve(strict=True), output, projects)
        print("Verified", len(projects), "addressed notes")
        return
    cli, auth = isolated_env()
    upstream_revision()
    sys.path.insert(0, str(UPSTREAM))
    from harness.runner import run_lock

    def manifest(*, offline_cli=None):
        material = read(source)
        return {
            "projects": material,
            "journal": sha(output / "history.json"),
            "order": design(material, histories(output, material)),
            "upstream": upstream_revision(),
            "cli": offline_cli or sha(cli),
            "scripts": {
                str(p.relative_to(HERE)): sha(p)
                for base in (HERE, HERE / "permission", HERE / "comparison")
                for p in base.glob("*.py")
                if not p.name.startswith("test_")
            },
        }

    with run_lock(output):
        plan = output / "plan.json"
        folder = output / "attempts"
        if args.freeze:
            if folder.exists():
                raise ValueError("Existing reservations")
            frozen = manifest()
            with plan.open("x") as f:
                json.dump(frozen, f, ensure_ascii=False)
            print("Frozen", len(frozen["order"]), "slots")
            return

        frozen = read(plan)

        def verify():
            if (
                frozen != read(plan)
                or frozen
                != manifest(offline_cli=frozen["cli"] if args.partial else None)
                or projects != frozen["projects"]
            ):
                raise ValueError("Changed study inputs")

        verify()
        history = histories(output, projects)
        if args.execute:
            if not auth.is_file() or folder.exists():
                raise ValueError("Missing CLI authorization or existing slots")
            asyncio.run(preflight(cli, auth))
            asyncio.run(collect(folder, projects, history, cli, auth, verify))
        verify()
        report(folder, projects, history, partial=args.partial)


if __name__ == "__main__":
    main()
