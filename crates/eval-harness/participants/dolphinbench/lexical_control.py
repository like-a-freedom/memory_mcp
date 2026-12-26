"""Offline visibility control for small, independently authored raw histories."""

import re

from raw_history import BATCH


def _words(text):
    return set(re.findall(r"\w+", text.casefold()))


def _pages(server, args):
    seen = set()
    for _ in range(512):
        response = server.call("recall", args)
        if response.get("isError"):
            raise ValueError("Recall failed during visibility check")
        page = response["structuredContent"]
        yield page
        cursor = page.get("cursor")
        if not cursor:
            return
        if cursor in seen:
            raise ValueError("Repeated visibility cursor")
        seen.add(cursor)
        args = {"cursor": cursor}
    raise ValueError("Visibility read exceeded page limit")


def lexical_search(server, ids, query, scope):
    """Rank raw text only. Eligibility comes from addressed reads, never search."""
    if not 0 < len(ids) <= BATCH or len(set(ids)) != len(ids):
        raise ValueError("Expected one bounded batch of distinct accepted IDs")
    if set(scope) - {"snapshot", "known_at", "valid_at", "window"}:
        raise ValueError("Unsupported visibility scope")
    texts = dict.fromkeys(ids, "")
    for page in _pages(server, {"ids": ids, "detail": "full", **scope}):
        for index, item in enumerate(page["items"]):
            if item == {"status": "unavailable"}:
                continue
            expected = page.get("source_offset", 0) if index == 0 else 0
            if item["id"] not in texts or len(texts[item["id"]]) != expected:
                raise ValueError("Unexpected source or continuation offset")
            texts[item["id"]] += item["content"]
    terms = _words(query)
    scores = {key: len(_words(text) & terms) for key, text in texts.items()}
    return [
        (key, texts[key])
        for key in sorted(ids, key=scores.get, reverse=True)
        if scores[key]
    ]
