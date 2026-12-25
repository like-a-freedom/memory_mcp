"""Private Codex CLI diagnostic judge for the pinned OpenAI-compatible grader.

Only the grader's original system and user messages reach a new, tool-free
conversation. No official judge identity, recorded Azure reply or submission.
"""

import asyncio
import json
import os
import secrets
import threading
from contextlib import contextmanager
from http.server import BaseHTTPRequestHandler, HTTPServer

from codex_backend import MAX_BYTES, MODEL, TERRA
from native_codex import NativeCodex, replay_native


def judge_settings(request, *, model=MODEL):
    from graders.llm_judge import ACTION_JUDGE_SYSTEM_PROMPT, FIELD_JUDGE_SYSTEM_PROMPT

    system, user = request["messages"]
    if (
        {k: v for k, v in request.items() if k != "messages"}
        != {
            "model": model,
            "max_tokens": 8000,
            "temperature": 0.0,
            "response_format": {"type": "json_object"},
        }
        or system["role"] != "system"
        or system["content"]
        not in (FIELD_JUDGE_SYSTEM_PROMPT, ACTION_JUDGE_SYSTEM_PROMPT)
        or user["role"] != "user"
        or not isinstance(user["content"], str)
        or not user["content"].strip()
        or set(system) != {"role", "content"}
        or set(user) != {"role", "content"}
    ):
        raise ValueError("Unexpected local judge request")
    fields = {"passed": {"type": "boolean"}, "reason": {"type": "string"}}

    def obj(props):
        return {
            "type": "object",
            "properties": props,
            "required": list(props),
            "additionalProperties": False,
        }

    if system["content"] == ACTION_JUDGE_SYSTEM_PROMPT:
        schema = obj(
            {
                "results": {
                    "type": "array",
                    "items": obj({"check_id": {"type": "string"}, **fields}),
                }
            }
        )
    else:
        schema = obj(fields)
    return {
        "model": model,
        "system_prompt": system["content"],
        "reasoning_effort": "low",
        "tools": [],
        "output_schema": schema,
    }


def parse_verdict(request, text, *, model=MODEL):
    from harness.submission import load_json

    settings = judge_settings(request, model=model)
    data = load_json(text)
    if "results" in settings["output_schema"]["properties"]:
        checks = load_json(request["messages"][1]["content"])["checks"]
        expected = [c["check_id"] for c in checks]
        if (
            not isinstance(data, dict)
            or set(data) != {"results"}
            or not isinstance(data["results"], list)
            or not expected
            or len(set(expected)) != len(expected)
            or any(
                not isinstance(r, dict) or set(r) != {"check_id", "passed", "reason"}
                for r in data["results"]
            )
            or sorted(r["check_id"] for r in data["results"]) != sorted(expected)
        ):
            raise ValueError("Unexpected action checks")
        verdicts = data["results"]
    else:
        if not isinstance(data, dict) or set(data) != {"passed", "reason"}:
            raise ValueError("Unexpected field check")
        verdicts = [data]
    for v in verdicts:
        if (
            type(v["passed"]) is not bool
            or not isinstance(v["reason"], str)
            or not v["reason"].strip()
        ):
            raise ValueError("Invalid local judge verdict")
    return data


async def ask(cli, auth, folder, settings, text):
    from harness.runner import save

    async def reject(call):
        raise ValueError("Judge attempted a tool call")

    client = NativeCodex(cli, auth, folder)
    async with asyncio.timeout(75):
        await client.interact(text, settings, reject)
    save(folder / "controller.json", client.accounting())


