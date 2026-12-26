"""Private, after-grade diagnostics. No actor, grader, submission or prompt construction."""

import time
from collections import defaultdict

from raw_history import BATCH
from replay_evidence import applied_window, check_scope, verified_fragments


def _present(value, path):
    """A present null is distinct from an absent path in a candidate call."""
    for key in path.split("."):
        if isinstance(value, dict) and key in value:
            value = value[key]
        elif isinstance(value, list) and key.isdigit() and int(key) < len(value):
            value = value[int(key)]
        else:
            return False
    return True


def _action_results(details):
    groups = defaultdict(list)
    for detail in details:
        action = detail["assertion"].get("action_id")
        if action is not None:
            groups[action].append(detail)
    return {
        action: (i, action_outcome(checks))
        for i, (action, checks) in enumerate(groups.items(), 1)
    }


def _values(check, candidates, blocked, calls):
    if not candidates:
        return "no_call", []
    if check["type"] != "field_llm_judge":
        return "direct", [v["ok"] for v in candidates]
    eligible = [v for v in candidates if v["call_index"] not in blocked]
    if not eligible:
        return "blocked_direct", []
    decisions = [
        v["ok"] for v in eligible if _present(calls[v["call_index"]], check["path"])
    ]
    return ("semantic" if decisions else "field_absent"), decisions


def check_rows(details, requests, votes, calls, *, offered=None):
    """Describe each check without expected values, instructions or observed payloads."""
    actions = _action_results(details)
    blocked = defaultdict(set)
    for detail in details:
        check = detail["assertion"]
        action = check.get("action_id")
        if action is not None and check["type"] != "field_llm_judge":
            blocked[action].update(
                v["call_index"] for v in detail["call_evaluations"] if not v["ok"]
            )
    observed = []
    rows = []
    for order, detail in enumerate(details, 1):
        check = detail["assertion"]
        action = check.get("action_id")
        index, outcome = actions.get(action, (None, ""))
        if action is None:
            stage, values = "global", []
        else:
            stage, values = _values(
                check, detail["call_evaluations"], blocked[action], calls
            )
        if stage == "semantic":
            observed.extend(values)
        rows.append(
            {
                "check": order,
                "action": index,
                "action_outcome": outcome,
                "tool": check.get("tool", ""),
                "tool_available": (
                    int(check["tool"] in offered)
                    if action is not None and offered is not None
                    else None
                ),
                "kind": check["type"],
                "path": check.get("path", ""),
                "stage": stage,
                "evaluated": len(values),
                "positive": sum(values),
                "matched": int(any(values)) if values else None,
                "assigned": int(detail["ok"]),
            }
        )
    decisions = [value for key in requests for value in votes[key]]
    if sorted(decisions) != sorted(observed):
        raise ValueError("Semantic decisions disagree with candidate evaluations")
    return rows


def check_counts(details, requests, votes, calls):
    """Keep per-field evidence separate from all-or-nothing action assignment."""
    rows = check_rows(details, requests, votes, calls)
    semantic = [r for r in rows if r["kind"] == "field_llm_judge"]
    direct = [r for r in rows if r["stage"] == "direct"]
    missed_paths = [r["path"] or r["kind"] for r in direct if not r["matched"]]
    no_call = sum(r["stage"] == "no_call" for r in semantic)
    return {
        "direct_without_call": sum(r["stage"] == "no_call" for r in rows) - no_call,
        "direct_field_hits": len(direct) - len(missed_paths),
        "direct_field_misses": len(missed_paths),
        "unmatched_paths": " ".join(missed_paths),
        "semantic_without_call": no_call,
        "semantic_blocked_direct": sum(
            r["stage"] == "blocked_direct" for r in semantic
        ),
        "semantic_field_absent": sum(r["stage"] == "field_absent" for r in semantic),
        "semantic_reached": sum(r["stage"] == "semantic" for r in semantic),
        "semantic_field_hits": sum(r["matched"] == 1 for r in semantic),
        "judge_inputs": len(requests),
        "semantic_votes": sum(r["evaluated"] for r in semantic),
        "semantic_yes": sum(r["positive"] for r in semantic),
    }


def action_counts(details):
    """Classify whole actions after the pinned grader has assigned distinct calls."""
    actions = _action_results(details)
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
    for _, outcome in actions.values():
        counts[outcome] += 1
    return {"actions": len(actions), **counts}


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


class _ReplayReader:
    """Bound retries to one minute window per arm and task, across all pages."""

    _delays = (1, 2, 4, 8, 16, 30)

    def __init__(self, server, mapping, texts):
        self.server = server
        self.mapping = mapping
        self.texts = texts
        self.throttles = 0

    def read(self, args):
        body = self.request(args)
        verified_fragments(body, self.mapping, self.texts)
        return body

    def request(self, args):
        while True:
            response = self.server.call("recall", args)
            if not response.get("isError"):
                return response["structuredContent"]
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


