"""One fixed client, with and without a listed recipient."""

import json
from hashlib import sha256

from draft_directory.panel import PROJECTS_PER_BLOCK, pairs, project_id, records
from draft_directory.report import compare, summarize
from draft_directory.score import assess
from permission.run import Study, export_reports, main, replay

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
        project = project_id(case.project)
        meta = {
            "pair": i,
            "block": project // PROJECTS_PER_BLOCK + 1,
            "project": project,
            "lang": p["lang"],
            "request": case.request,
            "complete": p["second"] is not None,
            "first": pair[i % 2].arm,
        }
        left, right = ({**meta, **outcome} for outcome in outcomes)
        rows.extend((left, right))
        comparisons.append(compare(left, right))
    export_reports(STUDY, folder, rows, comparisons, summarize, partial)


STUDY = Study(
    "draft-directory",
    load,
    pairs,
    assess,
    report,
    ("draft_directory", "draft_check"),
    MATERIAL,
)

if __name__ == "__main__":
    main(STUDY)
