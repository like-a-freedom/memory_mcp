"""Offline transcript diagnostics. Never invoke a tool or infer a verdict."""

import argparse
import json
import sys
from pathlib import Path

if __name__ == "__main__":
    sys.path.insert(0, str(Path(__file__).resolve().parent))

from codex_backend import LIMIT, ConflictingPreview, decode


def replay(folder):
    from harness.runner import digest
    from harness.submission import load_json

    if (folder / "native.json").exists():
        from native_codex import replay_native

        return replay_native(folder)
    ledger = load_json((folder / "cli.json").read_bytes())
    if not 0 < len(ledger) <= LIMIT:
        raise ValueError("Invalid turn count")
    prefix = []
    expected_id = None
    for i, entry in enumerate(ledger, 1):
        prompt = load_json((folder / f"prompt-{i}.json").read_bytes())
        if entry["index"] != i or digest(prompt) != entry["prompt_sha256"]:
            raise ValueError("Invalid prompt ledger")
        frame = load_json(prompt.splitlines()[-1])
        messages = frame["messages"]
        if i == 1:
            tools = frame["tools"]
            names = [t["name"] for t in tools]
            if len(messages) != 1 or messages[0]["role"] != "user":
                raise ValueError("Invalid initial message")
        elif (
            frame["tools"] != tools
            or messages[:-1] != prefix
            or messages[-1]["role"] != "tool"
            or messages[-1]["tool_call_id"] != expected_id
        ):
            raise ValueError("Interaction drift")
        if frame["final_required"] is not (i == LIMIT):
            raise ValueError("Invalid turn boundary")
        events = load_json((folder / f"turn-{i}.json").read_bytes())
        if entry.get("usage") != events[-1].get("usage"):
            raise ValueError("Usage mismatch")
        try:
            answer = decode(events, names if i < LIMIT else [], i)
        except ConflictingPreview:
            if (
                i != len(ledger)
                or entry.get("rejected") != "conflicting_preview"
                or "response_sha256" in entry
            ):
                raise ValueError("Invalid conflict record") from None
            return messages, names, "conflicting_preview", i
        if entry.get("response_sha256") != digest(answer) or "rejected" in entry:
            raise ValueError("Decision mismatch")
        if not answer.get("tool_calls"):
            if i != len(ledger):
                raise ValueError("Extra turn after final")
            return messages, names, "final", i
        (call,) = answer["tool_calls"]
        expected_id = call["id"]
        prefix = [*messages, {k: v for k, v in answer.items() if k != "usage"}]
    raise ValueError("Missing terminal decision")


def summarize(folder):
    from harness.submission import load_json

    messages, names, stop, _ = replay(folder)
    native = folder / "native.json"
    limit = (
        load_json(native.read_bytes())["settings"].get("response_limit", LIMIT)
        if native.exists()
        else LIMIT
    )
    seen = set()
    pending = []
    calls = []
    new_ids = []
    empty = errors = 0
    by_id = {c["id"]: c for m in messages for c in m.get("tool_calls", [])}
    for reply in messages:
        if reply["role"] != "tool":
            continue
        call = by_id[reply["tool_call_id"]]
        calls.append(call["name"])
        body = load_json(reply["content"])
        if isinstance(body, dict) and body.get("isError"):
            errors += 1
            continue
        if call["name"] != "recall":
            continue
        cursor = call["arguments"].get("cursor")
        if cursor in pending:
            pending.remove(cursor)
        if body.get("cursor"):
            pending.append(body["cursor"])
        items = body["items"]
        empty += int(not items)
        ids = {item["id"] for item in items if item.get("id")}
        new_ids.append(len(ids - seen))
        seen.update(ids)
    return {
        "stop": stop,
        "remaining_calls": limit - 1 - len(calls) if stop == "final" else None,
        "recall_available": "recall" in names,
        "calls": calls,
        "errors": errors,
        "new_ids": new_ids,
        "empty_pages": empty,
        "unfollowed_pages": len(pending),
    }


if __name__ == "__main__":
    from pilot import UPSTREAM
    from release import verify

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folders", type=Path, nargs="+")
    args = parser.parse_args()
    verify(UPSTREAM)
    print(json.dumps([summarize(path) for path in args.folders]))