def _page(server, args, clocks, *, within=None):
    body = server.read(args)
    check_scope(body, args, clocks, within=within)
    return body


def _all_ids(server, first, clocks, *, budget=512, page_digests=None):
    """Keep ordered IDs and, when comparing builds, one digest per visible page."""
    if page_digests is not None:
        from harness.runner import digest

    ids = {}
    seen = set()
    page = first
    while True:
        if page_digests is not None:
            page_digests.append(digest(_visible_page(page)))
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


def _addressed(reader, ids, clocks, window):
    """Only a complete verified primary source establishes direct access."""
    args = {"ids": ids, "detail": "full", **clocks}
    if window:
        args["window"] = window
    expected = {reader.mapping[key] for key in ids}
    offsets = {}
    seen = set()
    hidden = 0
    first = None
    while True:
        page = reader.request(args)
        check_scope(page, args, clocks, within=first)
        if applied_window(page) != window:
            raise ValueError("Addressed window changed")
        for item in page["items"]:
            if item.get("status") == "unavailable":
                if "content" in item or "id" in item:
                    raise ValueError("Identifiable unavailable source")
                hidden += 1
        for key, start, end, extra in verified_fragments(
            page, reader.mapping, reader.texts, allow_unavailable=True
        ):
            if extra or key not in expected or offsets.get(key, 0) != start:
                raise ValueError("Unexpected addressed fragment")
            offsets[key] = end
        cursor = page.get("cursor")
        if cursor is None:
            break
        if cursor in seen or len(seen) >= 511:
            raise ValueError("Invalid addressed continuation")
        seen.add(cursor)
        first = first or page
        args = {"cursor": cursor}
    if hidden != len(expected) - len(offsets):
        raise ValueError("Missing or unexpected unavailable source")
    if any(n != len(reader.texts[k]) for k, n in offsets.items()):
        raise ValueError("Incomplete addressed source")
    return set(offsets), 1 + len(seen)


def reply_timing(order, prior):
    """Classify a reply relative to the first checked request."""
    if prior is None:
        return "no_action"
    return "before" if order <= len(prior) else "not_before"


def _scopes(calls, anchor, prior):
    yield 0, "anchor", {"valid_at": anchor + "T00:00:00Z"}, {}
    for order, call in enumerate(calls, 1):
        if call["tool"] != "recall" or not search_selector(call.get("args", {})):
            continue
        body = call["result"]
        if body.get("isError"):
            continue
        clocks = {k: body[k] for k in ("valid_at", "known_at")}
        yield order, reply_timing(order, prior), clocks, applied_window(body)


def visibility_rows(server, calls, mapping, texts, origins, anchor, *, prior):
    """Read annotated sources by ID after grading. Never expose the IDs."""
    reader = _ReplayReader(server, mapping, texts)
    listed = set().union(*origins)
    ids = sorted(key for key, session in mapping.items() if session in listed)
    for order, when, clocks, window in _scopes(calls, anchor, prior):
        available = set()
        pages = 0
        for start in range(0, len(ids), BATCH):
            visible, count = _addressed(
                reader, ids[start : start + BATCH], clocks, window
            )
            available.update(visible)
            pages += count
        yield {
            "order": order,
            "when": when,
            "same_day": int(clocks["valid_at"][:10] == anchor),
            "filtered": int(bool(window)),
            "listed_sources": len(listed),
            "stored_sources": len(ids),
            "readable_sources": len(available),
            "facts": len(origins),
            "readable_facts": sum(not available.isdisjoint(group) for group in origins),
            "pages": pages,
        }


def can_expand(args):
    return "hints" not in args and not args.get("include_partial")


DEFAULT_WINDOW_PAGES = 256


def split_observations(server, pinned, clocks, days, budget):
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
            if pages >= budget:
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
            ids, count = _all_ids(server, page, clocks, budget=budget - pages)
            pages += count
            if not found.isdisjoint(ids):
                raise ValueError("Observation partitions overlap")
            found.update(ids)
    return found, pages


def selection_stages(
    server,
    request,
    first,
    clocks,
    observation_days,
    window_page_budget,
    *,
    page_digests=None,
):
    """Diagnostic counterfactuals only. Never return broadened evidence to an actor."""
    selected, _ = _all_ids(server, first, clocks, page_digests=page_digests)
    pinned = {"snapshot": first["snapshot"], "detail": "overview"}
    if "window" in request:
        pinned["window"] = applied_window(first) or request["window"]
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
        windowed, pages = split_observations(
            server, search, clocks, observation_days, window_page_budget
        )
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