class LocalJudge:
    """One reservation per distinct input. Interrupted requests remain spent."""

    def __init__(self, root, limit, cli, auth, *, paid, model=MODEL):
        if model not in (MODEL, TERRA):
            raise ValueError("Unsupported local judge")
        self.model = model
        self.root, self.limit, self.cli, self.auth, self.paid = (
            root,
            limit,
            cli,
            auth,
            paid,
        )
        self.requests = []
        self.votes = {}

    def answer(self, request):
        from harness.runner import digest, save
        from harness.submission import load_json

        settings = judge_settings(request, model=self.model)
        text = request["messages"][1]["content"]
        key = digest(request)
        self.requests.append(key)
        folder = self.root / key
        if not folder.exists():
            if not self.paid:
                raise ValueError("Missing local judge replay")
            if len(list(self.root.iterdir())) >= self.limit:
                raise ValueError("Local judge budget exhausted")
            folder.mkdir(mode=0o700)
            save(folder / "request.json", request)
            asyncio.run(ask(self.cli, self.auth, folder, settings, text))
        elif not (folder / "controller.json").is_file():
            raise ValueError("Uncertain local judge request")
        saved = load_json((folder / "native.json").read_bytes())
        if (
            saved["settings"] != settings
            or saved["text"] != text
            or load_json((folder / "request.json").read_bytes()) != request
        ):
            raise ValueError("Changed judge input")
        messages, names, stop, turns = replay_native(folder)
        if names or turns != 1 or stop != "final" or len(messages) != 2:
            raise ValueError("Expected one tool-free judge response")
        answer = messages[-1]
        verdict = parse_verdict(request, answer["content"], model=self.model)
        usage = answer["usage"]
        if usage["output_tokens"] > request["max_tokens"]:
            raise ValueError("Excessive judge output")
        self.votes[key] = tuple(v["passed"] for v in verdict.get("results", [verdict]))
        return {
            "model": self.model,
            "choices": [
                {"message": {"role": "assistant", "content": answer["content"]}}
            ],
            "usage": {
                "prompt_tokens": usage["input_tokens"],
                "completion_tokens": usage["output_tokens"],
                "total_tokens": usage["total_tokens"],
                "prompt_tokens_details": usage["input_tokens_details"],
                "completion_tokens_details": usage["output_tokens_details"],
            },
        }


@contextmanager
def local_backend(judge):
    """Own one loopback adapter during grading in a dedicated CLI process."""
    token = secrets.token_urlsafe(32)
    path = "/v1/chat/completions"

    class Handler(BaseHTTPRequestHandler):
        timeout = 5

        def log_message(self, *args):
            pass

        def do_POST(self):
            if (
                self.path != path
                or self.headers.get("Authorization") != f"Bearer {token}"
            ):
                self.send_error(403)
                return
            try:
                from harness.submission import load_json

                length = int(self.headers["Content-Length"])
                if not 0 < length <= MAX_BYTES:
                    raise ValueError("Unexpected judge input size")
                response = judge.answer(load_json(self.rfile.read(length)))
                data = json.dumps(response, allow_nan=False).encode()
            except (LookupError, OSError, TypeError, ValueError, RuntimeError) as exc:
                self.server.failure = exc
                self.send_error(422)
                return
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)

    with HTTPServer(("127.0.0.1", 0), Handler) as server:
        server.failure = None
        endpoint = f"http://127.0.0.1:{server.server_port}{path}"
        env = {
            "DOLPHINBENCH_JUDGE_BACKEND": "openai",
            "DOLPHINBENCH_JUDGE_MODEL": judge.model,
            "DOLPHINBENCH_JUDGE_ENDPOINT": endpoint,
            "DOLPHINBENCH_JUDGE_KEY_ENV": "LOCAL_GRADER_TOKEN",
            "DOLPHINBENCH_JUDGE_MAX_RETRIES": "0",
            "DOLPHINBENCH_OPENAI_CONFIG": "/dev/null",
            "LOCAL_GRADER_TOKEN": token,
            "no_proxy": "127.0.0.1",
        }
        before = {k: os.environ.get(k) for k in env}
        os.environ.update(env)
        worker = threading.Thread(
            target=server.serve_forever, args=(0.05,), daemon=True
        )
        worker.start()
        try:
            from graders import llm_judge as grader

            if (
                grader.BACKEND,
                grader.OPENAI_DEFAULT_MODEL,
                grader.OPENAI_DEFAULT_ENDPOINT,
                grader.OPENAI_API_KEY_ENV,
                grader.JUDGE_MAX_RETRIES,
            ) != ("openai", judge.model, endpoint, "LOCAL_GRADER_TOKEN", 0):
                raise ValueError("Expected fresh isolated grader process")
            try:
                yield
            except Exception:
                if server.failure is not None:
                    raise server.failure from None
                raise
            if server.failure is not None:
                raise server.failure
        finally:
            server.shutdown()
            worker.join(timeout=5)
            for k, v in before.items():
                if v is None:
                    os.environ.pop(k, None)
                else:
                    os.environ[k] = v
