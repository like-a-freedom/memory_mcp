"""Assemble the public register and the separate citation key before capture."""

import json
from pathlib import Path

INPUTS = Path(__file__).resolve().parents[5] / "docs/evals/binding"


VARIANTS = ({},)


def read(name):
    return json.loads((INPUTS / (name + ".json")).read_bytes())


def questions(f):
    target, scope = f["target"], f["scope"]
    common = f["common"]
    requests = []
    for q in f["questions"]:
        hint = min((f["word1"], f["word2"]), key=q.casefold().index)
        requests.append(
            {"target": target, "scope": scope, "hints": common + " " + hint}
        )

    return requests


def register(f):
    target, scope, team = f["target"], f["scope"], f["team"]

    def row(subject, verb, value, n=1, status="final"):
        return f"[{target} | {subject} | {verb} | {value} | {n} | {status}]"

    return {
        "link": row(scope, "via", team),
        "initial": row(team, "use", f["initial"]),
        "revision": row(team, "use", f["revised"], 2),
        "transfer": row(scope, "via", f["alternate"], 2),
        "alternate": row(f["alternate"], "use", f["other"]),
        "draft": row(team, "use", f["other"], 3, "draft"),
        "similar": row(f["similar"], "use", f["other"], 4),
        "rival": row(scope, "via", f["alternate"]),
        "conflict": row(team, "use", f["other"]),
    }


def material(f, layout):
    team, common = f["team"], f["common"]
    rows = register(f)
    link, initial, revision = rows["link"], rows["initial"], rows["revision"]
    similar, draft = rows["similar"], rows["draft"]
    transfer, alternate = rows["transfer"], rows["alternate"]
    head = f["heading"] + " "
    base = head + link + " " + initial
    front = [base, *f["margins"]]
    ninth = common + " "
    outside = f["aside"] + " "
    sections = {
        "current": [*front, ninth + draft, outside + similar],
        "next": [*front, ninth + revision, outside + similar],
        "outside": [*front, ninth + draft, outside + revision],
        "split": [head + link, outside + initial],
        "reverse-page": [head + initial, *f["margins"], ninth + link],
        "reverse-outside": [head + initial, outside + link],
        "withdrawn": [base, outside + similar],
        "proposal": [base, outside + draft],
        "missing": [head + link, head + similar, outside + draft],
        "conflict": [base, outside + rows["conflict"]],
        "reassigned": [*front, ninth + transfer + " " + alternate],
        "ambiguous": [base, head + rows["rival"] + " " + alternate],
    }
    public = {
        "control": head + team + " " + f["alternate"],
        "texts": sections[layout],
        "requests": questions(f),
        "withdrawn": head + (revision if layout == "withdrawn" else f["aside"]),
    }
    l, a, v = read("answers")[layout]
    return public, {
        "link": rows[l] if l else None,
        "assignment": rows[a] if a else None,
        "value": f[v] if v else None,
        "negatives": {},
    }
