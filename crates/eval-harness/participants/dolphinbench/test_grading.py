"""Recorded synthetic judge turns. The replay guard never falls back to a provider."""

import json
import unittest

from graders.judge_recording import replay_judge
from graders.llm_judge import FIELD_JUDGE_SYSTEM_PROMPT
from graders.mechanical import grade_tool_trace
from harness.runner import JUDGE

REQUEST = "Send the color."
CRITERION = "Red or its equivalent in Spanish."
ACTION = {"tool": "send_sms", "action_id": "sms"}
CONFIG = {
    "check_version": 2,
    "raise_on_judge_error": True,
    "assertions": [
        dict(
            **ACTION, check_id="sent", type="field_equals", path="result.ok", value=True
        ),
        dict(
            **ACTION,
            check_id="color",
            type="field_llm_judge",
            path="args.body",
            criterion=CRITERION,
        ),
    ],
}


def grade(body, ok=True, verdict=None):
    calls = (
        []
        if body is None
        else [{"tool": "send_sms", "args": {"body": body}, "result": {"ok": ok}}]
    )
    messages = []
    if verdict is not None:
        context = json.dumps(
            {
                "user_request": REQUEST,
                "today": "",
                "tool": "send_sms",
                "arguments": {"body": body},
                "field_being_checked": "args.body",
            }
        )
        prompt = f"VALUE (as JSON):\n{json.dumps(body)}\n\nCONTEXT: {context}\n\nCRITERION:\n{CRITERION}\n\nReturn the JSON verdict now."
        messages = [
            {"role": "system", "content": FIELD_JUDGE_SYSTEM_PROMPT},
            {"role": "user", "content": prompt},
            {
                "role": "assistant",
                "content": json.dumps({"passed": verdict, "reason": "fixture"}),
            },
        ]
    with replay_judge(messages, JUDGE):
        return grade_tool_trace(calls, CONFIG, REQUEST)["passed"]


class Grading(unittest.TestCase):
    def test_exact(self):
        self.assertTrue(grade("red", verdict=True))

    def test_equivalent(self):
        self.assertTrue(grade("rojo", verdict=True))

    def test_promise_without_action(self):
        self.assertFalse(grade(None))

    def test_no_effect(self):
        self.assertFalse(grade("red", ok=False))

    def test_wrong_color(self):
        self.assertFalse(grade("blue", verdict=False))

    def test_missing_judgment(self):
        with self.assertRaisesRegex(ValueError, "Missing judge"):
            grade("red")
