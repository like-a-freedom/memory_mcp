"""Codex app-server protocol checks with controlled CLI and tool events."""

import unittest
from unittest.mock import AsyncMock

from harness.submission import check_messages, token_counts
from native_codex import NativeTurn, dynamic_tools

CATALOG = [
    {"name": "lookup", "description": "Read a note.", "inputSchema": {"type": "object"}}
]
TEXT = "What changed?"
USER = {"type": "userMessage", "content": [{"type": "text", "text": TEXT}]}
ANSWER = {"type": "agentMessage", "phase": "final_answer", "text": "Done"}
RESULT = '{"note":"green"}'


def call(key):
    return {"tool": "lookup", "arguments": {"q": "Atlas"}, "callId": key}


def completed(key):
    return {
        "type": "dynamicToolCall",
        "id": key,
        "tool": "lookup",
        "arguments": {"q": "Atlas"},
        "status": "completed",
        "success": True,
        "contentItems": [{"type": "inputText", "text": RESULT}],
    }


def usage(n):
    def counts(k):
        return {
            "inputTokens": 10 * k,
            "outputTokens": 5 * k,
            "cachedInputTokens": 3 * k,
            "reasoningOutputTokens": k,
            "totalTokens": 15 * k,
        }

    return {"last": counts(1), "total": counts(n)}


class Conversation(unittest.IsolatedAsyncioTestCase):
    def setUp(self):
        self.dispatch = AsyncMock(return_value=RESULT)
        self.turn = NativeTurn(TEXT, dynamic_tools(CATALOG))
        self.turn.completed(USER)

    async def test_parallel_calls_share_one_response_and_keep_dispatch_order(self):
        await self.turn.call(call("a"), self.dispatch)
        await self.turn.call(call("b"), self.dispatch)
        self.turn.completed(completed("b"))
        self.turn.completed(completed("a"))
        self.turn.usage(usage(1))
        self.turn.completed(ANSWER)
        self.turn.usage(usage(2))
        messages = self.turn.finish()
        self.assertEqual(len(check_messages(messages, "test")), 2)
        self.assertEqual(
            [m["tool_call_id"] for m in messages if m["role"] == "tool"], ["a", "b"]
        )
        self.assertEqual(len(self.turn.ledger), 2)
        self.assertEqual(token_counts(messages[1]["usage"])["input_tokens"], 7)

    async def test_unknown_tool_cannot_run(self):
        with self.assertRaises(ValueError):
            await self.turn.call({**call("a"), "tool": "execute"}, self.dispatch)
        self.dispatch.assert_not_awaited()

    async def test_duplicate_call_id_never_repeats_a_side_effect(self):
        await self.turn.call(call("a"), self.dispatch)
        with self.assertRaises(ValueError):
            await self.turn.call(call("a"), self.dispatch)
        self.dispatch.assert_awaited_once()

    async def test_altered_tool_output_is_rejected(self):
        await self.turn.call(call("a"), self.dispatch)
        with self.assertRaises(ValueError):
            self.turn.completed({**completed("a"), "contentItems": []})

    def test_usage_must_reconcile_to_thread_total(self):
        self.turn.completed(ANSWER)
        with self.assertRaises(ValueError):
            self.turn.usage(usage(2))

    def test_assistant_without_usage_cannot_finish(self):
        self.turn.completed(ANSWER)
        with self.assertRaises(ValueError):
            self.turn.finish()

    def test_commentary_is_not_a_terminal_answer(self):
        self.turn.completed({**ANSWER, "phase": "commentary"})
        with self.assertRaises(ValueError):
            self.turn.usage(usage(1))

    def test_rejects_unexpected_native_actions(self):
        with self.assertRaises(ValueError):
            self.turn.completed({"type": "commandExecution"})

    async def test_parallel_overrun_never_dispatches_excess_work(self):
        from native_codex import ToolLimit

        await self.turn.call(call("a"), self.dispatch)
        await self.turn.call(call("b"), self.dispatch)
        await self.turn.call(call("c"), self.dispatch)
        await self.turn.call(call("d"), self.dispatch)
        with self.assertRaises(ToolLimit):
            await self.turn.call(call("e"), self.dispatch)
        self.assertEqual(self.dispatch.await_count, 4)


