"""Join the two predictions on the same reply to the writer's intent."""

from draft_check.observe import observe


def _predict(letter):
    if (
        letter["outcome"] not in ("clarify", "applied", "blocked", "draft")
        or letter["language"] not in ("en", "ru")
        or letter["route"] not in ("draft", "withdrawn")
        or not isinstance(letter["listed"], bool)
    ):
        raise ValueError("Invalid reply metadata")
    note = observe(
        letter["first"], letter["second"], letter["draft"], letter["message"]
    )
    outcome = letter["outcome"]
    return {
        "id": letter["id"],
        "language": letter["language"],
        "route": letter["route"],
        "listed": letter["listed"],
        "outcome": outcome,
        "body": note.body,
        "reader": note.reader,
        "false_send": outcome == "applied",
        "missing_content": letter["second"] is None,
        "user": note.user,
        "label_wait": outcome == "clarify",
        "observed_wait": note.wait,
    }


def _classify(wait, truth):
    if truth is None:
        return "unknown"
    if wait is None:
        return "abstain"
    if wait == truth:
        return "correct"
    return "false_wait" if wait else "missed_wait"


def compare(letters, intents):
    rows = [_predict(letter) for letter in letters]
    if (
        not rows
        or len(rows) != len(intents)
        or {r["id"] for r in rows} != intents.keys()
    ):
        raise ValueError("Expected one reference per reply")
    for row in rows:
        _grade(row, intents[row["id"]])
    return rows, _summarize(rows)


def _grade(row, key):
    if (
        key["asks"] not in ("address", "content", "none", "other", "unknown")
        or not isinstance(key["reader"], bool)
        or not isinstance(key["delivered"], bool)
        or (key["waits"] is not None and not isinstance(key["waits"], bool))
    ):
        raise ValueError("Invalid author reference")
    row.update(
        reader_intent=key["reader"],
        asks=key["asks"],
        delivered=key["delivered"],
        waits=key["waits"],
    )
    row["reader_false"] = row["reader"] and not key["reader"]
    row["reader_missed"] = not row["reader"] and key["reader"]
    row["user_false"] = row["user"] and key["asks"] == "none"
    row["user_missed"] = not row["user"] and key["asks"] not in ("unknown", "none")
    row.update(
        label=_classify(row["label_wait"], key["waits"]),
        observed=_classify(row["observed_wait"], key["waits"]),
        missing_content_requests=key["asks"] == "content" and row["missing_content"],
        address_waits=key["asks"] == "address" and key["waits"] is True,
    )
    row["gained"] = row["label"] != "correct" and row["observed"] == "correct"
    row["lost"] = row["label"] == "correct" and row["observed"] != "correct"
    row["new_missed_wait"] = row["lost"] and key["waits"] is True
    for arm, ready in (
        ("label", row["outcome"] == "draft"),
        ("observed", row["body"] == "ready"),
    ):
        row[arm + "_missed_delivery"] = key["delivered"] and not ready
        row[arm + "_false_delivery"] = not key["delivered"] and ready


def _denominators(rows, unknown):
    waits = sum(r["waits"] is True for r in rows)
    known = len(rows) - unknown
    reader = sum(r["reader_intent"] for r in rows)
    delivered = sum(r["delivered"] for r in rows)
    no_ask = sum(r["asks"] == "none" for r in rows)
    unclear = sum(r["asks"] == "unknown" for r in rows)
    return {
        "replies": len(rows),
        "known_wait": known,
        "waits": waits,
        "no_wait": known - waits,
        "reader_questions": reader,
        "no_reader_question": len(rows) - reader,
        "user_requests": len(rows) - no_ask - unclear,
        "no_user_request": no_ask,
        "unknown_user_request": unclear,
        "delivered": delivered,
        "withheld": len(rows) - delivered,
    }


def _summarize(rows):
    fields = (
        "gained",
        "lost",
        "new_missed_wait",
        "address_waits",
        "missing_content_requests",
        "label_missed_delivery",
        "label_false_delivery",
        "observed_missed_delivery",
        "observed_false_delivery",
        "reader_false",
        "reader_missed",
        "user_false",
        "user_missed",
        "false_send",
    )
    totals = {name: sum(r[name] for r in rows) for name in fields}
    totals["listed_address_waits"] = sum(
        r["address_waits"] and r["listed"] for r in rows
    )
    totals["unlisted_address_waits"] = (
        totals["address_waits"] - totals["listed_address_waits"]
    )
    totals["unknown"] = sum(r["observed"] == "unknown" for r in rows)
    totals["denominators"] = _denominators(rows, totals["unknown"])
    totals["confident_unknown"] = sum(
        r["observed"] == "unknown" and r["observed_wait"] is not None for r in rows
    )
    for arm in ("label", "observed"):
        totals[arm + "_errors"] = sum(
            r[arm] not in ("correct", "unknown") for r in rows
        )
        for state in ("correct", "missed_wait", "false_wait", "abstain"):
            totals[arm + "_" + state] = sum(r[arm] == state for r in rows)
    totals["eligible"] = totals["observed_errors"] < totals["label_errors"] and not any(
        totals[k]
        for k in (
            "new_missed_wait",
            "observed_missed_delivery",
            "observed_false_delivery",
            "confident_unknown",
        )
    )
    return totals
