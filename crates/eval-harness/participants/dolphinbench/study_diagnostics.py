"""Private, after-grade diagnostics. No actor, grader, submission or prompt construction."""

import time
from collections import defaultdict


def action_counts(details):
    """Classify whole actions after the pinned grader has assigned distinct calls."""
    groups = defaultdict(list)
    counts = dict.fromkeys(
        (
            "action_pass",
            "no_call",
            "direct_failed",
            "semantic_failed",
            "no_distinct_call",
            "global_pass",
            "global_fail",
        ),
        0,
    )
    for detail in details:
        action = detail["assertion"].get("action_id")
        if action is None:
            counts["global_pass" if detail["ok"] else "global_fail"] += 1
        else:
            groups[action].append(detail)
    for checks in groups.values():
        counts[action_outcome(checks)] += 1
    return {"actions": len(groups), **counts}


def action_outcome(checks):
    if all(c["ok"] for c in checks):
        return "action_pass"
    if any(c["ok"] for c in checks):
        raise ValueError("Inconsistent action assignment")
    candidates = None
    direct = set()
    eligible = set()
    for c in checks:
        verdicts = {v["call_index"]: v["ok"] for v in c["call_evaluations"]}
        if candidates is None:
            candidates = set(verdicts)
            direct = candidates.copy()
            eligible = candidates.copy()
        if candidates != verdicts.keys() or len(verdicts) != len(c["call_evaluations"]):
            raise ValueError("Inconsistent action candidates")
        passed = {i for i, ok in verdicts.items() if ok}
        eligible &= passed
        if c["assertion"]["type"] != "field_llm_judge":
            direct &= passed
    if not candidates:
        return "no_call"
    if not direct:
        return "direct_failed"
    if not eligible:
        return "semantic_failed"
    return "no_distinct_call"


def verified_fragments(body, mapping, texts, *, allow_unavailable=False):
    """Resolve each visible excerpt against the frozen session, in Unicode scalars."""
    primary = body["items"]
    fragments = []
    for pos, item in enumerate(primary + body.get("other_matches", [])):
        extra = pos >= len(primary)
        if item.get("status") == "unavailable":
            if allow_unavailable and not extra:
                continue
            raise ValueError("Unavailable source in search results")
        key = mapping.get(item.get("id"))
        default = body.get("source_offset") if pos == 0 and not extra else 0
        start = item.get("preview_offset", default)
        text = item.get("content")
        if (
            key not in texts
            or not isinstance(text, str)
            or not text
            or type(start) is not int
            or start < 0
            or not texts[key].startswith(text, start)
        ):
            raise ValueError("Unverified source or fragment")
        fragments.append((key, start, start + len(text), extra))
    return fragments


class _ReplayReader:
    """Bound retries to one minute window per arm and task, across all pages."""

    _delays = (1, 2, 4, 8, 16, 30)

    def __init__(self, server, mapping, texts):
        self.server = server
        self.mapping = mapping
        self.texts = texts
        self.throttles = 0

    def read(self, args):
        while True:
            response = self.server.call("recall", args)
            if not response.get("isError"):
                body = response["structuredContent"]
                verified_fragments(body, self.mapping, self.texts)
                return body
            error = response.get("structuredContent")
            if not (
                response.get("isError") is True
                and isinstance(error, dict)
                and error.get("code") == "rate_limited"
                and error.get("retryable") is True
            ):
                raise ValueError("Replay recall failed")
            if self.throttles == len(self._delays):
                raise ValueError("Replay rate limit persisted")
            time.sleep(self._delays[self.throttles])
            self.throttles += 1


def _window(page):
    """Keep the applied filter when an inferred axis is later made explicit."""
    window = page.get("window") or {}
    return {key: window[key] for key in ("axis", "from", "before") if key in window}


def _page(server, args, clocks, *, within=None):
    body = server.read(args)
    # Compare canonical server timestamps verbatim. Python datetime truncates
    # sub-microsecond differences between two distinct store revisions.
    if any(body.get(k) != v for k, v in clocks.items()):
        raise ValueError("Replay clock drift")
    snapshot = body.get("snapshot")
    if not isinstance(snapshot, str) or not snapshot.strip():
        raise ValueError("Missing replay snapshot")
    expected = within["snapshot"] if within is not None else args.get("snapshot")
    if expected is not None and snapshot != expected:
        raise ValueError("Replay snapshot changed")
    if "cursor" in body and (
        not isinstance(body["cursor"], str) or not body["cursor"].strip()
    ):
        raise ValueError("Invalid replay cursor")
    if "window" in args and not _window(body):
        raise ValueError("Missing applied window")
    if within is not None and _window(body) != _window(within):
        raise ValueError("Replay window changed")
    return body


