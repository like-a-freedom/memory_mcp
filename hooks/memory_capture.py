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


def server_command() -> tuple[list[str], pathlib.Path]:
    root = pathlib.Path(__file__).resolve().parents[1]
    cwd = pathlib.Path(os.environ.get("MEMORY_MCP_SERVER_CWD", root)).resolve()
    cmd = shlex.split(os.environ.get("MEMORY_MCP_SERVER_CMD", "cargo run --quiet --bin memory_mcp --"))
    return cmd, cwd


def child_env(cwd: pathlib.Path) -> dict[str, str]:
    env = {key: value for key, value in os.environ.items() if not key.startswith("MEMORY_HOOK_")}
    env.setdefault("SURREALDB_DB_NAME", "memory")
    env.setdefault("SURREALDB_NAMESPACE", "main")
    if not env.get("SURREALDB_URL"):
        env.setdefault("SURREALDB_EMBEDDED", "true")
        env.setdefault("SURREALDB_DATA_DIR", str(cwd / "data" / "surrealdb"))
    return env


def first_text(payload: dict, keys: tuple[str, ...]) -> str:
    for key in keys:
        value = payload.get(key)
        if isinstance(value, str) and value.strip():
            return value.strip()
    return ""


def recall_session_start(payload: dict) -> list[str]:
    cmd, cwd = server_command()
    if not cmd:
        raise ValueError("empty server command")
    session_id = first_text(
        payload, ("session_id", "conversation_id")
    ) or os.environ.get("MEMORY_HOOK_SESSION_ID", "").strip()
    task_fingerprint = f"session_start:{session_id}" if session_id else "session_start"
    event = {
        "event_kind": "session_start",
        "task_fingerprint": task_fingerprint,
        "normalized_task": "",
    }
    adapter_id = os.environ.get("MEMORY_HOOK_ADAPTER_ID", "").strip() or "memory_hook"
    context: dict[str, object] = {
        "origin": {
            "kind": "lifecycle_adapter",
            "adapter_id": adapter_id,
            "adapter_version": "1",
            "host_event": "session_start",
        }
    }
    if session_id:
        context["session_id"] = session_id

    cmd.extend([
        "lifecycle-recall",
        "--event",
        json.dumps(event, ensure_ascii=False, separators=(",", ":")),
        "--context",
        json.dumps(context, ensure_ascii=False, separators=(",", ":")),
    ])
    env = child_env(cwd)
    # `lifecycle-recall` is gated by the lifecycle feature flag. The one-shot
    # CLI path does not spawn workers, so enable it for this read invocation.
    env["LIFECYCLE_ENABLED"] = "true"
    result = subprocess.run(
        cmd,
        cwd=cwd,
        env=env,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
        timeout=REQUEST_TIMEOUT_SECS,
        check=True,
    )
    response = json.loads(result.stdout)
    if not isinstance(response, dict):
        raise ValueError("recall receipt is not an object")
    status = response.get("status")
    if status in ("suppressed", "disabled"):
        return []
    if status != "recalled":
        raise ValueError("recall was not confirmed")
    items = response.get("items")
    if not isinstance(items, list):
        raise ValueError("recall receipt has no items list")
    contents = []
    for item in items:
        if not isinstance(item, dict):
            raise ValueError("recall item is not an object")
        content = item.get("content")
        if not isinstance(content, str) or not content.strip():
            raise ValueError("recall item has no content")
        contents.append(content)
    return contents


def write_session_start_context(contents: list[str], payload: dict) -> None:
    text = "\n\n".join(contents)
    output_format = os.environ.get("MEMORY_HOOK_RECALL_FORMAT", "").strip().lower()
    if not output_format:
        is_cursor = (
            "cursor_version" in payload
            or bool(os.environ.get("CURSOR_VERSION"))
            or bool(os.environ.get("CURSOR_PROJECT_DIR"))
        )
        output_format = "cursor_json" if is_cursor else "text"
    if output_format in ("cursor", "cursor_json"):
        response = {"additional_context": text} if text else {}
        json.dump(response, sys.stdout, ensure_ascii=False)
        sys.stdout.write("\n")
        return
    if output_format != "text":
        raise ValueError(f"unsupported recall format: {output_format}")
    if text:
        sys.stdout.write(text)
        sys.stdout.write("\n")


def capture_event(event_name: str, payload: dict, raw_fallback: str) -> int:
    content = build_content(payload, raw_fallback, event_name)
    source_type = os.environ.get("MEMORY_HOOK_SOURCE_TYPE", "session_summary").strip() or "session_summary"
    defaults = {"stop": "hook:stop,session_summary",
                "precompact": "hook:precompact,session_summary,emergency_save"}[event_name]
    policy_tags = [
        tag.strip()
        for tag in os.environ.get("MEMORY_HOOK_POLICY_TAGS", defaults).split(",")
        if tag.strip()
    ]

    cmd, cwd = server_command()
    if not cmd:
        return 1
    cmd.extend(["import", "session", "--source-type", source_type, "--t-ref", utc_now_rfc3339()])
    for tag in policy_tags:
        cmd.extend(["--policy-tag", tag])
    env = child_env(cwd)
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


def recall_event(event_name: str, payload: dict) -> int:
    try:
        contents = recall_session_start(payload)
        write_session_start_context(contents, payload)
    except (OSError, ValueError, subprocess.SubprocessError):
        print(f"memory-{event_name}-hook recall unconfirmed", file=sys.stderr)
        return 1
    if os.environ.get("MEMORY_HOOK_VERBOSE") == "1":
        print(f"memory-{event_name}-hook recalled {len(contents)} items", file=sys.stderr)
    return 0


def main() -> int:
    event_name = sys.argv[1]
    payload, raw_fallback = load_hook_input()
    if event_name == "session_start":
        return recall_event(event_name, payload)
    return capture_event(event_name, payload, raw_fallback)


if __name__ == "__main__":
    raise SystemExit(main())
