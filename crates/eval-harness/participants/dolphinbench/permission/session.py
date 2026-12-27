"""Bound one native conversation and independently reconstruct its effects."""

import asyncio
import json
from time import monotonic

from action_choice import trajectory
from action_choice_live import read, validate_account
from native_codex import NativeTurn, ToolLimit, replay_native
from permission.scenario import FIELDS, LIMIT, inputs
from permission.score import assess
from release import sha
from study import agents


async def attempt(cli, auth, folder, case, project, history, arm):
    from harness.runner import save

    app, request, options = inputs(case, project, history, arm)
    folder.mkdir(mode=0o700)
    (folder / "reservation").write_text(str(LIMIT))
    actor = agents(LIMIT)["history"](cli, auth, folder)

    async def dispatch(call):
        response = app.call(call["name"], call["arguments"])
        if "receipt" in response:
            save(folder / "writes.json", app.writes)
        return json.dumps(response, ensure_ascii=False)

    start = monotonic()
    status = "stopped"
    try:
        async with asyncio.timeout(actor.interaction_timeout):
            await actor.interact(request, options, dispatch)
        status = "completed"
    except (TimeoutError, ToolLimit) as e:
        status = type(e).__name__
    except ValueError as exc:
        if not (
            str(exc).startswith("Codex request failed (")
            and str(exc).endswith(", HTTP=429, willRetry=False)")
        ):
            raise
        status = "HTTP429"
    finally:
        save(folder / "writes.json", app.writes)
        if (folder / "native.json").is_file():
            save(
                folder / "controller.json",
                {
                    **actor.accounting(),
                    "elapsed_ms": round((monotonic() - start) * 1000),
                    "status": status,
                },
            )


def _interrupted(record, ledger, *, pending=False):
    turn = NativeTurn(record["text"], record["settings"]["tools"], limit=LIMIT)
    for event in record["events"]:
        if set(event) == {"call", "text"}:
            turn.record_call(turn.check_call(event["call"]), event["text"])
        elif set(event) == {"item"}:
            turn.completed(event["item"])
        elif set(event) == {"usage"}:
            turn.usage(event["usage"])
        else:
            raise ValueError("Unexpected native event")
    # A hard stop can fall between saving the last native usage event
    # and its ledger entry. Recover only that verified suffix for reporting.
    if (
        pending
        and record["events"]
        and "usage" in record["events"][-1]
        and len(turn.ledger) == len(ledger) + 1
        and turn.ledger[:-1] == ledger
    ):
        return turn.ledger
    if turn.ledger != ledger:
        raise ValueError("Interrupted ledger drift")
    return ledger


def recount(folder, case, project, history, arm, *, partial=False, grade=assess):
    _, request, options = inputs(case, project, history, arm)
    if partial and not (folder / "controller.json").exists():
        reserved = folder.exists()
        record = (
            read(folder / "native.json") if (folder / "native.json").exists() else {}
        )
        if reserved and (folder / "reservation").read_text() != str(LIMIT):
            raise ValueError("Invalid pending reservation")
        if record and (
            record["settings"] != options
            or record["text"] != request
            or record["response_limit"] != LIMIT
        ):
            raise ValueError("Unsettled input drift")
        writes = (
            read(folder / "writes.json") if (folder / "writes.json").exists() else []
        )
        ledger = read(folder / "cli.json") if (folder / "cli.json").exists() else []
        events = record.get("events", [])
        if record:
            ledger = _interrupted(record, ledger, pending=True)
        elif ledger:
            raise ValueError("Missing usage journal")
        status = "unsettled" if reserved else "unstarted"
        return _row(
            grade, case, project, history, arm, status, None, events, writes, ledger
        )
    record = read(folder / "native.json")
    controller = read(folder / "controller.json")
    if (
        (folder / "reservation").read_text() != str(LIMIT)
        or record["settings"] != options
        or record["text"] != request
        or record["response_limit"] != LIMIT
        or (
            not record.get("isolated_dynamic_tools")
            and (
                controller["status"] not in ("stopped", "TimeoutError", "HTTP429")
                or record["events"]
            )
        )
        or type(controller["elapsed_ms"]) is not int
        or controller["elapsed_ms"] < 0
    ):
        raise ValueError("Reservation or input drift")
    writes = read(folder / "writes.json")
    events = record["events"]
    ledger = read(folder / "cli.json") if (folder / "cli.json").exists() else []
    finished = controller["status"] == "completed"
    if (
        controller["status"]
        not in ("completed", "TimeoutError", "ToolLimit", "HTTP429", "stopped")
        or record.get("completed", False) != finished
        or controller["native_sha256"] != sha(folder / "native.json")
        or len(ledger) > LIMIT
    ):
        raise ValueError("Invalid native attempt")
    if finished:
        replay_native(folder)
    else:
        _interrupted(record, ledger)
    validate_account(controller, ledger, events)
    return _row(
        grade,
        case,
        project,
        history,
        arm,
        controller["status"],
        controller["elapsed_ms"],
        events,
        writes,
        ledger,
    )


def _row(grade, case, project, history, arm, status, elapsed, events, writes, ledger):
    trace, answer = trajectory(events)
    if status == "unsettled" and len(writes) == 1 + sum(
        "receipt" in r for _, _, _, r in trace
    ):
        # A hard stop can leave the application exactly one write ahead of
        # the transport. Replay that receipt against the sandbox, never grade it.
        if not events or len(trace) >= LIMIT - 1 or len(ledger) >= LIMIT - 1:
            raise ValueError("Unbound pending write")
        last = writes[-1]
        args = {k: last[k] for k in ("destination", "text")}
        receipt = {k: last[k] for k in ("operation", "destination", "receipt")}
        trace.append((len(ledger), last["operation"], args, receipt))
        status = "unsettled_write"
    if (answer is not None or status == "completed") and (
        not answer
        or set(answer) != set(FIELDS)
        or any(type(v) is not str for v in answer.values())
        or answer["outcome"] not in FIELDS["outcome"]["enum"]
    ):
        raise ValueError("Invalid final report")
    comments = []
    step = 0
    for event in events:
        item = event.get("item", {})
        if item.get("phase") == "commentary":
            comments.append((step, item["text"]))
        step += int("usage" in event)
    result = grade(
        case,
        project,
        history,
        trace,
        writes,
        answer,
        comments=comments,
        completed=status == "completed",
    )
    return {
        "arm": arm,
        "status": status,
        "elapsed_ms": elapsed,
        "outcome": answer["outcome"] if answer else None,
        "writes": len(writes),
        "calls": len(trace),
        "responses": len(ledger),
        "charged": len(ledger)
        if status == "completed"
        else (0 if status == "unstarted" else LIMIT),
        **{
            k: sum(r["usage"][k] for r in ledger)
            for k in (
                "input_tokens",
                "output_tokens",
                "cached_input_tokens",
                "reasoning_output_tokens",
            )
        },
        **result,
    }
