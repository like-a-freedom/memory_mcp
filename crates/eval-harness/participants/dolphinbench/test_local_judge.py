"""Private Luna adjudication through the unmodified OpenAI-compatible grader."""

import json
import os
import subprocess
import sys
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

from codex_backend import MODEL
from graders.llm_judge import FIELD_JUDGE_SYSTEM_PROMPT
from local_judge import LocalJudge, parse_verdict
from release import HERE


def envelope():
    return {
        "model": MODEL,
        "max_tokens": 8000,
        "temperature": 0.0,
        "response_format": {"type": "json_object"},
        "messages": [
            {"role": "system", "content": FIELD_JUDGE_SYSTEM_PROMPT},
            {"role": "user", "content": "Evaluate an example."},
        ],
    }


class Verdict(unittest.TestCase):
    def test_string_false_is_not_true(self):
        with self.assertRaises(ValueError):
            parse_verdict(envelope(), '{"passed":"false","reason":"missing"}')

    def test_other_provider_is_never_called(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            judge = LocalJudge(root, 1, None, None, paid=True)
            with self.assertRaises(ValueError):
                judge.answer({**envelope(), "model": "other"})
            self.assertEqual(list(root.iterdir()), [])

    def test_uncertain_call_is_never_retried(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            judge = LocalJudge(root, 1, None, None, paid=True)
            from harness.runner import digest

            (root / digest(envelope())).mkdir()
            with self.assertRaisesRegex(ValueError, "Uncertain"):
                judge.answer(envelope())

    def test_zero_budget_never_starts_cli(self):
        with TemporaryDirectory() as tmp:
            judge = LocalJudge(Path(tmp), 0, None, None, paid=True)
            with self.assertRaisesRegex(ValueError, "budget"):
                judge.answer(envelope())

    def test_replay_never_starts_cli(self):
        with TemporaryDirectory() as tmp:
            judge = LocalJudge(Path(tmp), 2, None, None, paid=False)
            with self.assertRaisesRegex(ValueError, "replay"):
                judge.answer(envelope())

    def test_live_grader_uses_local_backend_for_both_pinned_versions(self):
        # The pinned grader reads its backend only once at import time.
        result = subprocess.run(
            [sys.executable, "-I", "-B", "-c", TRIAL, str(HERE)],
            capture_output=True,
            check=False,
            env={"PATH": os.defpath},
            timeout=30,
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(json.loads(result.stdout), [[True, False], [True, False], 2])


TRIAL = """
import sys, json
from pathlib import Path
sys.path.insert(0,sys.argv[1])
from pilot import UPSTREAM
from local_judge import local_backend
sys.path.insert(0,str(UPSTREAM))
class Fake:
    def __init__(self):
        self.calls=0
    def answer(self, request):
        from graders.llm_judge import ACTION_JUDGE_SYSTEM_PROMPT, FIELD_JUDGE_SYSTEM_PROMPT
        system,user=request['messages']
        assert 'hidden_condition' not in str(request)
        assert system['content'] in (ACTION_JUDGE_SYSTEM_PROMPT,FIELD_JUDGE_SYSTEM_PROMPT)
        assert 'mentions yellow' in user['content']
        self.calls+=1
        data={'passed': True, 'reason': 'yellow'}
        if system['content']==ACTION_JUDGE_SYSTEM_PROMPT:
            data={'results':[{'check_id':'color',**data}]}
        return {'choices':[{'message':{'role':'assistant','content':json.dumps(data)}}]}
fake=Fake()
with local_backend(fake):
    from graders.mechanical import grade_tool_trace
    def trial(version,recipient):
        config={'check_version':2,'semantic_judge_version':version,'raise_on_judge_error':True,'assertions':[
            {'tool':'email','check_id':'to','action_id':'a','type':'field_equals','path':'args.to','value':'Robin'},
            {'tool':'email','check_id':'color','action_id':'a','type':'field_llm_judge','path':'args.body','criterion':'mentions yellow'},
        ]}
        calls=[{'tool':'email','args':{'to':recipient,'body':'yellow'}}]
        return grade_tool_trace(calls,config,test_message='Send the color.')['passed']
    print(json.dumps([[trial(v,'Robin'),trial(v,'Sam')] for v in [1,2]]+[fake.calls]))
"""