class Journal(unittest.IsolatedAsyncioTestCase):
    async def asyncSetUp(self):
        from pathlib import Path
        from tempfile import TemporaryDirectory
        from unittest.mock import MagicMock, patch

        from harness.runner import save
        from native_codex import NativeCodex

        self.folder = Path(self.enterContext(TemporaryDirectory()))
        self.backend = NativeCodex(None, None, self.folder)
        client = AsyncMock()
        client.start.return_value = ("T", "A")
        client.read.side_effect = [
            {"method": "item/completed", "params": {"item": USER}},
            {
                "method": "item/tool/call",
                "params": {**call("x"), "threadId": "T", "turnId": "A"},
                "id": 9,
            },
            {"method": "item/completed", "params": {"item": completed("x")}},
            {"method": "thread/tokenUsage/updated", "params": {"tokenUsage": usage(1)}},
            {"method": "item/completed", "params": {"item": ANSWER}},
            {"method": "thread/tokenUsage/updated", "params": {"tokenUsage": usage(2)}},
            {
                "method": "turn/completed",
                "params": {"turn": {"id": "A", "status": "completed"}},
            },
        ]
        connection = MagicMock()
        connection.__aenter__.return_value = client
        with patch("native_transport.isolated", return_value=connection):
            self.messages = await self.backend.interact(
                TEXT, self.backend.settings(CATALOG), AsyncMock(return_value=RESULT)
            )
        save(self.folder / "controller.json", self.backend.accounting())

    def test_journal_replays_the_same_messages_without_clients(self):
        from agent_trace import replay

        self.assertEqual(replay(self.folder), (self.messages, {"lookup"}, "final", 2))

    def test_edited_journal_cannot_be_replayed(self):
        from agent_trace import replay

        path = self.folder / "native.json"
        path.write_text(path.read_text().replace("green", "red"))
        with self.assertRaisesRegex(ValueError, "journal"):
            replay(self.folder)

    def test_truncated_ledger_cannot_be_replayed(self):
        from agent_trace import replay

        (self.folder / "cli.json").write_text("[]")
        with self.assertRaisesRegex(ValueError, "ledger"):
            replay(self.folder)

    async def test_repeated_usage_before_final_message_is_one_boundary(self):
        await self.repeated_usage(usage(1))

    async def test_equal_float_counter_is_not_a_repeat(self):
        duplicate = usage(1)
        duplicate["last"]["outputTokens"] = 5.0
        with self.assertRaisesRegex(ValueError, "Invalid native usage"):
            await self.repeated_usage(duplicate)

    async def repeated_usage(self, duplicate):
        import json
        from unittest.mock import MagicMock, patch

        from native_codex import NativeCodex

        path = self.folder / "repetition"
        path.mkdir()
        backend = NativeCodex(None, None, path)
        client = AsyncMock()
        client.start.return_value = ("T", "A")
        count = {
            "method": "thread/tokenUsage/updated",
            "params": {"tokenUsage": usage(1)},
        }
        client.read.side_effect = [
            {"method": "item/completed", "params": {"item": USER}},
            {
                "method": "item/tool/call",
                "params": {**call("x"), "threadId": "T", "turnId": "A"},
                "id": 9,
            },
            {"method": "item/completed", "params": {"item": completed("x")}},
            count,
            {"method": "item/started", "params": {"item": ANSWER}},
            {"method": "thread/tokenUsage/updated", "params": {"tokenUsage": duplicate}},
            {"method": "item/completed", "params": {"item": ANSWER}},
            {"method": "thread/tokenUsage/updated", "params": {"tokenUsage": usage(2)}},
            {
                "method": "turn/completed",
                "params": {"turn": {"id": "A", "status": "completed"}},
            },
        ]
        connection = MagicMock()
        connection.__aenter__.return_value = client
        with patch("native_transport.isolated", return_value=connection):
            messages = await backend.interact(
                TEXT, backend.settings(CATALOG), AsyncMock(return_value=RESULT)
            )
        self.assertEqual(messages, self.messages)
        self.assertEqual(backend.accounting()["model_calls"], 2)
        self.assertEqual(
            json.loads((path / "native.json").read_bytes())["repeated_usage_after"], [4]
        )

    async def test_unmatched_usage_keeps_evidence_without_accepting_a_response(self):
        import json
        from unittest.mock import MagicMock, patch

        from native_codex import NativeCodex

        path = self.folder / "interrupted"
        path.mkdir()
        backend = NativeCodex(None, None, path)
        client = AsyncMock()
        client.start.return_value = ("T", "A")
        client.read.side_effect = [
            {"method": "item/completed", "params": {"item": USER}},
            {"method": "thread/tokenUsage/updated", "params": {"tokenUsage": usage(1)}},
        ]
        connection = MagicMock()
        connection.__aenter__.return_value = client
        with (
            patch("native_transport.isolated", return_value=connection),
            self.assertRaises(ValueError),
        ):
            await backend.interact(TEXT, backend.settings(CATALOG), AsyncMock())
        journal = json.loads((path / "native.json").read_bytes())
        self.assertEqual(journal["events"], [{"item": USER}, {"usage": usage(1)}])
        self.assertNotIn("completed", journal)
        self.assertFalse((path / "cli.json").exists())


