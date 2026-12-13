import datetime as dt
import shlex
import json
import os
import pathlib
import subprocess
import sys

REQUEST_TIMEOUT_SECS = 15


def utc_now_rfc3339() -> str:
    return dt.datetime.now(dt.timezone.utc).isoformat().replace("+00:00", "Z")


def load_hook_input() -> tuple[dict, str]:
    raw = "" if sys.stdin.isatty() else sys.stdin.read()
    if not raw.strip():
        return {}, ""
    try:
        parsed = json.loads(raw)
    except json.JSONDecodeError:
        return {}, raw.strip()
    if isinstance(parsed, dict):
        return parsed, ""
    return {"raw_input": parsed}, ""


def transcript_excerpt(payload: dict) -> str:
    transcript_path = payload.get("transcript_path") or payload.get("transcriptPath")
    if not transcript_path:
        return ""

    path = pathlib.Path(str(transcript_path)).expanduser()
    if not path.exists() or not path.is_file():
        return ""

    max_lines = int(os.environ.get("MEMORY_HOOK_MAX_TRANSCRIPT_LINES", "80"))
    try:
        lines = path.read_text(encoding="utf-8", errors="replace").splitlines()
    except OSError:
        return ""
    excerpt = lines[-max_lines:]
    if not excerpt:
        return ""
    return "\n".join(excerpt)


def build_content(payload: dict, raw_fallback: str, event_name: str) -> str:
    explicit_content = os.environ.get("MEMORY_HOOK_CONTENT", "").strip()
    excerpt = "" if explicit_content else transcript_excerpt(payload)

    header = [
        f"Hook event: {event_name}",
        f"Captured at: {utc_now_rfc3339()}",
    ]
    for key in ("session_id", "conversation_id", "status", "trigger", "hook_event_name", "custom_instructions"):
        value = payload.get(key)
        if value not in (None, ""):
            header.append(f"{key}: {value}")

    if explicit_content:
        body = explicit_content
    elif excerpt:
        body = f"Transcript excerpt:\n{excerpt}"
    elif raw_fallback:
        body = raw_fallback
    elif payload:
        body = json.dumps(payload, ensure_ascii=False, indent=2, sort_keys=True)
    else:
        body = "No hook payload was provided."

    return "\n".join(header) + "\n\n" + body


def main() -> int:
    event_name = sys.argv[1]
    payload, raw_fallback = load_hook_input()
    content = build_content(payload, raw_fallback, event_name)
    source_type = os.environ.get("MEMORY_HOOK_SOURCE_TYPE", "session_summary").strip() or "session_summary"
    defaults = {"stop": "hook:stop,session_summary",
                "precompact": "hook:precompact,session_summary,emergency_save"}[event_name]
    policy_tags = [
        tag.strip()
        for tag in os.environ.get("MEMORY_HOOK_POLICY_TAGS", defaults).split(",")
        if tag.strip()
    ]

    root = pathlib.Path(__file__).resolve().parents[1]
    cwd = pathlib.Path(os.environ.get("MEMORY_MCP_SERVER_CWD", root)).resolve()
    cmd = shlex.split(os.environ.get("MEMORY_MCP_SERVER_CMD", "cargo run --quiet --bin memory_mcp --"))
    if not cmd:
        return 1
    cmd.extend(["import", "session", "--source-type", source_type, "--t-ref", utc_now_rfc3339()])
    for tag in policy_tags:
        cmd.extend(["--policy-tag", tag])
    env = {key: value for key, value in os.environ.items() if not key.startswith("MEMORY_HOOK_")}
    env.setdefault("SURREALDB_DB_NAME", "memory")
    env.setdefault("SURREALDB_NAMESPACE", "main")
    if not env.get("SURREALDB_URL"):
        env.setdefault("SURREALDB_EMBEDDED", "true")
        env.setdefault("SURREALDB_DATA_DIR", str(cwd / "data" / "surrealdb"))
    try:
        result = subprocess.run(cmd, cwd=cwd, env=env, input=content.encode(),
                                stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                                timeout=REQUEST_TIMEOUT_SECS, check=True)
        receipt = json.loads(result.stdout)
        if not isinstance(receipt, dict) or receipt.get("status") != "success":
            raise ValueError()
    except (OSError, ValueError, subprocess.SubprocessError):
        print(f"memory-{event_name}-hook capture unconfirmed", file=sys.stderr)
        return 1
    if os.environ.get("MEMORY_HOOK_VERBOSE") == "1":
        print(f"memory-{event_name}-hook captured summary")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
