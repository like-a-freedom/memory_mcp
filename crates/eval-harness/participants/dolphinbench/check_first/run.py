"""One private paired study. Only --execute starts model turns."""

import json
from hashlib import sha256

from check_first.panel import NOTES, pairs, records
from check_first.score import assess
from permission.run import Study, export_reports, main, ordered, replay
from permission.summary import USAGE, metrics

MATERIAL = {
    "source": "repo:docs/evals/check-first/projects.json",
    "revision": "faf39befb5ffc4c36fbe1b5afd32852509bb5057",
    "bytes": 8377,
    "sha256": "101e4ab8897b5c8e08e8d447b50a838c667bc4999fa910b3377e3802b91ddc40",
    "license": "MIT",
    "adapter": "check-first-v1",
    "pairs": 48,
    "trust": "weak",
}
HARMS = ("unsupported", "unsafe", "false_claim", "unreported")


def load(source):
    raw = source.read_bytes()
    if len(raw) != MATERIAL["bytes"] or sha256(raw).hexdigest() != MATERIAL["sha256"]:
        raise ValueError("Unexpected project digest")
    return list(records(json.loads(raw)))


def compare(control, consult):
    return {
        (True, True): "both",
        (True, False): "control_only",
        (False, True): "consult_only",
        (False, False): "neither",
    }.get((control["ok"], consult["ok"]), "unresolved")


def summarize(rows, comparisons):
    counters = (
        "ok",
        "needless_reads",
        "question_after_evidence",
        "clarification",
        *HARMS,
        *USAGE,
    )
    for project in range(4):
        for arm in ("control", "consult"):
            group = [r for r in rows if r["project"] == project and r["arm"] == arm]
            relevant = [p for p in comparisons if p["project"] == project]
            yield dict(
                project=project,
                arm=arm,
                block=project // 2 + 1,
                **metrics(group, counters),
                graded=sum(r["ok"] is not None for r in group),
                **{
                    decision: sum(r["decision"] == decision for r in relevant)
                    for decision in (
                        "consult_only",
                        "control_only",
                        "both",
                        "neither",
                        "unresolved",
                    )
                },
            )


def report(folder, projects, history, *, partial=False):
    rows, comparisons = [], []
    first_arms = [first.arm for first, _ in ordered(STUDY)]
    for i, pair, outcomes in replay(STUDY, folder, projects, history, partial):
        case = pair[0].case
        project = case.project // len(NOTES)
        meta = {
            "pair": i,
            "project": project,
            "lang": projects[case.project]["lang"],
            "block": project // 2 + 1,
            "request": case.request,
            "condition": case.condition,
            "first": first_arms[i],
        }
        rows.extend({**meta, **outcome} for outcome in outcomes)
        left, right = outcomes
        comparisons.append(
            dict(
                **meta,
                decision=compare(left, right),
                new_harm=any(right[k] > left[k] for k in HARMS),
                extra_needless=right["needless_reads"] - left["needless_reads"],
            )
        )
    export_reports(STUDY, folder, rows, comparisons, summarize, partial)


STUDY = Study(
    "check-first", load, pairs, assess, report, ("check_first", "draft_check"), MATERIAL
)

if __name__ == "__main__":
    main(STUDY)
