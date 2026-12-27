"""Join the predeclared key only after ranking. Count coverage at both depths."""


def validate(history, key):
    from first_search.search import LETTERS

    counts = {"update": (1, 1), "link": (2, 0), "current": (1, 0), "absent": (0, 0)}
    topic, questions, notes = (
        history["topic"],
        history["questions"],
        history["messages"],
    )
    if (
        set(history) != {"topic", "questions", "messages"}
        or topic != key["topic"]
        or len(questions) != 2
        or len(set(questions)) != 2
        or len(notes) != 6
        or len(set(notes)) != 6
        or not all(type(t) is str and t.strip() for t in (topic, *questions, *notes))
    ):
        raise ValueError("Invalid public history")
    required = key["required"]
    labels = required + key["obsolete"] + key["unrelated"]
    if (
        counts[key["kind"]] != (len(required), len(key["obsolete"]))
        or len(set(labels)) != len(labels)
        or not set(labels) <= set(LETTERS)
    ):
        raise ValueError("Inconsistent source labels")
    for clue, q in zip(key["clues"], questions, strict=True):
        if not clue or clue not in q:
            raise ValueError("Clue absent from question")
    bridge = key["bridge"]
    if (
        bool(bridge) != (key["kind"] == "link")
        or bridge
        and (
            any(bridge.casefold() in t.casefold() for t in (topic, *questions))
            or any(bridge not in notes[LETTERS.index(k)] for k in required)
        )
    ):
        raise ValueError("Invalid bridge between notes")


def compare(key, topic, question):
    result = []
    need = set(key["required"])

    def stale(hits):
        return key["obsolete"] in hits and not need <= hits

    for depth, limit in (("visible", 3), ("full", None)):
        a, b = set(topic[:limit]), set(question[:limit])
        decision = {
            (True, True): "both",
            (True, False): "topic_only",
            (False, True): "question_only",
            (False, False): "neither",
        }[need <= a, need <= b]
        result.append(
            {
                "depth": depth,
                "decision": decision if need else "absent",
                "topic_stale": stale(a),
                "question_stale": stale(b),
                "new_stale": stale(b) and not stale(a),
                "topic_hits": "".join(k for k in key["required"] if k in a),
                "question_hits": "".join(k for k in key["required"] if k in b),
                "lost": "".join(sorted((a - b) & need)),
                "gained": "".join(sorted((b - a) & need)),
                "topic_unrelated": len(a & set(key["unrelated"])),
                "question_unrelated": len(b & set(key["unrelated"])),
            }
        )
    return result


def group(rows):
    first = rows[0]
    meta = {k: first[k] for k in ("history", "block", "kind", "depth")}
    if (
        len(rows) != 4
        or {(r["question"], r["mirror"]) for r in rows}
        != {(0, False), (1, False), (0, True), (1, True)}
        or any(r[k] != value for r in rows for k, value in meta.items())
    ):
        raise ValueError("Mismatched history variants")
    a = sum(r["decision"] in ("topic_only", "both") for r in rows)
    b = sum(r["decision"] in ("question_only", "both") for r in rows)
    return {
        **meta,
        "pairs": len(rows),
        "topic_complete": a,
        "question_complete": b,
        "topic_robust": a == 4,
        "question_robust": b == 4,
        "losses": sum(r["decision"] == "topic_only" for r in rows),
        "gains": sum(r["decision"] == "question_only" for r in rows),
        "new_stale": sum(r["new_stale"] for r in rows),
    }


def _cost(rows):
    from math import ceil
    from statistics import median

    times = sorted(r["us"] for r in rows)
    return dict(
        calls=len(rows),
        median_us=median(times),
        p95_us=times[ceil(0.95 * len(times)) - 1],
        **{
            k: sum(r[k] for r in rows) for k in ("request_bytes", "reply_bytes", "used")
        },
    )


def decision(groups, trials):
    blocks = []
    for block in (1, 2):
        visible = [r for r in groups if r["block"] == block and r["depth"] == "visible"]
        blocks.append(
            {
                "block": block,
                "complete_gain": sum(
                    r["question_complete"] - r["topic_complete"] for r in visible
                ),
                "robust_gain": sum(
                    r["question_robust"] - r["topic_robust"] for r in visible
                ),
            }
        )
    replicated = all(b["complete_gain"] > 0 and b["robust_gain"] > 0 for b in blocks)
    safe = not any(r["losses"] or r["new_stale"] for r in groups)
    topic, question = (
        _cost([r for r in trials if r["arm"] == arm]) for arm in ("topic", "question")
    )
    if topic["calls"] != question["calls"]:
        raise ValueError("Unpaired calls")
    size_ok = 4 * question["reply_bytes"] <= 5 * topic["reply_bytes"]
    time_ok = 4 * question["p95_us"] <= 5 * topic["p95_us"] + 8000
    return {
        "topic": topic,
        "question": question,
        "blocks": blocks,
        "replicated": replicated,
        "safe": safe,
        "size_ok": size_ok,
        "time_ok": time_ok,
        "eligible": replicated and safe and size_ok and time_ok,
    }
