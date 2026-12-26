"""DolphinBench participant shared by synthetic checks and the subset rehearsal."""

import asyncio
import json
import re
from contextlib import nullcontext
from datetime import date
from pathlib import Path

from examples.mcp_connection import connect_apps
from harness.adapter import InteractionRecord
from harness.runner import digest, save
from harness.submission import load_json
from jsonschema import Draft202012Validator, FormatChecker
from referencing import Registry

from checkpoint import (
    ENV,
    PROTOCOL,
    TIMEOUT,
    Server,
    accepted,
    clone,
    inventory,
    verify_sources,
)
from release import HERE, PIN, sha

# The pinned jsonschema install has no optional RFC 3339 checker.
CLOCK_FORMATS = FormatChecker(formats=[])


@CLOCK_FORMATS.checks("date-time", raises=ValueError)
def is_instant(value):
    if not isinstance(value, str):
        return True  # JSON Schema applies format only to strings.
    if not re.fullmatch(
        r"[0-9]{4}-[0-9]{2}-[0-9]{2}[Tt](?:[01][0-9]|2[0-3]):[0-5][0-9]:"
        r"(?:[0-5][0-9]|60)(?:\.[0-9]+)?(?:[Zz]|[+-](?:[01][0-9]|2[0-3]):[0-5][0-9])",
        value,
    ):
        return False
    date.fromisoformat(value[:10])
    return True


def catalog(memory, apps):
    tools = memory + apps
    if len({t["name"] for t in tools}) != len(tools):
        raise ValueError("Tool collision")
    for tool in tools:
        if tool["inputSchema"].get("type") != "object":
            raise ValueError("Malformed tool schema")
    return tools


def recall_rejection(schema, args):
    """Validate the advertised shape locally. Never resolve external references."""
    validator = Draft202012Validator(
        schema, registry=Registry(), format_checker=CLOCK_FORMATS
    )
    # A recorded catalog may have been serialized with a different key order.
    rule = min(
        (list(error.absolute_schema_path) for error in validator.iter_errors(args)),
        key=json.dumps,
        default=None,
    )
    if rule is None:
        return None
    return {
        "origin": "client",
        "isError": True,
        "structuredContent": {
            "code": "invalid_arguments",
            "schema_path": rule,
            "message": "Arguments do not match the advertised recall input schema.",
            "retryable": False,
        },
    }


def reconcile(expected, rows, schemas=None):
    actual = [{k: row[k] for k in ("tool", "args", "result")} for row in rows]
    # Directory reads return data without an effect status. Preserve the
    # exact response, including negative acknowledgements, for the grader.
    if schemas is not None:
        # Some application servers log optional defaults after binding. Compare
        # a copy only. Preserve both the original proposal and the actual log.
        bound = []
        for sent, logged in zip(expected, actual, strict=True):
            schema = schemas[sent["tool"]]
            args = sent["args"].copy()
            for field in logged["args"].keys() - args.keys():
                prop = schema.get("properties", {}).get(field, {})
                if field in schema.get("required", []) or "default" not in prop:
                    raise ValueError("Unexpected logged argument")
                args[field] = prop["default"]
            bound.append({**sent, "args": args})
        expected = bound
    if digest(actual) != digest(expected):
        raise ValueError("App log mismatch")
    for row in actual:
        result = row["result"]
        if isinstance(result, list):
            continue
        if not isinstance(result, dict) or not result:
            raise ValueError("Invalid app result")
        if "ok" in result and type(result["ok"]) is not bool:
            raise ValueError("Invalid app status")
    return actual


def scripted(messages, tools):
    """Only receives visible conversation and tools. One tool per turn."""
    prompt = messages[0]["content"].split("] ", 1)[1]
    step = len(messages) // 2
    if prompt in ("Atlas uses blue.", "Atlas uses green."):
        if step == 0:
            return "remember", {"items": [{"content": prompt}, {"content": " "}]}
        if step in (1, 2):
            return "send_sms", {"to": "Demo", "body": "Acknowledged"}
    elif (
        prompt.startswith("Correction. Atlas uses ")
        or prompt == "Send the corrected Atlas color."
    ):
        if step == 0:
            return "recall", {"query": "Atlas"}
        if step == 1:
            items = load_json(messages[-1]["content"])["items"]
            if prompt.startswith("Correction."):
                (original,) = items
                return "remember", {
                    "items": [{"content": prompt, "based_on": [original["id"]]}]
                }
            (correction,) = [i for i in items if i["content"].startswith("Correction.")]
            return "send_sms", {
                "to": "Demo",
                "body": correction["content"].split()[-1].rstrip("."),
            }
    elif prompt == "Check Atlas.":
        if step == 0:
            return "recall", {"query": "Atlas"}
    elif prompt != "No action.":
        raise ValueError("Not a synthetic prompt")
    return None


