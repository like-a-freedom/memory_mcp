"""Native tool boundary controls for the Codex workflow participant."""
import unittest
from evals.paired.codex_workflow import NativeActions
from evals.paired.skill_workflow import SkillHost

class NativeActionsTests(unittest.TestCase):
    def test_native_call_retains_exact_name_arguments_and_observed_result(self):
        host=SkillHost('memory-mcp',{}, {'mcp__memory__extract':lambda args:{'episode':args['episode_id']}},tool_schemas={'mcp__memory__extract':{'type':'object'}})
        actions=NativeActions(host, {'mcp__memory__extract':{'type':'object'}})
        self.assertEqual(actions.call('mcp__memory__extract',{'episode_id':'episode:observed'}),{'episode':'episode:observed'})
        self.assertEqual(host.trace[0]['request'],{'action':'call','name':'mcp__memory__extract','arguments':{'episode_id':'episode:observed'}})

    def test_catalog_passes_the_live_tool_description_and_schema_to_the_participant(self):
        name = 'mcp__memory__explain'
        schema = {'type': 'object', 'properties': {'context_items': {'type': 'string'}}}
        host = SkillHost('memory-mcp', {}, {name: None}, tool_schemas={name: schema},
                         tool_descriptions={name: 'Use after recall for source evidence.'})
        tool = next(tool for tool in NativeActions(host, {name: schema}).catalog() if tool['name'] == name)
        self.assertEqual(tool, {'name': name, 'inputSchema': schema,
                                'description': 'Use after recall for source evidence.'})

    def test_reference_read_uses_the_supplied_skill_only(self):
        host=SkillHost('memory-cli',{'references/commands.md':'frozen'}, {},lambda argv,stdin:{})
        actions=NativeActions(host,None)
        self.assertEqual(actions.call('read_reference',{'path':'references/commands.md'}),{'text':'frozen'})
        self.assertTrue(actions.call('read_reference',{'path':'/etc/passwd'})['denied'])

    def test_cli_action_preserves_argv_and_stdin_without_shell_interpretation(self):
        host=SkillHost('memory-cli',{}, {},lambda argv,stdin:{'argv':argv,'stdin':stdin})
        actions=NativeActions(host,None)
        args={'argv':['memory_mcp','ingest','--content-stdin'],'stdin':'literal $(command)'}
        self.assertEqual(actions.call('run',args),args)

    def test_limit_refuses_the_next_action_before_dispatch(self):
        host=SkillHost('memory-cli',{'a':'text'}, {},lambda argv,stdin:{})
        actions=NativeActions(host,None,max_actions=1)
        actions.call('read_reference',{'path':'a'})
        with self.assertRaisesRegex(ValueError,'budget'):
            actions.call('read_reference',{'path':'a'})
        self.assertEqual(len(host.trace),1)

    def test_unknown_tool_cannot_become_a_cli_command(self):
        host=SkillHost('memory-cli',{}, {},lambda argv,stdin:{})
        actions=NativeActions(host,None)
        with self.assertRaisesRegex(ValueError,'unknown'):
            actions.call('shell',{'command':'arbitrary'})
        self.assertEqual(host.trace,[])

    def test_reference_arguments_cannot_override_the_bound_action(self):
        host=SkillHost('memory-cli',{}, {},lambda argv,stdin:{'executed':True})
        actions=NativeActions(host,None)
        with self.assertRaisesRegex(ValueError,'arguments'):
            actions.call('read_reference',{'action':'run','argv':['memory_mcp','reembed']})
        self.assertEqual(host.trace,[])
