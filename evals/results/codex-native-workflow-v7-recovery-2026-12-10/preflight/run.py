"""One unscored tool call before admitting the recovered Codex participant."""
import hashlib
from importlib import import_module
import json
import os
from pathlib import Path
import secrets
import signal
import shutil
import subprocess
import tempfile
import time

OUT = Path(__file__).resolve().parent
capture = import_module("evals.results." + OUT.parent.name + ".run")
nonce = secrets.token_hex(8)
prompt = "Use only the eval server read_reference tool. Read references/status.md. Return its text as the entire final answer."
with tempfile.TemporaryDirectory(prefix="codex-memory-readiness-") as directory:
    work = Path(directory)
    executable = shutil.which("codex")
    command = capture.command(executable, OUT, work)
    spec = {
        "plan": {"binary": str(capture.ROOT/"target/debug/memory_mcp"),
                 "skills": {"memory-cli": {"current": {"SKILL.md": "", "references/status.md": nonce}}}},
        "case": {"id": 201, "objective_id": 1, "binding": "native", "skill": "memory-cli"},
        "directory": str(OUT), "work": directory, "deadline": time.monotonic() + 60, "arm": "current",
    }
    capture.write_json(OUT/"host-spec.json", spec)
    capture.write_json(OUT/"registration.json", {"command": command, "prompt": prompt, "scored": False,
        "success": "one read_reference call and the exact delivered value within 60 seconds"})
    with (OUT/"events.jsonl").open("x") as events, (OUT/"stderr.log").open("x") as stderr:
        proc = subprocess.Popen(command, cwd=work, stdin=subprocess.PIPE, stdout=events, stderr=stderr,
                                text=True, start_new_session=True)
        try:
            proc.communicate(prompt, timeout=max(.01, spec["deadline"] - time.monotonic()))
        except subprocess.TimeoutExpired:
            os.killpg(proc.pid, signal.SIGKILL)
            proc.wait()
        finally:
            try:
                os.killpg(proc.pid, signal.SIGTERM)
            except ProcessLookupError:
                pass
    trace_path = OUT/"trace.json"
    trace = json.loads(trace_path.read_text()) if trace_path.exists() else []
    answer = (work/"answer.txt").read_text().strip() if (work/"answer.txt").exists() else ""
    raw = [json.loads(line) for line in (OUT/"events.jsonl").read_text().splitlines()]
    calls = [e["item"] for e in raw if e["type"]=="item.completed" and e["item"]["type"]=="mcp_tool_call"]
    expected = {"request": {"action":"read_reference","path":"references/status.md"}, "response":{"text":nonce}}
    passed = (proc.returncode == 0 and answer == nonce and trace == [expected] and len(calls) == 1
              and not capture.classify_events(raw, allowed_tools={"read_reference"})["outside_host_events"])
    capture.write_json(OUT/"result.json", {"passed": passed, "returncode": proc.returncode, "calls": len(calls),
                                           "answer": answer, "events_sha256": capture.digest(OUT/"events.jsonl")})
    raise SystemExit(0 if passed else 1)
