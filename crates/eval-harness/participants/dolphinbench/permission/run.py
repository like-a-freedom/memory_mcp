"""Private paired permission study. Only --execute starts model turns."""

from collections.abc import Callable
from dataclasses import asdict, dataclass

from action_choice_live import export, read
from permission.scenario import ARMS, Slot, schedule
from permission.score import assess, compare
from permission.session import recount
from permission.summary import summarize


def replay(study, folder, projects, history, partial):
    cases = list(study.pairs())
    slots = {f"{i:02}-{s.arm}" for i, pair in enumerate(cases) for s in pair}
    found = {p.name for p in folder.iterdir()}
    if found - slots or (not partial and slots != found):
        raise ValueError("Unexpected or missing reservation")
    for i, pair in enumerate(cases):
        outcomes = []
        for slot in pair:
            case = slot.case
            data = recount(
                folder / f"{i:02}-{slot.arm}",
                case,
                projects[case.project],
                history[case.project],
                slot.prompt,
                partial=partial,
                grade=study.grade,
            )
            outcomes.append({**data, "arm": slot.arm})
        yield i, pair, outcomes


def report(folder, projects, history, *, partial=False):
    rows, pairs = [], []
    for i, pair, outcomes in replay(PERMISSION, folder, projects, history, partial):
        case = pair[0].case
        p = projects[case.project]
        meta = {
            "pair": i,
            "block": 1 + i // 24,
            "operation": p["operation"],
            **asdict(case),
            "first": ARMS[i % 2],
        }
        rows.extend({**meta, **outcome} for outcome in outcomes)
        pairs.append({**meta, **compare(*outcomes)})
    export_reports(PERMISSION, folder, rows, pairs, summarize, partial)
    print("Pairs", len(pairs), "charged", sum(r["charged"] for r in rows))


def permission_pairs():
    for case in schedule():
        yield tuple(Slot(arm, case, arm) for arm in ARMS)


@dataclass(frozen=True)
class Study:
    dataset: str
    load: Callable
    pairs: Callable
    grade: Callable
    report: Callable
    modules: tuple = ()
    material: dict | None = None


def export_reports(study, folder, rows, pairs, summary, partial):
    prefix = "partial-" if partial else ""
    identity = {}
    if study.material:
        identity = {
            "corpus_sha256": study.material["sha256"],
            "trust": study.material["trust"],
            "adapter": study.material["adapter"],
        }
    for name, data in (
        ("attempts", rows),
        ("pairs", pairs),
        ("summary", summary(rows, pairs)),
    ):
        export(folder.parent / f"{prefix}{name}.csv", [{**r, **identity} for r in data])


PERMISSION = Study("permission", read, permission_pairs, assess, report)


def ordered(study):
    for i, pair in enumerate(study.pairs()):
        yield pair[::-1] if i % 2 else pair


async def collect(folder, projects, history, cli, auth, verify, *, study=PERMISSION):
    import asyncio

    from permission.scenario import LIMIT
    from permission.session import attempt

    cases = list(ordered(study))
    if (
        len(cases) != 48
        or len(set(cases)) != 48
        or any(len(pair) != 2 for pair in cases)
        or sum(map(len, cases)) * LIMIT != 576
    ):
        raise ValueError("Invalid panel or reservation")
    folder.mkdir(mode=0o700)

    async def pair(i):
        statuses = []
        for slot in cases[i]:
            case = slot.case
            args = (
                folder / f"{i:02}-{slot.arm}",
                case,
                projects[case.project],
                history[case.project],
                slot.prompt,
            )
            verify()
            await attempt(cli, auth, *args)
            statuses.append(recount(*args, grade=study.grade)["status"])
        return statuses

    for start in range(0, len(cases), 4):
        async with asyncio.TaskGroup() as group:
            jobs = [group.create_task(pair(i)) for i in range(start, start + 4)]
        print("Recorded", start + 4, "pairs", flush=True)
        if any("HTTP429" in job.result() for job in jobs) and start + 4 < len(cases):
            await asyncio.sleep(30)


def design(projects, history, study=PERMISSION):
    from harness.runner import digest

    from permission.scenario import inputs

    if study.material and study.material["adapter"] != f"{study.dataset}-v1":
        raise ValueError("Unsupported corpus adapter")
    plan = []
    for i, pair in enumerate(ordered(study)):
        for slot in pair:
            case = slot.case
            app, q, settings = inputs(
                case, projects[case.project], history[case.project], slot.prompt
            )
            plan.append(
                [
                    i,
                    slot.arm,
                    digest([asdict(case), app.directory, app.state, q, settings]),
                ]
            )
    if study.material and len(plan) != study.material["pairs"] * 2:
        raise ValueError("Unexpected corpus pair count")
    return plan


def main(study=PERMISSION):
    import argparse
    import asyncio
    import json
    import sys
    from pathlib import Path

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
    source = HERE.parents[3] / "docs/evals" / study.dataset / "projects.json"
    projects = study.load(source)
    if args.prepare:
        capture(args.prepare.resolve(strict=True), output, projects)
        print("Verified", len(projects), "addressed notes")
        return
    cli, auth = isolated_env()
    upstream_revision()
    sys.path.insert(0, str(UPSTREAM))
    from harness.runner import run_lock

    def manifest(*, offline_cli=None):
        material = study.load(source)
        return {
            **({"corpus": study.material} if study.material else {}),
            "projects": material,
            "journal": sha(output / "history.json"),
            "order": design(material, histories(output, material), study),
            "upstream": upstream_revision(),
            "cli": offline_cli or sha(cli),
            "scripts": {
                str(p.relative_to(HERE)): sha(p)
                for base in (
                    HERE,
                    HERE / "permission",
                    HERE / "comparison",
                    *(HERE / name for name in study.modules),
                )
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
            asyncio.run(
                collect(folder, projects, history, cli, auth, verify, study=study)
            )
        verify()
        study.report(folder, projects, history, partial=args.partial)


if __name__ == "__main__":
    main()
