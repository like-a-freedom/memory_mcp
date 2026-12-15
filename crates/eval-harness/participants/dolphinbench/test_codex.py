"""Offline Codex CLI contract tests."""

import json
import unittest

from harness.submission import token_counts

from codex_backend import MODEL, decode


def events(**usage):
    counters = {
        "input_tokens": 42,
        "cached_input_tokens": 20,
        "cache_write_input_tokens": 0,
        "output_tokens": 9,
        "reasoning_output_tokens": 3,
    }
    counters.update(usage)
    item = {
        "type": "agent_message",
        "phase": "final_answer",
        "text": json.dumps(
            {"tool": "recall", "arguments_json": '{"query":"Atlas"}', "answer": ""}
        ),
    }
    return [
        {"type": "thread.started"},
        {"type": "turn.started"},
        {"type": "item.completed", "item": item},
        {"type": "turn.completed", "usage": counters},
    ]


class CodexContract(unittest.TestCase):
    def test_usage_and_tool(self):
        message = decode(events(), ["recall"], 1)
        self.assertEqual(
            message["tool_calls"],
            [{"id": "cli-1", "name": "recall", "arguments": {"query": "Atlas"}}],
        )
        self.assertEqual(
            token_counts(message["usage"]),
            {
                "input_tokens": 22,
                "cache_read_input_tokens": 20,
                "cache_creation_input_tokens": 0,
                "output_tokens": 9,
                "reasoning_tokens": 3,
            },
        )

    def test_no_cli_actions(self):
        sequence = events()
        sequence.insert(
            2, {"type": "item.completed", "item": {"type": "command_execution"}}
        )
        with self.assertRaises(ValueError):
            decode(sequence, ["recall"], 1)

    def test_wrong_grant(self):
        with self.assertRaises(ValueError):
            decode(events(), ["remember"], 1)

    def test_inconsistent_cache(self):
        with self.assertRaises(ValueError):
            decode(events(cached_input_tokens=43), ["recall"], 1)

    def test_plan_never_borrows_a_rate(self):
        from pilot import plan

        doc = plan()
        self.assertEqual((doc["model"], doc["backend"]), (MODEL, "codex-cli"))
        self.assertIsNone(doc["pricing"])
        self.assertIsNone(doc["phases"]["tests"]["model_ceiling_nanousd"])

    def test_reasoning_is_not_a_second_decision(self):
        sequence = events()
        sequence.insert(
            2,
            {
                "type": "item.completed",
                "item": {"type": "reasoning", "text": "private"},
            },
        )
        self.assertEqual(
            decode(sequence, ["recall"], 1), decode(events(), ["recall"], 1)
        )

    def test_silent_final_is_preserved(self):
        sequence = events()
        sequence[2]["item"]["text"] = json.dumps(
            {"tool": "final", "arguments_json": "{}", "answer": ""}
        )
        self.assertEqual(decode(sequence, [], 3)["content"], "")

    def test_failed_decision_stops_dispatch(self):
        from pathlib import Path
        from unittest.mock import patch

        from codex_backend import Codex

        agent = Codex(None, None, Path("."))
        with (
            patch("harness.runner.save"),
            patch("codex_backend.invoke", return_value=events()) as invoke,
        ):
            with self.assertRaises(ValueError):
                agent.respond([], [])
            with self.assertRaises(ValueError):
                agent.respond([], [])
            invoke.assert_called_once()

    def test_duplicate_commentary_does_not_repeat_the_action(self):
        sequence = events()
        item = sequence[2]["item"]
        sequence.insert(
            2,
            {
                "type": "item.completed",
                "item": {**item, "phase": "commentary", "text": item["text"] + " "},
            },
        )
        self.assertEqual(
            decode(sequence, ["recall"], 2), decode(events(), ["recall"], 2)
        )

    def test_conflicting_commentary_is_not_a_decision(self):
        sequence = events()
        sequence.insert(
            2,
            {
                "type": "item.completed",
                "item": {
                    "type": "agent_message",
                    "phase": "commentary",
                    "text": "different",
                },
            },
        )
        with self.assertRaises(ValueError):
            decode(sequence, ["recall"], 1)

    def test_empty_builtin_discovery_does_not_mask_final_answer(self):
        self.assertEqual(
            decode(discovery([]), ["recall"], 1), decode(events(), ["recall"], 1)
        )

    def test_real_resources_are_rejected(self):
        with self.assertRaises(ValueError):
            decode(discovery(["secret"]), ["recall"], 1)

    def test_history_selection_keeps_source_ids(self):
        from codex_pilot import select_morgan

        fixture = {
            "sessions": [
                {"id": key} for key in ["000001", "003288", "003300", "003391"]
            ],
            "tests": [{"id": "001"}, {"id": "002"}],
        }
        selected = select_morgan(fixture, True)
        self.assertEqual([s["id"] for s in selected["sessions"]], ["003288", "003391"])
        self.assertEqual(selected["tests"], [{"id": "002"}])

    def test_incomplete_history_is_refused_before_dispatch(self):
        from codex_pilot import select_morgan

        with self.assertRaises(ValueError):
            select_morgan(
                {"sessions": [{"id": "003288"}], "tests": [{"id": "002"}]}, True
            )


