"""Offline-only checks for the model boundary and spending limits."""

import unittest
from unittest.mock import Mock

from provider import (
    MAX_INPUT,
    MAX_OUTPUT,
    MODEL,
    Budget,
    Rates,
    chat_request,
    decode,
    fake_chat,
)

RATES = Rates(750, 75, 4500)
MESSAGES = [{"role": "user", "content": "[2026-03-01] Save this"}]
TOOLS = [{"name": "remember", "description": "Save", "inputSchema": {"type": "object"}}]


class Provider(unittest.TestCase):
    def setUp(self):
        self.request = chat_request(MESSAGES, TOOLS)
        self.response = fake_chat(self.request)

    def test_round_trip(self):
        assistant = decode(self.response)
        self.assertEqual(
            assistant["tool_calls"][0]["arguments"]["items"][0]["content"],
            MESSAGES[0]["content"],
        )
        tool = {
            "role": "tool",
            "tool_call_id": assistant["tool_calls"][0]["id"],
            "content": "{}",
        }
        request = chat_request([*MESSAGES, assistant, tool], TOOLS)
        self.assertNotIn("usage", request["messages"][2])
        self.assertEqual(request["messages"][3], tool)
        self.assertEqual(
            request["tools"][0]["function"]["parameters"], TOOLS[0]["inputSchema"]
        )
        self.assertFalse(request["parallel_tool_calls"])
        self.assertEqual(request["model"], MODEL)

    def test_refuse_truncated_or_foreign_turn(self):
        for key, value in [("model", "other"), ("usage", {}), ("choices", [])]:
            with self.assertRaises(ValueError):
                decode({**self.response, key: value})
        self.response["choices"][0]["finish_reason"] = "length"
        with self.assertRaises(ValueError):
            decode(self.response)

    def test_invalid_arguments(self):
        call = self.response["choices"][0]["message"]["tool_calls"][0]
        call["function"]["arguments"] = '{"x":1,"x":2}'
        with self.assertRaises(ValueError):
            decode(self.response)

    def test_exact_cache_and_reasoning(self):
        usage = {
            "prompt_tokens": 100,
            "completion_tokens": 12,
            "prompt_tokens_details": {"cached_tokens": 30},
            "completion_tokens_details": {"reasoning_tokens": 8},
        }
        self.assertEqual(RATES.cost(usage), 70 * 750 + 30 * 75 + 12 * 4500)

    def test_bad_usage(self):
        for usage in [
            {},
            {"prompt_tokens": 2, "completion_tokens": 1, "estimated": True},
            {
                "prompt_tokens": 1,
                "completion_tokens": 0,
                "prompt_tokens_details": {"cached_tokens": 2},
            },
            {"prompt_tokens": MAX_INPUT + 1, "completion_tokens": 0},
            {"prompt_tokens": 1, "completion_tokens": MAX_OUTPUT + 1},
        ]:
            with self.assertRaises(ValueError):
                RATES.cost(usage)

    def test_no_dispatch_above_budget(self):
        transport = Mock()
        budget = Budget(RATES, 1, 6)
        with self.assertRaises(ValueError):
            budget.call(self.request, transport)
        transport.assert_not_called()

    def test_no_dispatch_above_context(self):
        transport = Mock()
        budget = Budget(RATES, 10**10, 6)
        with self.assertRaises(ValueError):
            budget.call(
                {
                    **self.request,
                    "messages": [{"role": "user", "content": "x" * MAX_INPUT}],
                },
                transport,
            )
        transport.assert_not_called()

    def test_no_retry_after_unknown_outcome(self):
        transport = Mock(side_effect=TimeoutError)
        budget = Budget(RATES, 10**10, 6)
        with self.assertRaises(TimeoutError):
            budget.call(self.request, transport)
        with self.assertRaises(ValueError):
            budget.call(self.request, transport)
        transport.assert_called_once()

    def test_count_ceiling(self):
        transport = Mock(return_value=self.response)
        budget = Budget(RATES, 10**10, 1)
        budget.call(self.request, transport)
        with self.assertRaises(ValueError):
            budget.call(self.request, transport)
        transport.assert_called_once()


