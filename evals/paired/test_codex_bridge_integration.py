"""Subprocess integration: the native host speaks MCP over real stdio."""
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest

class CodexBridgeIntegrationTests(unittest.TestCase):
    def test_root_help_reaches_the_binary_without_opening_other_commands(self):
        from evals.paired.skill_workflow import trial_host

        with TemporaryDirectory() as tmp:
            work = Path(tmp)
            cli = work / 'memory_mcp'
            cli.write_text('#!/bin/sh\nprintf "native %s" "$1"\n')
            cli.chmod(0o700)
            plan = {'binary': str(cli), 'skills': {'memory-cli': {'current': {'SKILL.md': ''}}}}
            case = {'skill': 'memory-cli', 'id': 201, 'objective_id': 1, 'binding': 'native'}
            with trial_host(plan, case, 'current', work, work) as (host, _, _):
                for flag in ('-h', '--help'):
                    with self.subTest(flag=flag):
                        result = host.dispatch({'action': 'run', 'argv': ['memory_mcp', flag]})
                        self.assertEqual(result.get('stdout'), 'native ' + flag)
                denied = host.dispatch({'action': 'run', 'argv': ['memory_mcp', '--help', 'serve']})
                self.assertTrue(denied['denied'])

    def test_stdio_reference_result_is_bound_to_the_frozen_skill(self):
        root=Path(__file__).resolve().parents[2]
        with TemporaryDirectory(prefix='codex-bridge-test-') as tmp:
            work=Path(tmp)
            plan={'binary':sys.executable,'skills':{'memory-cli':{'current':{'SKILL.md':'skill','references/commands.md':'frozen instructions'}}}}
            spec={'plan':plan,'case':{'skill':'memory-cli','id':201,'objective_id':1,'binding':'native'},'arm':'current','directory':str(work),'work':str(work),'deadline':None}
            (work/'spec.json').write_text(json.dumps(spec))
            request={'jsonrpc':'2.0','id':1,'method':'tools/call','params':{'name':'read_reference','arguments':{'path':'references/commands.md'}}}
            result=subprocess.run([sys.executable,'-B','-m','evals.paired.codex_workflow',str(work/'spec.json')],input=json.dumps(request)+'\n',text=True,capture_output=True,cwd=root,timeout=10)
            self.assertEqual(result.returncode,0,result.stderr)
            body=json.loads(result.stdout)
            self.assertEqual(json.loads(body['result']['content'][0]['text']),{'text':'frozen instructions'})
            self.assertEqual(json.loads((work/'trace.json').read_text())[0]['request'],{'action':'read_reference','path':'references/commands.md'})