def _visible_page(page):
    """Only the opaque handles themselves can differ across isolated stores."""
    return {**page, "snapshot": None, "cursor": bool(page.get("cursor"))}


def same_page(left, right):
    return _visible_page(left) == _visible_page(right)


def _reopen(reader, first):
    recorded = first["result"]
    clocks = {k: recorded[k] for k in ("valid_at", "known_at")}
    args = {k: v for k, v in first["args"].items() if k != "snapshot"}
    opening = _page(reader, {**args, **clocks}, clocks)
    if not same_page(opening, recorded):
        raise ValueError("Recorded opening changed")
    return opening, clocks


def continuation_pages(server, calls, mapping, texts):
    """Follow one unused search cursor per chain, using only new handles."""
    pending = {}
    for order, call in enumerate(calls, 1):
        if call["tool"] != "recall" or call["result"].get("isError"):
            continue
        args = call["args"]
        if search_selector(args):
            chain = []
        else:
            chain = pending.pop(args.get("cursor"), None)
            if chain is None:  # Direct reads and their continuations.
                continue
        if cursor := call["result"].get("cursor"):
            if cursor in pending:
                raise ValueError("Ambiguous recorded search cursor")
            pending[cursor] = [*chain, (order, call)]

    reader = _ReplayReader(server, mapping, texts)
    for chain in pending.values():
        opening, clocks = _reopen(reader, chain[0][1])
        seen = set()
        current = opening
        for order, call in chain:
            if not same_page(current, call["result"]):
                raise ValueError("Recorded continuation changed")
            cursor = current["cursor"]
            if cursor in seen:
                raise ValueError("Repeated replay cursor")
            seen.add(cursor)
            args = {"cursor": cursor}
            current = _page(reader, args, clocks, within=opening)
        if current.get("cursor") in seen:
            raise ValueError("Repeated replay cursor")
        yield order, {"tool": "recall", "args": args, "result": current}


def opening_pages(server, calls, mapping, texts):
    """Reopen one query, then vary only wording requirements, detail or page."""
    first = next(
        (
            c
            for c in calls
            if c["tool"] == "recall"
            and not c["result"].get("isError")
            and search_selector(c["args"])
        ),
        None,
    )
    if first is None or set(search_selector(first["args"])) != {"query"}:
        return
    reader = _ReplayReader(server, mapping, texts)
    opening, clocks = _reopen(reader, first)
    yield "original", first
    pinned = {k: v for k, v in first["args"].items() if k not in clocks}
    pinned["snapshot"] = opening["snapshot"]
    optional = dict(pinned)
    optional["hints"] = optional.pop("query")
    optional.pop("include_partial", None)
    variants = [
        ("overview", dict(pinned, detail="overview")),
        ("hints", optional),
        ("hints_overview", dict(optional, detail="overview")),
    ]
    if "cursor" in opening:
        variants.append(("cursor", {"cursor": opening["cursor"]}))
    for label, request in variants:
        page = _page(reader, request, clocks, within=opening)
        yield label, {"tool": "recall", "args": request, "result": page}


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
    window_page_budget=DEFAULT_WINDOW_PAGES,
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
                    "changed_first_pages",
                    "new_nonempty",
                    "prefix_losses",
                    "query_fact_gains",
                    "query_fact_losses",
                ),
                0,
            )
        )
        if candidate_stages:
            stats.update(changed_selections=0, changed_page_chains=0, candidate_pages=0)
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
        if not same_page(page, recorded):
            raise ValueError("Original first page changed")
        ids = [item["id"] for item in page["items"]]
        reference_pages = [] if candidate_stages else None
        strict, pages = _all_ids(original, page, clocks, page_digests=reference_pages)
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
            stats["changed_first_pages"] += not same_page(page, other)
            stats["new_nonempty"] += not ids and bool(found)
            stats["prefix_losses"] += found[: len(ids)] != ids
            stats["query_fact_gains"] += len(facts(found) - facts(ids))
            stats["query_fact_losses"] += len(facts(ids) - facts(found))
            alternate.update(facts(found))
            candidate_previews.update(
                facts(item["id"] for item in other.get("other_matches", []))
            )
            if candidate_stages:
                candidate_pages = []
                strict_ids, expanded_ids, codes, broad, dated, count = selection_stages(
                    candidate,
                    request,
                    other,
                    clocks,
                    observation_days,
                    window_page_budget,
                    page_digests=candidate_pages,
                )
                stats["changed_selections"] += strict_ids != strict
                stats["changed_page_chains"] += candidate_pages != reference_pages
                stats["candidate_pages"] += len(candidate_pages)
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
                candidate_window_page_budget=window_page_budget,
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
