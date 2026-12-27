"""Cross changes of team and destination with topical crowding."""

import json

from binding.panel import INPUTS as BASE
from binding.panel import questions, register

INPUTS = BASE.parent / "responsibility"
VARIANTS = ({"crowded": False}, {"crowded": True})


def material(f, layout, crowded):
    rows = register(f)
    head = f["heading"] + " "
    outside = f["aside"] + " "
    front = head + rows["link"] + " " + rows["initial"]
    topic = f["common"] + " "
    if layout == "ambiguous":
        front += " " + rows["rival"] + " " + rows["alternate"]
    if layout == "reverse":
        front = head + rows["initial"]
    prefix = topic if layout.endswith("-in") or layout == "reverse" else outside
    change = layout.split("-")[0]
    updates = {
        "destination": [rows["revision"]],
        "transfer": [rows["transfer"] + " " + rows["alternate"]],
        "split": [rows["transfer"], rows["alternate"]],
        "simultaneous": [
            " ".join(rows[k] for k in ("revision", "transfer", "alternate"))
        ],
        "current": [],
        "ambiguous": [],
        "conflict": [rows["conflict"]],
        "missing": [rows["transfer"]],
        "reverse": [rows["link"]],
    }[change]
    notes = [front, *(f["margins"] if crowded else [])]
    changes = [prefix + update for update in updates]
    notes.extend(changes)
    target, team = f["target"], f["team"]
    decoys = {
        "draft": topic + rows["draft"],
        "namesake": outside + f["scope"] + " " + rows["similar"],
        "unrelated": outside
        + f"[{target} | {f['scope']} II | via | {team} | 2 | final]",
    }
    link, assignment, value = json.loads((INPUTS / "answers.json").read_bytes())[layout]
    return {
        "texts": [*notes, *decoys.values()],
        "control": head + team + " " + f["alternate"],
        "withdrawn": head + f"[{target} | {team} | use | {f['other']} | 5 | final]",
        "requests": [{**q, "team_as_hint": True} for q in questions(f)],
    }, {
        "link": rows[link] if link else None,
        "assignment": rows[assignment] if assignment else None,
        "value": f[value] if value else None,
        "negatives": decoys,
        "updates": changes,
        "team": {"link": team, "transfer": f["alternate"], None: None}[link],
    }
