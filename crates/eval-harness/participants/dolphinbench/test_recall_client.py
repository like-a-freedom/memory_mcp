"""Interaction tests at the participant's model and MCP boundaries."""

import json
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from types import SimpleNamespace
from unittest.mock import AsyncMock, MagicMock, Mock, patch

from participant import converse
from study_grade import reconcile_transcript
from study_reads import read_rows

SCHEMA = {
    "type": "object",
    "not": {
        "required": ["snapshot"],
        "anyOf": [{"required": ["valid_at"]}, {"required": ["known_at"]}],
    },
}


class RecallClient(unittest.IsolatedAsyncioTestCase):
    async def asyncSetUp(self):
        tmp = TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.folder = Path(tmp.name)
        self.log = self.folder / "app.jsonl"
        self.log.touch()
        self.request = SimpleNamespace(
            dated_message="Check the notes.",
            apps={"env": {"DOLPHINBENCH_LOG_PATH": str(self.log)}},
        )
        self.server = Mock(tools=[{"name": "recall", "inputSchema": SCHEMA}])
        self.server.call.return_value = {"structuredContent": {"items": []}}

    async def propose(self, args):
        apps = MagicMock()
        apps.__aenter__.return_value.list_tools = AsyncMock(
            return_value=SimpleNamespace(nextCursor=None, tools=[])
        )
        backend = Mock(spec=["settings", "respond"])
        backend.settings.return_value = {"model": "offline-script-v1"}
        backend.respond.side_effect = [
            {
                "role": "assistant",
                "tool_calls": [{"id": "read", "name": "recall", "arguments": args}],
            },
            {"role": "assistant", "content": "Done."},
        ]
        with patch("participant.connect_apps", return_value=apps):
            return await converse(self.request, self.server, self.folder, backend)

    async def test_conflicting_clocks_cost_a_call_without_sending_or_rewriting_it(self):
        args = {"ids": ["X"], "snapshot": "S", "valid_at": "2021-01-02T00:00:00Z"}
        record = await self.propose(args.copy())
        self.server.call.assert_not_called()
        self.assertEqual(record.messages[1]["tool_calls"][0]["arguments"], args)
        rejection = json.loads(record.messages[2]["content"])
        self.assertIs(rejection["isError"], True)
        self.assertEqual(rejection["origin"], "client")
        self.assertEqual(rejection["structuredContent"]["code"], "invalid_arguments")
        journal = json.loads((self.folder / "controller.json").read_bytes())
        self.assertEqual(journal["native"], [rejection])

    async def test_cutoff_without_zone_is_refused_when_schema_requests_date_time(self):
        self.server.tools[0]["inputSchema"] = {
            "type": "object",
            "properties": {"known_at": {"type": "string", "format": "date-time"}},
        }
        record = await self.propose(
            {"query": "notes", "known_at": "2021-01-02T10:30:00"}
        )
        self.server.call.assert_not_called()
        reply = json.loads(record.messages[2]["content"])
        self.assertEqual(
            reply["structuredContent"]["schema_path"],
            ["properties", "known_at", "format"],
        )

    async def test_refusal_identifies_the_catalog_rule_without_echoing_input(self):
        self.server.tools[0]["inputSchema"] = {
            "type": "object",
            "dependentSchemas": {"cursor": {"maxProperties": 1}},
        }
        record = await self.propose(
            {"query": "private words", "cursor": "private token"}
        )
        reply = json.loads(record.messages[2]["content"])
        self.assertEqual(
            reply["structuredContent"]["schema_path"],
            ["dependentSchemas", "cursor", "maxProperties"],
        )
        self.assertNotIn("private", record.messages[2]["content"])

    async def test_replay_rejects_a_client_refusal_attached_to_a_valid_proposal(self):
        record = await self.propose(
            {"query": "notes", "snapshot": "S", "known_at": "T"}
        )
        refusal = json.loads(record.messages[2]["content"])
        trace = [{"tool": "recall", "args": {"query": "notes"}, "result": refusal}]
        with self.assertRaisesRegex(ValueError, "client"):
            reconcile_transcript(self.server.tools, trace, [refusal], [], empty=False)

    async def test_replay_uses_the_same_rule_after_catalog_serialization(self):
        schema = {**SCHEMA, "additionalProperties": False}
        self.server.tools[0]["inputSchema"] = schema
        args = {"query": "notes", "snapshot": "S", "known_at": "2021-01-02T00:00:00Z"}
        record = await self.propose(args)
        refusal = json.loads(record.messages[2]["content"])
        trace = [{"tool": "recall", "args": args, "result": refusal}]
        tools = json.loads(json.dumps(self.server.tools, sort_keys=True))
        self.assertEqual(
            reconcile_transcript(tools, trace, [refusal], [], empty=False), []
        )

    async def test_pinned_read_does_not_retry_or_strip_filters_on_database_timeout(
        self,
    ):
        failure = {"isError": True, "structuredContent": {"code": "database_timeout"}}
        self.server.call.return_value = failure
        args = {"ids": ["X"], "snapshot": "S", "window": {"from": "2021-01-01"}}
        record = await self.propose(json.loads(json.dumps(args)))
        self.server.call.assert_called_once_with("recall", args)
        self.assertEqual(json.loads(record.messages[2]["content"]), failure)

    async def test_refused_proposal_is_not_reported_as_an_empty_database_search(self):
        args = {"query": "notes", "snapshot": "S", "valid_at": "2021-01-02T00:00:00Z"}
        record = await self.propose(args)
        refusal = json.loads(record.messages[2]["content"])
        trace = [{"tool": "recall", "args": args, "result": refusal}]
        (row,) = read_rows(trace, {}, {}, [], "2021-01-02", prior=None)
        self.assertEqual(row["failed"], 1)
        self.assertEqual(row["client_rejected"], 1)
        self.assertNotIn("empty", row)
