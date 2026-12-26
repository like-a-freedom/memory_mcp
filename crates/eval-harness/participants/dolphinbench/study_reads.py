"""Source visibility on validated calls, with no evaluator-only data sent to the actor."""

from collections import defaultdict
from datetime import datetime

from replay_evidence import verified_fragments
from study_diagnostics import (
    continuation_pages,
    opening_pages,
    reply_timing,
    search_selector,
)


def _events(calls, mapping, texts, origins, anchor):
    """Emit safe counters and private source spans in tool reply order."""
    listed = set().union(*origins)
    linked = set()
    for order, call in enumerate(calls, start=1):
        if call["tool"] != "recall":
            continue
        args = call.get("args", {})
        body = call["result"]
        search = search_selector(args)
        selector = "_".join(search) or next(
            (k for k in ("ids", "cursor") if k in args), "other"
        )
        detail = args.get("detail", "default")
        failed = bool(body.get("isError"))
        counters = {
            "order": order,
            "selector": selector,
            "detail": detail
            if detail in ("overview", "brief", "standard", "full", "default")
            else "other",
            "window_requested": int("window" in args),
            "bound": int("snapshot" in args),
            "dated": int("valid_at" in args),
            "clock_conflict": int(
                "snapshot" in args and ("known_at" in args or "valid_at" in args)
            ),
            "failed": int(failed),
            "client_rejected": int(failed and body.get("origin") == "client"),
            "invalid_arguments": int(
                failed
                and (body.get("structuredContent") or {}).get("code")
                == "invalid_arguments"
            ),
        }
        if failed:
            yield counters, ()
            continue
        fragments = verified_fragments(
            body, mapping, texts, allow_unavailable=selector in ("ids", "cursor")
        )
        primary = {key for key, _, _, extra in fragments if not extra}
        previews = {key for key, _, _, extra in fragments if extra}
        hits = {i for i, ids in enumerate(origins) if not ids.isdisjoint(primary)}
        limits = body.get("limitations", [])
        counters.update(
            filtered=int(bool(body.get("window"))),
            ambiguous_axis=int("ambiguous_axis" in limits),
            empty=int(not body["items"]),
            primary_items=len(body["items"]),
            listed_primary=len(primary & listed),
            listed_previews=len(previews & listed),
            linked_facts=len(hits),
            new_facts=len(hits - linked),
            more=int("cursor" in body),
            limited=int("selection_limit" in limits),
            partial_only=int("partial_matches_only" in limits),
            partial=int(args.get("include_partial") is True),
            digits=int(any(c.isdigit() for text in search.values() for c in text)),
            same_day=int(
                datetime.fromisoformat(body["valid_at"]).date().isoformat() == anchor
            ),
            source_bytes=sum(
                len(texts[key][start:end].encode())
                for key, start, end, extra in fragments
                if not extra
            ),
        )
        linked.update(hits)
        yield counters, fragments


def read_rows(calls, mapping, texts, origins, anchor, *, prior):
    """Export counters only. A parallel call cannot influence the checked request."""
    for row, _ in _events(calls, mapping, texts, origins, anchor):
        row["when"] = reply_timing(row["order"], prior)
        yield row


def continuation_rows(server, prior, mapping, texts, origins, anchor):
    """Keep earlier and later reads in the same pre-action comparison."""
    before = exposure(prior, mapping, texts, origins, anchor)["facts_with_source"]
    for order, call in continuation_pages(server, prior, mapping, texts):
        args = prior[order - 1]["args"]
        metric, _ = next(_events([call], mapping, texts, origins, anchor))
        after = exposure([*prior, call], mapping, texts, origins, anchor)
        added = after["facts_with_source"] - before
        yield {
            "order": order,
            "selector": "_".join(search_selector(args)) or "cursor",
            "primary_items": metric["primary_items"],
            "source_bytes": metric["source_bytes"],
            "continued": metric["more"],
            "linked_facts": metric["linked_facts"],
            "new_to_prior": added,
            "closes_gap": int(added > 0 and before + added == len(origins)),
        }