def _all_ids(server, first, clocks, *, budget=512):
    ids = {}
    seen = set()
    page = first
    while True:
        ids.update(dict.fromkeys(item["id"] for item in page["items"]))
        cursor = page.get("cursor")
        if not cursor:
            return list(ids), len(seen) + 1
        if cursor in seen:
            raise ValueError("Repeated replay cursor")
        if len(seen) + 1 >= budget:
            raise ValueError("Replay traversal budget exhausted")
        seen.add(cursor)
        page = _page(server, {"cursor": cursor}, clocks, within=first)


def search_selector(args):
    """Preserve both parts of a search, without detail or opaque handles."""
    return {key: args[key] for key in ("query", "hints") if key in args}


def can_expand(args):
    return "hints" not in args and not args.get("include_partial")


def split_observations(server, pinned, clocks, days):
    """Partition dated history without changing query terms, order or cutoffs."""
    pending = [days]
    found = set()
    pages = 0
    while pending:
        lo, hi = pending.pop()
        if (hi - lo).days < 2:
            raise ValueError("Selection exceeds a single observation day")
        mid = lo + (hi - lo) // 2
        for start, end in ((lo, mid), (mid, hi)):
            if pages >= 256:
                raise ValueError("Observation partition budget exhausted")
            window = {
                "axis": "observation",
                "from": start.isoformat(),
                "before": end.isoformat(),
            }
            args = dict(pinned, window=window)
            page = _page(server, args, clocks)
            actual = page.get("window") or {}
            if (
                actual.get("axis") != "observation"
                or actual.get("from") != f"{start}T00:00:00Z"
                or actual.get("before") != f"{end}T00:00:00Z"
            ):
                raise ValueError("Unexpected applied window")
            if "selection_limit" in page.get("limitations", []):
                pages += 1
                pending.append((start, end))
                continue
            ids, count = _all_ids(server, page, clocks, budget=256 - pages)
            pages += count
            if not found.isdisjoint(ids):
                raise ValueError("Observation partitions overlap")
            found.update(ids)
    return found, pages


def selection_stages(server, request, first, clocks, observation_days):
    """Diagnostic counterfactuals only. Never return broadened evidence to an actor."""
    selected, _ = _all_ids(server, first, clocks)
    pinned = {"snapshot": first["snapshot"], "detail": "overview"}
    if "window" in request:
        pinned["window"] = _window(first)
    search = dict(pinned, **search_selector(request))
    if "hints" not in request:
        search["include_partial"] = True
    expanded = selected
    page = first
    if selected and can_expand(request):
        page = _page(server, search, clocks, within=first)
        expanded, _ = _all_ids(server, page, clocks)
        if expanded[: len(selected)] != selected:
            raise ValueError("Candidate expansion changed strict prefix")
    windowed, pages = set(), 0
    if (
        observation_days
        and "window" not in request
        and "selection_limit" in page.get("limitations", [])
    ):
        windowed, pages = split_observations(server, search, clocks, observation_days)
        if not windowed.issuperset(expanded):
            raise ValueError("Dated history lost selected IDs")
    if "hints" in request:
        # A first-word probe would change the semantics of optional clues
        # and could drop an explicit requirement in a combined search.
        return selected, expanded, [], [], windowed, pages
    query = request["query"]
    topic, *words = query.split()
    constrained, broad = [], []
    simple_topic = all(part.isalnum() for part in topic.split("-"))
    if (
        topic != query.strip()
        and simple_topic
        and "ambiguous_axis" not in first.get("limitations", [])
    ):
        literals = [word for word in words if any(c.isdigit() for c in word)]
        if literals and len(literals) < len(words):
            probe = " ".join([topic, *literals])
            page = _page(server, dict(pinned, query=probe), clocks, within=first)
            constrained, _ = _all_ids(server, page, clocks)
        page = _page(server, dict(pinned, query=topic), clocks, within=first)
        broad, _ = _all_ids(server, page, clocks)
    return selected, expanded, constrained, broad, windowed, pages


