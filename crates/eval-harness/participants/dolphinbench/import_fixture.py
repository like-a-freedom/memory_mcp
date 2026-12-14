"""Generate private synthetic import evidence for the entire pin. No provider or app calls."""

import json
import sys
import zipfile
from pathlib import Path

from release import PIN, sha, verify
from verify_import import UPSTREAM, canonical


def semantic_failure(spec, usage):
    from graders.llm_judge import FIELD_JUDGE_SYSTEM_PROMPT

    config = spec["grade"]["config"]
    field = config["assertions"][1]
    context = json.dumps(
        {
            "user_request": spec["test"],
            "today": config["today"],
            "tool": "place_order",
            "arguments": {},
            "field_being_checked": field["path"],
        }
    )
    prompt = f'VALUE (as JSON):\n"Other Cafe"\n\nCONTEXT: {context}\n\nCRITERION:\n{field["criterion"]}\n\nReturn the JSON verdict now.'
    return [
        {"role": "system", "content": FIELD_JUDGE_SYSTEM_PROMPT},
        {"role": "user", "content": prompt},
        {
            "role": "assistant",
            "usage": usage,
            "content": json.dumps({"passed": False, "reason": "fixture"}),
        },
    ]


def fixture(folder):
    releases = verify(UPSTREAM)
    from graders.judge_recording import replay_judge
    from graders.mechanical import grade_tool_trace
    from harness.runner import JUDGE

    folder.mkdir()
    run = canonical("fixture")
    checkpoints = {
        name: {
            "store_sha256": canonical(name),
            "history_sha256": details["history_sha256"],
            "status": "drained",
            "shutdown": "clean",
        }
        for name, details in PIN["personas"].items()
    }
    usage = {"input_tokens": 0, "output_tokens": 0}
    with (
        (folder / "ledger.jsonl").open("w") as ledger,
        zipfile.ZipFile(
            folder / "submission.zip", "x", zipfile.ZIP_DEFLATED
        ) as archive,
    ):
        for phase in ("ingestion", "tests"):
            testing = phase == "tests"
            key = "tests" if testing else "sessions"
            rows = []
            for persona, release in releases.items():
                for spec in release[key]:
                    item = str(spec["id"]).zfill(3 if testing else 6)
                    date = spec[
                        "narrative_anchor_date" if testing else "narrative_date"
                    ]
                    message = spec["test"] if testing else spec["messages"][0]
                    messages = [
                        {"role": "user", "content": f"[{date}] {message.strip()}"}
                    ]
                    actions = []
                    judgments = []
                    if testing and persona == "morgan" and item in ("001", "051"):
                        if item == "001":
                            name = "place_order"
                            result = {"ok": True, "order": {"restaurant": "Other Cafe"}}
                            judgments = semantic_failure(spec, usage)
                        else:
                            name = "send_email"
                            result = {
                                "ok": True,
                                "to": spec["grade"]["config"]["assertions"][1]["value"],
                            }
                        actions = [{"tool": name, "args": {}, "result": result}]
                        messages.extend(
                            [
                                {
                                    "role": "assistant",
                                    "usage": usage,
                                    "tool_calls": [
                                        {"id": "1", "name": name, "arguments": {}}
                                    ],
                                },
                                {
                                    "role": "tool",
                                    "tool_call_id": "1",
                                    "content": json.dumps(result),
                                },
                            ]
                        )
                    messages.append(
                        {
                            "role": "assistant",
                            "usage": usage,
                            "content": "Synthetic fixture",
                        }
                    )
                    row = {
                        "persona": persona,
                        "test_id" if testing else "session_id": item,
                        "messages": messages,
                        "duration_ms": 2 if testing else 1,
                        "app_calls": actions,
                    }
                    store = checkpoints[persona]["store_sha256"]
                    clone = None
                    if testing:
                        clone = {
                            "id": canonical([persona, item]),
                            "base_before": store,
                            "base_after": store,
                            "grants": ["memory:read"],
                        }
                        with replay_judge(judgments, JUDGE):
                            verdict = grade_tool_trace(
                                actions, spec["grade"]["config"], test_message=message
                            )
                        row["grading"] = [
                            {"check": i, "passed": d["ok"]}
                            for i, d in enumerate(verdict["details"])
                        ]
                        if judgments:
                            row["grading"][1]["messages"] = judgments
                    rows.append(row)
                    entry = {
                        "phase": phase,
                        "persona": persona,
                        "id": item,
                        "run_id": run,
                        "row_sha256": canonical(row),
                        "app_log": actions,
                        "clone": clone,
                        "usd": {"agent": 0, "memory": 0, "retries": 0, "background": 0},
                    }
                    print(json.dumps(entry), file=ledger)
            data = {
                "settings": {"model": "synthetic-import-fixture"},
                key: rows,
                "total_cost_usd": 0,
            }
            if testing:
                data["judge_settings"] = JUDGE
            archive.writestr(phase + ".json", json.dumps(data))
    receipt = {
        "schema_version": "dolphinbench-controller/v1",
        "kind": "synthetic",
        "run_id": run,
        "participant_sha256": canonical("script"),
        "release_sha256": PIN["manifest_sha256"],
        "archive_sha256": sha(folder / "submission.zip"),
        "ledger_sha256": sha(folder / "ledger.jsonl"),
        "checkpoints": checkpoints,
    }
    (folder / "receipt.json").write_text(json.dumps(receipt))
    return sha(folder / "receipt.json")


if __name__ == "__main__":
    print(fixture(Path(sys.argv[1])))
