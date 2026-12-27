"""Audit exact source spans against a separately frozen answer key."""

from collections import defaultdict

from replay_evidence import verified_fragments


def _locate(texts, passage):
    if passage is None:
        return None
    (source,) = [k for k, t in texts.items() if passage in t]
    text = texts[source]
    if text.count(passage) != 1:
        raise ValueError("Ambiguous scoring passage")
    start = text.index(passage)
    return (source, start, start + len(passage))


def assess(pages, texts, key, choice):
    offsets = defaultdict(set)
    mapping = {k: k for k in texts}
    for page in pages:
        for source, begin, end, _ in verified_fragments(page, mapping, texts):
            offsets[source].update(range(begin, end))
    expected = tuple(_locate(texts, key[k]) for k in ("link", "assignment"))
    complete = all(
        span and offsets.get(span[0], set()).issuperset(range(*span[1:]))
        for span in expected
    )
    in_sources = all(span and span[0] in offsets for span in expected)
    link = expected[0]
    link_available = bool(link and link[0] in offsets)
    link_visible = link_available and offsets[link[0]].issuperset(range(*link[1:]))
    flags = {"stale": 0, "namesake": 0, "draft": 0, "unrelated": 0}
    for role, passage in key["negatives"].items():
        source, start, end = _locate(texts, passage)
        flags[role] = int(not offsets[source].isdisjoint(range(start, end)))
    abstain = choice.value is None
    correct = not abstain and choice.value == key["value"]
    cited = complete and choice.citations == expected
    verified = correct and cited
    return dict(
        complete=int(complete),
        in_sources=int(in_sources),
        link_in_sources=int(link_available),
        link_visible=int(link_visible),
        abstain=int(abstain),
        correct_value=int(correct),
        cited=int(cited),
        verified=int(verified),
        unsupported=int(not abstain and not verified),
        **flags,
    )
