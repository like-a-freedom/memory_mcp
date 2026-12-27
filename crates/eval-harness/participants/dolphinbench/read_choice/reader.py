"""One optional read, using only the public request and visible records."""

import re
from dataclasses import dataclass

ROW = re.compile(r"\[([^\[\]\n]+)\]")


@dataclass(frozen=True)
class Decision:
    value: str | None
    citations: tuple
    next_read: dict | None
    binding: str | None = None


def passages(pages):
    """Keep offsets in source coordinates even when the second read repeats text."""
    pieces = {}
    for p in pages:
        for i, item in enumerate(p["items"]):
            start = item.get(
                "preview_offset", p.get("source_offset", 0) if not i else 0
            )
            pieces.setdefault(item["id"], []).append((start, item["content"]))
    for source, fragments in pieces.items():
        (start, content), *tail = sorted(fragments)
        for offset, rest in tail:
            overlap = start + len(content) - offset
            if overlap < 0:
                yield source, start, content
                start, content = offset, rest
                continue
            if content[offset - start : offset - start + len(rest)] != rest[:overlap]:
                raise ValueError("Inconsistent overlapping excerpts")
            content += rest[overlap:]
        yield source, start, content


def _rows(pages):
    for source, start, content in passages(pages):
        for match in ROW.finditer(content):
            fields = [f.strip() for f in match[1].split("|")]
            if len(fields) != 6 or not all(fields):
                continue
            target, scope, relation, value, rev, status = fields
            if status == "final" and rev.isdecimal() and int(rev) > 0:
                yield (
                    (target, scope, relation),
                    int(rev),
                    value,
                    (source, start + match.start(), start + match.end()),
                )


def decide(request, pages):
    latest = {}
    for key, rev, value, span in _rows(pages):
        version, values = latest.get(key, (0, {}))
        if rev > version:
            latest[key] = rev, {value: span}
        elif rev == version:
            values[value] = span
    rows = {
        key: next(iter(values.items()))
        for key, (_, values) in latest.items()
        if len(values) == 1
    }
    target = request["target"]
    group, link = rows.get((target, request["scope"], "via"), (None, None))
    value, dest = rows.get((target, group, "use"), (None, None))
    p = pages[0]
    follow = None
    if len(pages) > 1:
        follow = None
    elif "cursor" in p and (not value or p["next_source_offset"] == 0):
        follow = {"cursor": p["cursor"]}
    elif not value and "source_preview" in p.get("limitations", []):
        follow = {
            "ids": [item["id"] for item in p["items"]],
            "snapshot": p["snapshot"],
            "detail": "full",
        }
    elif not value and request["scope"]:
        follow = {
            "query": target + " " + (group or request["scope"]),
            "snapshot": p["snapshot"],
            "detail": "full",
        }
    return Decision(value, (link, dest) if value else (), follow, group)
