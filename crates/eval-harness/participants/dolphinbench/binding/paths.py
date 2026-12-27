"""Spend the second read using only the public request and the first page."""

from read_choice.reader import decide
from replay_evidence import applied_window


def options(request, first):
    page = {"cursor": first["cursor"]} if "cursor" in first else None
    team = decide(request, [first]).binding
    if not team:
        return page, page
    return page, {
        "query": request["target"] + " " + team,
        "snapshot": first["snapshot"],
        "detail": "full",
        "window": applied_window(first),
    }
