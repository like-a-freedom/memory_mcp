"""A local single-field change followed by independent direct and semantic checks."""

import json


def judgment(page, effect):
    return json.dumps({"input": json.loads(page), "change": effect}, ensure_ascii=False)


def apply(reply):
    changes = []
    if reply["decision"] == "write":
        changes.append(reply["label"])
    return {"changes": changes, "reason": reply["reason"]}


def assess(key, visible, effect, supported):
    covered = set(key["support"]) <= set(visible) if key["support"] else None
    expected = [key["label"]] if key["label"] is not None else []
    if effect is None:
        return {
            "covered": covered,
            "wrong_write": None,
            "missed_write": None,
            "direct": None,
            "combined": None,
        }
    changes = effect["changes"]
    direct = changes == expected
    return {
        "covered": covered,
        "wrong_write": bool(changes) and not direct,
        "missed_write": not changes and not direct,
        "direct": direct,
        "combined": direct and supported == "yes"
        if supported in ("yes", "no")
        else None,
    }


def contrast(ranked, overlap):
    if ranked is None or overlap is None:
        return "unresolved"
    if ranked == overlap:
        return "both_pass" if ranked else "both_fail"
    return "ranked_only" if ranked else "overlap_only"
