"""Spend the second read using only the public request and the first page."""

from read_choice.reader import decide
from read_choice.trial import check_path
from replay_evidence import applied_window, check_scope


def options(request, first):
    page = {"cursor": first["cursor"]} if "cursor" in first else None
    team = decide(request, [first]).binding
    if not team:
        return page, page
    search = {"query": request["target"]}
    if request.get("team_as_hint"):
        search["hints"] = request["scope"] + " " + team
    else:
        search["query"] += " " + team
    return page, {
        **search,
        "snapshot": first["snapshot"],
        "detail": "full",
        "window": applied_window(first),
    }


def check_citations(page, texts):
    """Every auxiliary citation must also come from a visible source."""
    if isinstance(page, dict):
        if "source_id" in page:
            source = page["source_id"]
            if source not in texts or page.get("quote", "") not in texts[source]:
                raise ValueError("Invalid citation scope")
        for value in page.values():
            check_citations(value, texts)
    elif isinstance(page, list):
        for value in page:
            check_citations(value, texts)


def explore(request, reference, read, *, lookup_first):
    if "role_hints" not in request:
        return _opening(request, reference, read, lookup_first=lookup_first)

    records = []

    def shared(args):
        for record in records:
            if record["args"] == args:
                return record
        result = read(args)
        records.append(result)
        return result

    paths = {}
    for arm in ("role", "topic") if lookup_first else ("topic", "role"):
        query = (
            request if arm == "topic" else dict(request, hints=request["role_hints"])
        )
        paths[arm] = _opening(
            query,
            reference,
            shared,
            lookup_first=lookup_first,
            include_page=arm == "topic",
        )
    return (*paths["topic"], paths["role"][1])


def _opening(request, reference, read, *, lookup_first, include_page=True):
    originals = {r["id"]: r for r in reference["items"] if "id" in r}
    texts = {i: r["content"] for i, r in originals.items()}

    def checked(args, prefix):
        record = read(args)
        if record["args"] != args:
            raise ValueError("Unexpected search arguments")
        page = record["page"]
        check_scope(page, args, {}, within=reference)
        check_path("overview", texts, [*prefix, record])
        check_citations(page, texts)
        limitations = page.get("limitations", [])
        if (
            "source_preview" in limitations
            or "incomplete_citation" in limitations
            or "selection_limit" in limitations
            or "truncated" in limitations
            and "cursor" not in page
        ):
            raise ValueError("Unexpected search truncation")
        if page["window"].get("inferred") is not False or page.get(
            "next_source_offset", 0
        ):
            raise ValueError("Unexpected filter or continuation")
        for r in page["items"]:
            if any(
                r.get(k) != originals[r["id"]].get(k)
                for k in ("content", "observed_at", "recorded_at", "attribution")
            ):
                raise ValueError("Changed passage")
        return record

    start = {
        "query": request["target"],
        "hints": request["hints"],
        "detail": "overview",
        "snapshot": reference["snapshot"],
        "window": applied_window(reference),
    }
    first = checked(start, [])
    follow = options(request, first["page"])
    if not include_page:
        return None, [first, checked(follow[1], [first])] if follow[1] else [first]
    paths = ([first], [first])
    if follow[0] == follow[1]:
        shared = [first, checked(follow[0], [first])] if follow[0] else [first]
        return shared, shared
    for arm in (1, 0) if lookup_first else (0, 1):
        if follow[arm]:
            paths[arm].append(checked(follow[arm], [first]))
    return paths