def opening_rows(server, prior, mapping, texts, origins, anchor):
    """Compare replacement and one extra read at the same pre-action boundary."""

    def counts(calls):
        return exposure(calls, mapping, texts, origins, anchor)

    listed = set().union(*origins)
    before = counts(prior)["facts_with_source"]
    first = None
    initial = 0
    for label, call in opening_pages(server, prior, mapping, texts):
        metric, fragments = next(_events([call], mapping, texts, origins, anchor))
        hits = metric["linked_facts"]
        single = counts([call])
        if first is None:
            first, initial = call, hits
            combined = single
        else:
            combined = counts([first, call])
        union = combined["facts_with_source"]
        yield {
            "probe": label,
            "primary_items": metric["primary_items"],
            "unlisted_items": sum(
                key not in listed for key, _, _, extra in fragments if not extra
            ),
            "source_bytes": metric["source_bytes"],
            "linked_facts": hits,
            "full": single["facts_with_full_source"],
            "gained": union - initial,
            "lost": union - hits,
            "combined_full": combined["facts_with_full_source"],
            "new_to_prior": counts([*prior, call])["facts_with_source"] - before,
            "limited": metric["limited"],
            "more": metric["more"],
        }


def exposure(calls, mapping, texts, origins, anchor):
    """A fragment establishes visibility of a listed source, not entailment."""
    spans = defaultdict(list)
    previews = set()
    readings = []
    for row, fragments in _events(calls, mapping, texts, origins, anchor):
        readings.append(row)
        for key, start, end, extra in fragments:
            if extra:
                previews.add(key)
            else:
                spans[key].append((start, end))
    valid = [row for row in readings if not row["failed"]]
    searches = [
        row for row in valid if row["selector"] in ("query", "hints", "query_hints")
    ]
    first = searches[0] if searches else {}
    complete = set()
    for key, parts in spans.items():
        until = 0
        for start, end in sorted(parts):
            if start > until:
                break
            until = max(until, end)
        if until == len(texts[key]):
            complete.add(key)
    listed = set().union(*origins)
    return {
        "reads": len(readings),
        "empty_reads": sum(r["empty"] for r in valid),
        "failed_reads": len(readings) - len(valid),
        "failed_snapshot_clocks": sum(
            r["failed"] and r["clock_conflict"] for r in readings
        ),
        "anchor_date_reads": sum(r["same_day"] for r in valid),
        "queries": len(searches),
        "limited_queries": sum(r["limited"] for r in searches),
        "partial_only_queries": sum(r["partial_only"] for r in searches),
        "empty_first_query": first.get("empty"),
        "facts_first_query": first.get("linked_facts"),
        "hint_queries": sum(
            r["selector"] in ("hints", "query_hints") for r in searches
        ),
        "constrained_hint_queries": sum(
            r["selector"] == "query_hints" for r in searches
        ),
        "overview_reads": sum(r["detail"] == "overview" for r in valid),
        "id_reads": sum(r["selector"] == "ids" for r in valid),
        "cursor_reads": sum(r["selector"] == "cursor" for r in valid),
        "partial_queries": sum(r["partial"] for r in valid),
        "snapshot_reads": sum(r["bound"] for r in valid),
        "digit_queries": sum(r["digits"] for r in searches),
        "empty_digit_queries": sum(r["digits"] and r["empty"] for r in searches),
        "distinct_sources": len(spans),
        "listed_sources_seen": len(listed & spans.keys()),
        "listed_sources_with_previews": len(listed & (spans.keys() | previews)),
        "listed_sources_full": len(listed & complete),
        "facts_with_previews": sum(
            not targets.isdisjoint(spans) or not targets.isdisjoint(previews)
            for targets in origins
        ),
        "facts_with_source": sum(not targets.isdisjoint(spans) for targets in origins),
        "facts_with_full_source": sum(
            not targets.isdisjoint(complete) for targets in origins
        ),
    }