def replay_queries(
    original,
    candidate,
    calls,
    mapping,
    origins,
    *,
    texts,
    candidate_detail=None,
    candidate_stages=False,
    observation_days=None,
):
    """Measure fixed query openings, independent of subsequent model behavior.

    Pinned histories are immutable. Reopen each query at its two recorded
    cutoffs. Original cursors and snapshots never cross process boundaries.
    No fact annotations enter a request.
    """

    original = _ReplayReader(original, mapping, texts)
    if candidate is not None:
        candidate = _ReplayReader(candidate, mapping, texts)

    def facts(ids):
        sessions = {mapping[key] for key in ids}
        return {
            i for i, targets in enumerate(origins) if not targets.isdisjoint(sessions)
        }

    selected, supplemented, literals, topic = set(), set(), set(), set()
    windowed = set()
    window_pages = 0
    previews, candidate_previews = set(), set()
    first, exhausted, expanded, alternate = set(), set(), set(), set()
    stats = dict.fromkeys(("replayed_queries", "original_pages", "expansion_pages"), 0)
    if candidate is not None:
        stats.update(
            dict.fromkeys(
                (
                    "changed_queries",
                    "new_nonempty",
                    "prefix_losses",
                    "query_fact_gains",
                    "query_fact_losses",
                ),
                0,
            )
        )
    for call in calls:
        if call["tool"] != "recall" or call["result"].get("isError"):
            continue
        if not search_selector(call["args"]):
            continue
        recorded = call["result"]
        clocks = {k: recorded[k] for k in ("valid_at", "known_at")}
        args = {k: v for k, v in call["args"].items() if k != "snapshot"}
        opener = {**args, **clocks}
        page = _page(original, opener, clocks)
        if (
            page["items"] != recorded["items"]
            or page.get("other_matches", []) != recorded.get("other_matches", [])
            or bool(page.get("cursor")) != bool(recorded.get("cursor"))
            or page.get("window") != recorded.get("window")
        ):
            raise ValueError("Original first page changed")
        ids = [item["id"] for item in page["items"]]
        strict, pages = _all_ids(original, page, clocks)
        stats["replayed_queries"] += 1
        stats["original_pages"] += pages
        first.update(facts(ids))
        previews.update(facts(item["id"] for item in page.get("other_matches", [])))
        exhausted.update(facts(strict))
        if strict and can_expand(args):
            refine = {k: v for k, v in args.items() if k not in clocks}
            refine.update(snapshot=page["snapshot"], include_partial=True)
            more = _page(original, refine, clocks, within=page)
            supplement, pages = _all_ids(original, more, clocks)
            if supplement[: len(strict)] != strict:
                raise ValueError("Expansion changed strict prefix")
            stats["expansion_pages"] += pages
            expanded.update(facts(supplement))
        if candidate is not None:
            request = (
                {**opener, "detail": candidate_detail} if candidate_detail else opener
            )
            other = _page(candidate, request, clocks)
            if other.get("window") != recorded.get("window"):
                raise ValueError("Candidate applied a different window")
            found = [item["id"] for item in other["items"]]
            stats["changed_queries"] += found != ids
            stats["new_nonempty"] += not ids and bool(found)
            stats["prefix_losses"] += found[: len(ids)] != ids
            stats["query_fact_gains"] += len(facts(found) - facts(ids))
            stats["query_fact_losses"] += len(facts(ids) - facts(found))
            alternate.update(facts(found))
            candidate_previews.update(
                facts(item["id"] for item in other.get("other_matches", []))
            )
            if candidate_stages:
                strict_ids, expanded_ids, codes, broad, dated, count = selection_stages(
                    candidate, request, other, clocks, observation_days
                )
                selected.update(facts(strict_ids))
                supplemented.update(facts(expanded_ids))
                literals.update(facts(codes))
                topic.update(facts(broad))
                windowed.update(facts(dated))
                window_pages += count

    if candidate is not None:
        stats["candidate_throttles"] = candidate.throttles
        if candidate_detail:
            stats["candidate_detail"] = candidate_detail
        stats["candidate_facts_first_page"] = len(alternate)
        stats["candidate_facts_first_page_with_previews"] = len(
            alternate | candidate_previews
        )
        if candidate_stages:
            accepted = set(mapping.values())
            stats.update(
                candidate_facts_after_pages=len(selected),
                candidate_facts_after_expansion=len(supplemented),
                candidate_facts_after_windows=len(supplemented | windowed),
                candidate_window_pages=window_pages,
                candidate_facts_topic_literals=len(literals - supplemented),
                candidate_facts_topic_only=len(topic - supplemented - literals),
                candidate_facts_after_probes=len(
                    supplemented | windowed | literals | topic
                ),
                candidate_facts_unstored=sum(
                    target.isdisjoint(accepted) for target in origins
                ),
            )
    return {
        **stats,
        "original_throttles": original.throttles,
        "facts_first_page": len(first),
        "facts_first_page_with_previews": len(first | previews),
        "facts_after_pages": len(exhausted),
        "facts_after_expansion": len(exhausted | expanded),
    }
