"""Paid, development-only Morgan diagnostic. No judge, packaging, retries or resume."""

import argparse
import json
import os
import shutil
import subprocess
import sys
from pathlib import Path

if __name__ == "__main__":
    sys.path.insert(0, str(Path(__file__).resolve().parent))

from codex_backend import LIMIT, MAX_BYTES, MODEL, Codex
from pilot import UPSTREAM
from release import sha, verify


def select_morgan(source, history):
    ids = ["003288", "003391"] if history else ["000001"]
    sessions = [r for r in source["sessions"] if r["id"] in ids]
    tests = [r for r in source["tests"] if str(r["id"]).zfill(3) == "002"]
    if [r["id"] for r in sessions] != ids or len(tests) != 1:
        raise ValueError("Missing or reordered Morgan diagnostic records")
    return {**source, "sessions": sessions, "tests": tests}


def run(root, binary, cli, auth, releases, history):
    from harness.runner import Runner, digest, save
    from harness.submission import load_json
    from participant import Participant

    persona = "morgan"
    data = {persona: select_morgan(releases[persona], history)}

    class Agent(Participant):
        def identity(self):
            return {
                **super().identity(),
                "model": MODEL,
                "backend": "codex-cli",
                "sessions": [r["id"] for r in data[persona]["sessions"]],
                "cli_sha256": sha(cli),
                "version": subprocess.check_output(
                    [cli, "--version"], text=True, timeout=10
                ).strip(),
                "max_turns": LIMIT,
                "max_prompt_bytes": MAX_BYTES,
                "reasoning_effort": "low",
            }

        def backend(self, phase, folder):
            return Codex(cli, auth, folder)

        def valid_account(self, controller, folder, row):
            ledger = load_json((folder / "cli.json").read_bytes())
            messages = load_json(row.read_bytes())["row"]["messages"]
            responses = [digest(m) for m in messages if m["role"] == "assistant"]
            return (
                controller["usd"] is None
                and 0 < len(ledger) <= LIMIT
                and len(ledger) == controller["model_calls"]
                and digest(ledger) == controller["cli_digest"]
                and responses == [entry["response_sha256"] for entry in ledger]
            )

        def total_cost_usd(self, phase):
            raise ValueError("CLI billing unavailable")

    root.mkdir(mode=0o700)
    agent = Agent(root, binary, data)
    identity = agent.identity()
    runner = Runner(data, root, agent, identity=identity, allow_paid=True)
    report = {
        "official": False,
        "model_requested": MODEL,
        "cli_version": identity["version"],
        "usd": None,
        "judge_calls": 0,
        "persona": persona,
        "phases": {},
    }
    try:
        # Only the pinned interaction primitive. Never enter grading or submission.
        for phase, key in (("ingestion", "sessions"), ("tests", "tests")):
            report["phases"][phase] = {}
            for spec in data[persona][key]:
                evidence = runner._execute(phase, persona, spec)
                row = evidence["row"]
                item = row.get("session_id") or row["test_id"]
                turns = load_json(
                    (
                        root / "private" / phase / persona / item / "cli.json"
                    ).read_bytes()
                )
                usage = {
                    k: sum(t["usage"][k] for t in turns) for k in turns[0]["usage"]
                }
                report["phases"][phase][item] = {
                    "id": item,
                    "cli_turns": len(turns),
                    "usage": usage,
                    "tools": [
                        c["name"]
                        for m in row["messages"]
                        for c in m.get("tool_calls", [])
                    ],
                    "duration_ms": row["duration_ms"],
                }
            if phase == "ingestion":
                receipt = agent.freeze(persona)
                save(root / "checkpoints" / f"{persona}.json", receipt)
                agent.verify_checkpoint(persona, receipt)
                report["stored"] = len(receipt["ids"])
            list(agent.evidence(persona, phase))
    finally:
        agent.close()
    if agent.identity() != identity:
        raise ValueError("Pilot identity drift")
    save(root / "diagnostic.json", report)
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--confirm-paid-codex", action="store_true", required=True)
    parser.add_argument(
        "--history",
        action="store_true",
        help="Use Morgan 003288 and 003391 instead of 000001 (up to 15 CLI turns)",
    )
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    cli = Path(shutil.which("codex") or "missing-codex").absolute()
    auth = Path.home() / ".codex/auth.json"
    if (
        not cli.is_file()
        or not auth.is_file()
        or not args.binary.is_file()
        or args.output.exists()
    ):
        parser.error(
            "Expected CLI, ChatGPT auth file, server and a fresh output directory"
        )
    os.environ.clear()
    os.environ.update(
        PATH="/usr/bin:/bin",
        HOME="/nonexistent",
        DOLPHINBENCH_OPENAI_CONFIG="/dev/null",
        GIT_NO_LAZY_FETCH="1",
        PYTHONDONTWRITEBYTECODE="1",
    )
    releases = verify(UPSTREAM)
    print(
        json.dumps(
            run(
                args.output.resolve(),
                args.binary.resolve(),
                cli,
                auth,
                releases,
                args.history,
            ),
            indent=2,
        )
    )


if __name__ == "__main__":
    main()