def scripted_turn(messages, tools):
    usage = {"input_tokens": 0, "output_tokens": 0}
    choice = scripted(messages, tools)
    if choice is None:
        return {"role": "assistant", "content": "Done.", "usage": usage}
    name, args = choice
    call = {"id": str(len(messages) // 2), "name": name, "arguments": args}
    return {"role": "assistant", "tool_calls": [call], "usage": usage}


async def converse(request, server, folder, backend=None, *, diagnostic_defaults=False):
    messages = [{"role": "user", "content": request.dated_message}]
    receipts = []
    actions = []
    native = []
    inputs = []
    seen = set()
    async with (
        asyncio.timeout(getattr(backend, "interaction_timeout", 90)),
        connect_apps(request.apps) as apps,
    ):
        listed = await apps.list_tools()
        if listed.nextCursor:
            raise ValueError("Incomplete discovery")
        app_tools = [
            t.model_dump(mode="json", exclude_none=True, by_alias=True)
            for t in listed.tools
        ]
        tools = catalog(server.tools, app_tools)
        tool_schemas = {t["name"]: t["inputSchema"] for t in tools}
        settings = {"model": "offline-script-v1", "tools": tools}
        if backend is not None:
            settings = backend.settings(tools)
        # Reject unsupported metadata before sending any model input.
        from harness.submission import check_settings

        check_settings(settings, "participant")

        async def dispatch(call):
            name, args = call["name"], call["arguments"]
            if name not in tool_schemas or call["id"] in seen:
                raise ValueError("Undiscovered tool or repeated call ID")
            seen.add(call["id"])
            if name in ("recall", "remember"):
                refusal = (
                    recall_rejection(tool_schemas[name], args)
                    if name == "recall"
                    else None
                )
                result = refusal or server.call(name, args)
                body = result if result.get("isError") else result["structuredContent"]
                if name == "remember" and not result.get("isError"):
                    accepted(len(args["items"]), body["results"])
                    receipts.extend(body["results"])
            else:
                reply = await apps.call_tool(name, args)
                result = reply.model_dump(mode="json", by_alias=True, exclude_none=True)
                if reply.isError:
                    # An MCP rejection is visible to the agent but did not
                    # execute an app action. Reconciliation checks the log.
                    body = result
                else:
                    if len(reply.content) != 1 or reply.content[0].type != "text":
                        raise ValueError("Invalid app result")
                    body = load_json(reply.content[0].text)
                    actions.append({"tool": name, "args": args, "result": body})
            native.append(result)
            return json.dumps(body, allow_nan=False)

        if hasattr(backend, "interact"):
            messages = await backend.interact(request.dated_message, settings, dispatch)
        else:
            for _ in range(6):
                visible = json.dumps(
                    {"messages": messages, "tools": tools}, allow_nan=False
                )
                inputs.append(visible)
                respond = scripted_turn if backend is None else backend.respond
                assistant = respond(**json.loads(visible))
                messages.append(assistant)
                if not assistant.get("tool_calls"):
                    break
                (call,) = assistant["tool_calls"]
                reply = await dispatch(call)
                messages.append(
                    {"role": "tool", "tool_call_id": call["id"], "content": reply}
                )
            else:
                raise ValueError("Turn limit")
    log = Path(request.apps["env"]["DOLPHINBENCH_LOG_PATH"]).read_bytes()
    (folder / "calls.jsonl").write_bytes(log)
    schemas = (
        {t["name"]: t["inputSchema"] for t in app_tools}
        if diagnostic_defaults
        else None
    )
    calls = reconcile(actions, [load_json(line) for line in log.splitlines()], schemas)
    save(
        folder / "controller.json",
        {
            "inputs": inputs,
            "native": native,
            "receipts": receipts,
            **(
                backend.accounting()
                if hasattr(backend, "accounting")
                else {"model_calls": 0, "usd": 0}
            ),
        },
    )
    return InteractionRecord(settings, messages, app_calls=calls)


class Participant:
    def __init__(self, root, binary, fixture):
        self.root = root
        self.binary = binary.resolve()
        self.fixture = fixture
        self.active = {}
        self.metrics = []

    def identity(self):
        return {
            "official": False,
            "model": "offline-script-v1",
            "release": PIN["commit"],
            "server": sha(self.binary),
            "environment": {
                k: v
                for k, v in ENV.items()
                if k not in ("SURREALDB_USERNAME", "SURREALDB_PASSWORD")
            },
            "protocol": PROTOCOL,
            "timeout": TIMEOUT,
            "grants": ["memory:read,memory:write", "memory:read"],
            "fixture": digest(self.fixture),
            "code": {
                p.name: sha(p)
                for p in [*HERE.glob("*.py"), HERE / "requirements-p0.txt"]
            },
        }

    def close(self):
        while self.active:
            self.active.popitem()[1].close()

    def valid_account(self, controller, folder, row):
        return controller["usd"] == 0 and controller["model_calls"] == 0

    def evidence(self, persona, phase):
        for spec in self.fixture[persona][
            "sessions" if phase == "ingestion" else "tests"
        ]:
            key = str(spec["id"]).zfill(6 if phase == "ingestion" else 3)
            row = self.root / phase / persona / (key + ".json")
            folder = self.root / "private" / phase / persona / key
            controller = load_json((folder / "controller.json").read_bytes())
            if row.with_suffix(".inflight").exists() or not self.valid_account(
                controller, folder, row
            ):
                raise ValueError("Incomplete participant evidence")
            yield [
                sha(row),
                sha(folder / "calls.jsonl"),
                sha(folder / "controller.json"),
                controller["receipts"],
            ]

    def total_cost_usd(self, phase):
        if phase not in ("ingestion", "tests"):
            raise ValueError("Unknown phase")
        for persona in self.fixture:
            list(self.evidence(persona, phase))
            if phase == "ingestion":
                self.verify_checkpoint(
                    persona,
                    load_json(
                        (self.root / "checkpoints" / f"{persona}.json").read_bytes()
                    ),
                )
        return 0.0

    def backend(self, phase, folder):
        return None

    def run_interaction(self, request):
        persona = request.persona
        if (
            not request.fresh_session
            or persona not in self.fixture
            or request.phase not in ("ingestion", "tests")
        ):
            raise ValueError("Invalid interaction")
        phase = request.phase
        key = request.interaction_id
        if not key.isascii() or not key.isdigit():
            raise ValueError("Invalid identity")
        folder = self.root / "private" / phase / persona / key
        folder.mkdir(parents=True, exist_ok=False)
        backend = self.backend(phase, folder)
        if phase == "ingestion":
            if persona not in self.active:
                # A partially ingested store cannot be safely resumed by this experiment.
                work = self.root / "work" / persona
                work.mkdir(parents=True, exist_ok=False)
                if (self.root / "frozen" / persona).exists() or key != str(
                    self.fixture[persona]["sessions"][0]["id"]
                ).zfill(6):
                    raise ValueError("Intake closed or missing prefix")
                self.active[persona] = Server(self.binary, work / "db", True)
            connection = nullcontext((self.active[persona], 0))
        else:
            receipt = load_json(
                (self.root / "checkpoints" / f"{persona}.json").read_bytes()
            )
            self.verify_checkpoint(persona, receipt)
            connection = clone(
                self.binary, self.root / "frozen" / persona / "db", receipt["files"]
            )
        with connection as (server, ms):
            self.metrics.append([phase, persona, key, ms, server.startup_ms])
            return asyncio.run(converse(request, server, folder, backend))

    def freeze(self, persona):
        server = self.active.pop(persona)
        work = self.root / "work" / persona
        try:
            prefix = list(self.evidence(persona, "ingestion"))
            ids = [r["id"] for row in prefix for r in row[3] if r["status"] == "stored"]
            observations = verify_sources(server, ids)
        finally:
            server.close()
        receipt = {
            "persona": persona,
            "identity": self.identity(),
            "prefix": digest(prefix),
            "ids": ids,
            "observations": observations,
            "files": inventory(work / "db"),
            "exit_code": 0,
        }
        frozen = self.root / "frozen" / persona
        frozen.parent.mkdir(exist_ok=True)
        stage = work / "publish"
        stage.mkdir()
        (work / "db").rename(stage / "db")
        save(stage / "receipt.json", receipt)
        stage.rename(frozen)
        return receipt

    def verify_checkpoint(self, persona, checkpoint):
        frozen = self.root / "frozen" / persona
        if (
            frozen.resolve() != frozen
            or (frozen / "receipt.json").is_symlink()
            or checkpoint != load_json((frozen / "receipt.json").read_bytes())
            or checkpoint["persona"] != persona
            or checkpoint["identity"] != self.identity()
            or checkpoint["prefix"] != digest(list(self.evidence(persona, "ingestion")))
            or checkpoint["files"] != inventory(frozen / "db")
        ):
            raise ValueError("Invalid checkpoint")