def discovery(resources):
    sequence = events()
    item = {
        "id": "probe",
        "type": "mcp_tool_call",
        "server": "codex",
        "tool": "list_mcp_resources",
        "arguments": {},
        "error": None,
    }
    result = {
        "content": [{"type": "text", "text": json.dumps({"resources": resources})}],
        "structured_content": None,
    }
    sequence[2:2] = [
        {
            "type": "item.started",
            "item": {**item, "status": "in_progress", "result": None},
        },
        {
            "type": "item.completed",
            "item": {**item, "status": "completed", "result": result},
        },
    ]
    return sequence


class InterruptedTurn(unittest.TestCase):
    def test_exact_input_survives_cli_failure(self):
        from pathlib import Path
        from tempfile import TemporaryDirectory
        from unittest.mock import patch

        from harness.runner import digest

        from agent_panel import PanelCodex

        with TemporaryDirectory() as tmp:
            folder = Path(tmp)
            agent = PanelCodex(None, None, folder)
            with (
                patch("codex_backend.invoke", side_effect=TimeoutError) as invoke,
                self.assertRaises(TimeoutError),
            ):
                agent.respond([{"role": "user", "content": "Check my calendar."}], [])
            prompt = json.loads((folder / "prompt-1.json").read_bytes()).encode()
            self.assertEqual(prompt, invoke.call_args.args[2])
            (entry,) = json.loads((folder / "cli.json").read_bytes())
            self.assertEqual(entry["prompt_sha256"], digest(prompt.decode()))
            self.assertNotIn("response_sha256", entry)


class ActionBudget(unittest.TestCase):
    def test_available_calls_include_current_action_and_exclude_final_turn(self):
        from pathlib import Path
        from tempfile import TemporaryDirectory
        from unittest.mock import patch

        from codex_backend import LIMIT, Codex

        final = events()
        final[-2]["item"]["text"] = json.dumps(
            {"tool": "final", "arguments_json": "{}", "answer": "Done."}
        )
        with (
            TemporaryDirectory() as tmp,
            patch(
                "codex_backend.invoke",
                side_effect=[events() for _ in range(LIMIT - 1)] + [final],
            ) as invoke,
        ):
            agent = Codex(None, None, Path(tmp))
            messages = [{"role": "user", "content": "Check the schedule."}]
            for _ in range(LIMIT):
                response = agent.respond(messages, [{"name": "recall"}])
                messages.append(response)
            frames = [
                json.loads(c.args[2].decode().splitlines()[-1])
                for c in invoke.call_args_list
            ]
            self.assertEqual(
                [f["tool_calls_remaining"] for f in frames],
                list(range(LIMIT - 1, -1, -1)),
            )
            self.assertEqual(
                [f["final_required"] for f in frames], [False] * (LIMIT - 1) + [True]
            )
            self.assertEqual(invoke.call_args_list[-1].args[3], [])
