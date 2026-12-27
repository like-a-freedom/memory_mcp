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
    status = "completed"
    try:
        async with asyncio.timeout(actor.interaction_timeout):
            await actor.interact(request, options, dispatch)
    except (TimeoutError, ToolLimit) as e:
        status = type(e).__name__
    except ValueError as exc:
        if not str(exc).startswith(
            "Codex request failed ("
        ) or ", HTTP=429," not in str(exc):
            raise
        status = "HTTP429"
    save(folder / "writes.json", app.writes)
    save(
        folder / "controller.json",
        {
            **actor.accounting(),
            "elapsed_ms": round((monotonic() - start) * 1000),
            "status": status,
        },
    )


def _interrupted(record, ledger):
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
    if turn.ledger != ledger:
        raise ValueError("Interrupted ledger drift")


def recount(folder, case, project, history, arm):
    _, request, options = inputs(case, project, history, arm)
    record = read(folder / "native.json")
    controller = read(folder / "controller.json")
    if (
        (folder / "reservation").read_text() != str(LIMIT)
        or record["settings"] != options
        or record["text"] != request
        or record["response_limit"] != LIMIT
        or not record.get("isolated_dynamic_tools")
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
        not in ("completed", "TimeoutError", "ToolLimit", "HTTP429")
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
    trace, answer = trajectory(events)
    if not finished:
        answer = None
    elif (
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
    result = assess(case, project, history, trace, writes, answer, comments=comments)
    return {
        "arm": arm,
        "status": controller["status"],
        "elapsed_ms": controller["elapsed_ms"],
        "outcome": answer["outcome"] if answer else None,
        "writes": len(writes),
        "calls": len(trace),
        "responses": len(ledger),
        "charged": len(ledger) if finished else LIMIT,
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