class Economics(unittest.TestCase):
    def test_plan_cannot_authorize_spending(self):
        from pilot import plan

        doc = plan()
        self.assertFalse(doc["paid_ready"])
        self.assertIsNone(doc["judge"]["rates"])
        self.assertEqual(
            doc["authorized_usd"], {"agent": 0, "judge": 0, "infrastructure": 0}
        )
        self.assertEqual(doc["phases"]["ingestion"]["max_requests"], 13539 * 5)
        self.assertEqual(doc["phases"]["tests"]["max_requests"], 600 * 5)

    def test_reconciles_repeated_responses(self):
        from pilot import summarize

        turn = decode(fake_chat(chat_request(MESSAGES, TOOLS)))
        records = [{"duration_ms": 100, "messages": [*MESSAGES, turn, turn]}]
        report = summarize(records, RATES, 600)
        self.assertEqual(report["fixture_responses"], 2)
        self.assertEqual(report["fixture_usage"]["output_tokens"], 256)
        self.assertEqual(report["scaled_fixture_duration_ms"], 60000)
        self.assertEqual(
            report["scaled_fixture_nanousd"], 1200 * RATES.cost(turn["usage"])
        )

    def test_missing_usage_invalidates_report(self):
        from pilot import summarize

        with self.assertRaises(ValueError):
            summarize(
                [{"duration_ms": 1, "messages": [{"role": "assistant"}]}], RATES, 600
            )

    def test_judge_preflight_replays_without_transport(self):
        from unittest.mock import patch

        from pilot import check_judge

        with patch("graders.llm_judge._call_azure", side_effect=AssertionError):
            self.assertEqual(check_judge(), "replay_only")

    def test_judge_override_refused(self):
        from unittest.mock import patch

        from pilot import check_judge

        with (
            patch("graders.llm_judge.AZURE_DEPLOYMENT", "other"),
            self.assertRaises(ValueError),
        ):
            check_judge()

    def test_invalid_cached_usage_stops_before_a_second_call(self):
        request = chat_request(MESSAGES, TOOLS)
        response = fake_chat(request)
        response["usage"]["prompt_tokens_details"] = {"cached_tokens": 4000}
        transport = Mock(return_value=response)
        budget = Budget(RATES, 10**10, 6)
        with self.assertRaises(ValueError):
            budget.call(request, transport)
        with self.assertRaises(ValueError):
            budget.call(request, transport)
        transport.assert_called_once()

    def test_preflight_reserves_an_entire_interaction(self):
        from provider import RehearsalChat

        with self.assertRaises(ValueError):
            RehearsalChat(Budget(RATES, RATES.ceiling() * 5, 6), None)

    def test_snapshot_matches_candidate(self):
        from pilot import UPSTREAM

        self.assertEqual(Rates.from_release(UPSTREAM), RATES)

    def test_bad_charge_or_pending_turn_blocks_reconciliation(self):
        from harness.runner import digest
        from provider import reconcile_turns

        request = chat_request(MESSAGES, TOOLS)
        response = decode(fake_chat(request))
        entry = {
            "status": "simulated",
            "request_sha256": digest(request),
            "response": response,
            "fixture_nanousd": RATES.cost(response["usage"]),
            "reserved_nanousd": RATES.ceiling(),
        }
        visible = [{"tools": TOOLS, "messages": MESSAGES}]
        reconcile_turns([entry], visible, [response], RATES)
        for key, value in [
            ("fixture_nanousd", 0),
            ("status", "uncertain"),
            ("request_sha256", "other"),
        ]:
            with self.assertRaises(ValueError):
                reconcile_turns([{**entry, key: value}], visible, [response], RATES)

    def test_http_binding_preserves_request_without_credentials(self):
        import json

        import httpx
        from provider import complete

        request = chat_request(MESSAGES, TOOLS)

        def local(wire):
            self.assertEqual(wire.url.path, "/v1/chat/completions")
            self.assertNotIn("authorization", wire.headers)
            self.assertEqual(json.loads(wire.content), request)
            return httpx.Response(200, json=fake_chat(request))

        with httpx.Client(
            transport=httpx.MockTransport(local),
            base_url="https://fixture.invalid",
            trust_env=False,
        ) as client:
            self.assertEqual(complete(client, request), fake_chat(request))
