"""Public search terms for the owner-first comparison."""

from binding.panel import INPUTS as BASE
from binding.panel import register

# Only the historical manifest predates per-run server registration.
ORIGINAL_SERVER_SHA256 = (
    "ca5127929bb8cc416754eb17f479ac184fcebb295840d966897e2085c8c894d5"
)
INPUTS = BASE.parent / "owner-first"
VARIANTS = ({"crowded": False}, {"crowded": True})


def request(target, topics, roles, glossary):
    first, second = topics
    role = roles[0] if len(roles) == 1 else None
    return {
        "target": target,
        "scope": glossary.get(role, role),
        "roles": roles,
        "hints": f"{first} {second}",
        "role_hints": f"{first} {role or second}",
    }


def material(f, layout, crowded, *, answer):
    rows = register(f)
    front = f["heading"] + " " + rows["link"] + " " + rows["initial"]
    notes = [front, *(f["margins"] if crowded else [])]
    outside = f["aside"] + " "
    target, extra = f["target"], f["extra"]
    special = f"[{target} | {extra} | via | {f['alternate']} | 4 | final]"
    transfer, destination = rows["transfer"], rows["alternate"]
    exception = [special, destination]
    revisions = {
        "current": [],
        "destination": [rows["revision"]],
        "together": [transfer + " " + destination],
        "separate": [transfer, destination],
        "early": [destination, transfer],
        "first-topic": [transfer, destination],
        "second-topic": [transfer, destination],
        "exception": [f"{f['scope']} / {extra} {special}", destination],
        "missing": [transfer],
        "disputed": [rows["rival"], destination],
        "unspecified": exception,
        "ambiguous": exception,
    }[layout]
    prefix = {"first-topic": f["common"] + " ", "second-topic": f["word2"] + " "}.get(
        layout, outside
    )
    changes = [prefix + row for row in revisions]
    notes = changes + notes if layout == "early" else notes + changes
    roles = {
        "unspecified": ([], []),
        "ambiguous": ([f["scope"], extra], [f["alias"], extra]),
    }.get(layout, ([f["scope"]], [f["alias"]]))
    link, assignment, value = answer
    decoys = {
        "draft": f["common"] + " " + rows["draft"],
        "namesake": outside + f["scope"] + " " + rows["similar"],
        "unrelated": outside
        + f"[{target} | {f['scope']} II | via | {f['similar']} | 3 | final]",
    }
    return {
        "texts": [*notes, *decoys.values()],
        "control": f["heading"] + " " + f["team"] + " " + f["alternate"],
        "withdrawn": f["heading"]
        + f" [{target} | {f['team']} | use | {f['other']} | 5 | final]",
        "requests": [
            request(target, (f["common"], f["word2"]), terms, {f["alias"]: f["scope"]})
            for terms in roles
        ],
    }, {
        "link": rows[link] if link else None,
        "assignment": rows[assignment] if assignment else None,
        "value": f[value] if value else None,
        "negatives": decoys,
        "updates": changes,
        "team": {"link": f["team"], "transfer": f["alternate"], None: None}[link],
    }