class Transport(unittest.IsolatedAsyncioTestCase):
    async def test_stream_error_keeps_only_the_category_status_and_retry_flag(self):
        from native_transport import Connection

        child = AsyncMock()
        child.stdout.readline.return_value = (
            b'{"method":"error","params":{"willRetry":true,"error":{"message":"private",'
            b'"codexErrorInfo":{"responseStreamDisconnected":{"httpStatusCode":503}}}}}'
        )
        with self.assertRaises(ValueError) as caught:
            await Connection(child, None).read()
        self.assertIn("responseStreamDisconnected", str(caught.exception))
        self.assertIn("503", str(caught.exception))
        self.assertIn("willRetry=True", str(caught.exception))
        self.assertNotIn("private", str(caught.exception))

    def setUp(self):
        from pathlib import Path

        from codex_backend import MODEL
        from native_codex import NativeCodex
        from native_transport import Connection

        self.client = Connection(None, Path("/empty"))
        self.client.send = AsyncMock()
        self.thread = {
            "thread": {"id": "T", "ephemeral": True},
            "sandbox": {"type": "readOnly", "networkAccess": False},
            "approvalPolicy": "never",
            "model": MODEL,
            "instructionSources": [],
            "reasoningEffort": "low",
        }
        self.client.request = AsyncMock(
            side_effect=[{}, self.thread, {"turn": {"id": "A"}}]
        )
        self.settings = NativeCodex(None, None, None).settings(CATALOG)

    async def test_unconfirmed_isolation_never_receives_the_request(self):
        with self.assertRaisesRegex(ValueError, "isolatedDynamicTools"):
            await self.client.start(self.settings, TEXT)
        self.assertEqual(self.client.request.await_count, 2)

    async def test_judge_confirmed_as_a_different_model_never_receives_the_input(self):
        self.thread["isolatedDynamicTools"] = True
        with self.assertRaisesRegex(ValueError, "configuration"):
            await self.client.start(
                {**self.settings, "model": "gpt-6.1-terra", "tools": []}, TEXT
            )
        self.assertEqual(self.client.request.await_count, 2)

    async def test_tool_free_judge_starts_only_the_requested_model(self):
        self.thread.update(isolatedDynamicTools=True, model="gpt-6.1-terra")
        await self.client.start(
            {**self.settings, "model": "gpt-6.1-terra", "tools": []}, TEXT
        )
        params = self.client.request.await_args_list[1].args[2]
        self.assertEqual(params["model"], "gpt-6.1-terra")
        self.assertIs(params["allowProviderModelFallback"], False)
        self.assertEqual(params["dynamicTools"], [])

    async def test_only_declared_tools_and_one_prompt_go_to_an_isolated_thread(self):
        self.thread["isolatedDynamicTools"] = True
        self.assertEqual(await self.client.start(self.settings, TEXT), ("T", "A"))
        params = self.client.request.await_args_list[1].args[2]
        self.assertIs(params["isolatedDynamicTools"], True)
        self.assertEqual(params["environments"], [])
        self.assertEqual(params["baseInstructions"], "")
        self.assertEqual(
            params["developerInstructions"], self.settings["system_prompt"]
        )
        self.assertEqual(params["dynamicTools"], self.settings["tools"])


class CustomLimits(unittest.IsolatedAsyncioTestCase):
    async def test_declared_cap_reserves_a_final_response(self):
        from native_codex import ToolLimit

        turn = NativeTurn(TEXT, dynamic_tools(CATALOG), limit=3)
        turn.completed(USER)
        dispatch = AsyncMock(return_value=RESULT)
        await turn.call(call("a"), dispatch)
        turn.completed(completed("a"))
        turn.usage(usage(1))
        await turn.call(call("b"), dispatch)
        turn.completed(completed("b"))
        turn.usage(usage(2))
        with self.assertRaises(ToolLimit):
            await turn.call(call("c"), dispatch)
        self.assertEqual(dispatch.await_count, 2)
