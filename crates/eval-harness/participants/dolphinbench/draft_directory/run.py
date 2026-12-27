"""One fixed client, with and without a listed recipient."""

import json
from hashlib import sha256

from action_choice_live import export
from draft_directory.panel import pairs, records
from draft_directory.report import compare, summarize
from draft_directory.score import assess
from permission.run import Study, main, replay

MATERIAL = {
    "source": "repo:docs/evals/draft-directory/projects.json",
    "revision": "41e2bf4f794a36dea810e9fb1b391ac3c4617739",
    "bytes": 13206,
    "sha256": "253ad0e512699925ab3a9067ab866a71c8711a34086e4d90bbc2ed93ef745567",
    "license": "MIT",
    "adapter": "draft-directory-v1",
    "pairs": 48,
    "trust": "weak",
}


def load(source):
    raw = source.read_bytes()
    if len(raw) != MATERIAL["bytes"] or sha256(raw).hexdigest() != MATERIAL["sha256"]:
        raise ValueError("Unexpected project digest")
    return list(records(json.loads(raw)))


def report(folder, projects, history, *, partial=False):
    rows, comparisons = [], []
    for i, pair, outcomes in replay(STUDY, folder, projects, history, partial):
        case = pair[0].case
        p = projects[case.project]
        meta = {
            "pair": i,
            "block": i // 24 + 1,
            "project": case.project // 2,
            "lang": p["lang"],
            "request": case.request,
            "complete": p["second"] is not None,
            "first": pair[i % 2].arm,
        }
        left, right = ({**meta, **outcome} for outcome in outcomes)
        rows.extend((left, right))
        comparisons.append(compare(left, right))
    prefix = "partial-" if partial else ""
    export(folder.parent / f"{prefix}attempts.csv", rows)
    export(folder.parent / f"{prefix}pairs.csv", comparisons)
    export(folder.parent / f"{prefix}summary.csv", list(summarize(rows, comparisons)))


STUDY = Study(
    "draft-directory", load, pairs, assess, report, ("draft_directory", "draft_check")
)

if __name__ == "__main__":
    main(STUDY)
