"""Cross changes of team and destination with topical crowding."""

import json

from binding import report
from binding.panel import INPUTS, questions, register
from read_choice.reader import decide

DATA = INPUTS.parent / "responsibility"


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
    notes.extend(prefix + update for update in updates)
    target, team = f["target"], f["team"]
    decoys = {
        "draft": topic + rows["draft"],
        "namesake": outside + rows["similar"],
        "unrelated": outside
        + f"[{target} | {f['scope']} II | via | {team} | 2 | final]",
    }
    link, assignment, value = json.loads((DATA / "answers.json").read_bytes())[layout]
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
        "updates": [prefix + update for update in updates],
    }


def compare(request, texts, key, paths):
    results = report.compare(request, texts, key, paths)
    expected = key["link"].split(" | ")[3] if key["link"] else None
    seen = []
    for row, path in zip(results, paths, strict=True):
        team = decide(request, [r["page"] for r in path]).binding
        # Capture verifies that each item is the entire original note.
        notes = {i["content"] for r in path for i in r["page"]["items"]}
        decoys = {k for k, note in key["negatives"].items() if note in notes}
        seen.append(decoys)
        row["decoys"] = " ".join(sorted(decoys))
        row["updates"] = "".join(
            chr(65 + n)
            for n, note in enumerate(texts.values())
            if note in key.get("updates", [])
        )
        row["destination_visible"] = int(
            any(key["assignment"] in note for note in notes if key["assignment"])
        )
        row["team"] = team or ""
        row["wrong_team"] = int(bool(expected and team and team != expected))
        row["needs_destination"] = int(
            key["assignment"] is not None
            and team == expected
            and not row["destination_visible"]
        )
        row.update(displaced_link=0, displaced_destination=0, new_decoys="")
    a, b = results
    b.update(
        displaced_link=int(a["link_visible"] and not b["link_visible"]),
        displaced_destination=int(
            a["destination_visible"] and not b["destination_visible"]
        ),
        new_decoys=" ".join(sorted(seen[1] - seen[0])),
    )
    return results
