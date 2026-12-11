"""Two-stage reader contracts through the existing protocol boundaries."""
import hashlib
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
import shutil
import subprocess
import sys

from .reader_protocol import classify, project_sources, protocol_messages
from .source_references import item_catalog
from .intent_bound_reader import selector_format

VARIANT = 'source-query-intent-v21'


def fixture():
    text = "[1] toolbar 'Tools'\n  [2] button 'Save'\n  [3] link 'Help'\n[4] paragraph 'Outside'\n"
    row = {'question_id': 'controlled', 'question_text': 'Which action immediately follows Save in Tools?',
           'prompt_messages': [], 'memory_context': [{'type': 'text', 'value': text}]}
    query = {'operator': 'adjacent_control',
             'scope': {'node_label': 'Tools', 'node_role': 'toolbar'},
             'anchor': {'node_label': 'Save', 'node_role': 'button'}}
    handle, = item_catalog(project_sources(row['memory_context']), row['question_id'])
    truth = {'answer_kind': 'positive', 'accepted_answers': ['Help'],
        'navigation_intent': {'route': 'query', 'allowed_queries': [{
            'operation': 'successor', 'scope': {'name': 'Tools', 'role': 'toolbar'},
            'traversal': 'children', 'role': 'interactive',
            'anchor': {'name': 'Save', 'role': 'button'}, 'relation': 'immediate'}]},
        'evidence_alternatives': [[{'source_item_index': 0,
            'raw_sha256': hashlib.sha256(text.encode()).hexdigest(), 'raw_range': [0, len(text)]}]]}
    return row, query, handle, truth


def registered_binding(row, fields):
    """Build controlled wire fixtures from an explicitly requested observed scope."""
    from .source_navigation import binding_regions
    scope = fields['scope']
    matches = [c['region_id'] for c in binding_regions(row['memory_context']) if c['scope'] == scope]
    if not matches:
        raise ValueError('test fixture scope is not an observed region')
    return {'region_id':matches[0], **{k:v for k,v in fields.items() if k != 'scope'}}


class IntentBoundReaderTests(unittest.TestCase):
    def test_selector_receives_the_question_without_sources_or_task_identity(self):
        row, _, _, _ = fixture()
        messages = protocol_messages(row, VARIANT)
        self.assertEqual(messages[-1], {'role': 'user', 'content': 'QUESTION:\n' + row['question_text']})
        self.assertNotIn(row['memory_context'][0]['value'], json.dumps(messages))
        self.assertNotIn('controlled', json.dumps(messages))

    def test_binding_cannot_change_the_selected_operation_even_for_the_same_value(self):
        from .intent_bound_reader import execute
        row, query, handle, _ = fixture()
        output = {'intent_output': {'finish_reason': 'stop',
            'response_raw': '{"skipping":"forbidden","operation":"successor","target":"control","traversal":"default_shallow_members"}'},
            'finish_reason': 'stop', 'response_raw': json.dumps({
                'query': {**query, 'operator': 'next_control'}, 'source_items': [handle]})}
        with self.assertRaisesRegex(ValueError, 'selected operator'):
            execute(row, output)

    def test_valid_intent_and_source_binding_pass_the_unchanged_strict_grade(self):
        from .intent_bound_reader import execute
        row, query, handle, truth = fixture()
        output = execute(row, {'intent_output': {'finish_reason': 'stop',
            'response_raw': '{"skipping":"forbidden","operation":"successor","target":"control","traversal":"default_shallow_members"}'},
            'finish_reason': 'stop', 'response_raw': json.dumps({'binding': registered_binding(row, {k: v for k, v in query.items() if k != 'operator'})})})
        result = classify(row, truth, output, VARIANT, generation_profile='intent-first')
        self.assertTrue(result['completed_correct'])
        self.assertTrue(result['source_bound'])
        self.assertTrue(result['proof_covered'])
        self.assertTrue(result['intent_binding_verified'])

    def test_changed_selector_bytes_cannot_reuse_a_success_receipt(self):
        from .intent_bound_reader import execute
        row, query, handle, truth = fixture()
        output = execute(row, {'intent_output': {'finish_reason': 'stop',
            'response_raw': '{"skipping":"forbidden","operation":"successor","target":"control","traversal":"default_shallow_members"}'},
            'finish_reason': 'stop', 'response_raw': json.dumps({'binding': registered_binding(row, {k: v for k, v in query.items() if k != 'operator'})})})
        output['intent_output']['response_raw'] = ' {"skipping":"forbidden","operation":"successor","target":"control","traversal":"default_shallow_members"}'
        result = classify(row, truth, output, VARIANT, generation_profile='intent-first')
        self.assertTrue(result['value_correct'])
        self.assertFalse(result['completed_correct'])

    def test_a_wrong_selector_cannot_be_repaired_by_a_correct_binding(self):
        from .intent_bound_reader import execute
        row, query, handle, _ = fixture()
        output = {'intent_output': {'finish_reason': 'stop',
            'response_raw': '{"skipping":"required","operation":"successor","target":"control","traversal":"default_shallow_members"}'},
            'finish_reason': 'stop', 'response_raw': json.dumps({'binding': registered_binding(row, query), 'source_items': [handle]})}
        with self.assertRaisesRegex(ValueError, 'selected operator'):
            execute(row, output)

    def test_preserving_a_wrong_intent_with_a_correct_value_still_fails(self):
        from .intent_bound_reader import execute
        row, query, handle, truth = fixture()
        output = execute(row, {'intent_output': {'finish_reason': 'stop',
            'response_raw': '{"skipping":"required","operation":"successor","target":"control","traversal":"default_shallow_members"}'},
            'finish_reason': 'stop', 'response_raw': json.dumps({
                'binding': registered_binding(row, {'scope': query['scope'], 'anchor': query['anchor']})})})
        result = classify(row, truth, output, VARIANT, generation_profile='intent-first')
        self.assertTrue(result['intent_binding_verified'])
        self.assertTrue(result['value_correct'])
        self.assertFalse(result['intent_correct'])
        self.assertFalse(result['completed_correct'])

    def test_selected_direct_route_preserves_a_source_grounded_prose_answer(self):
        from .intent_bound_reader import execute
        text = 'Cedar retention is 45 days.'
        row = {'question_id': 'prose', 'question_text': 'What is Cedar retention?',
               'prompt_messages': [], 'memory_context': [{'type': 'text', 'value': text}]}
        handle, = item_catalog(project_sources(row['memory_context']), 'prose')
        truth = {'answer_kind': 'positive', 'accepted_answers': ['45 days'],
            'navigation_intent': {'route': 'direct'},
            'evidence_alternatives': [[{'source_item_index': 0,
                'raw_sha256': hashlib.sha256(text.encode()).hexdigest(), 'raw_range': [0, len(text)]}]]}
        output = execute(row, {'intent_output': {'finish_reason': 'stop',
            'response_raw': '{"skipping":"not_applicable","operation":"direct","target":null,"traversal":null}'}, 'finish_reason': 'stop',
            'response_raw': json.dumps({'answer': '45 days', 'source_items': [handle]})})
        self.assertTrue(classify(row, truth, output, VARIANT, generation_profile='intent-first')['completed_correct'])


class IntentCaptureTests(unittest.IsolatedAsyncioTestCase):
    def freeze(self, root):
        from .reader_protocol import freeze
        row, _, _, truth = fixture()
        rows, gold = root/'rows.jsonl', root/'truth.json'
        rows.write_text(json.dumps(row)+'\n')
        gold.write_text(json.dumps({'cases': {row['question_id']: truth}}))
        freeze(root/'cohort', rows, gold, 'controlled', None, variants=[VARIANT],
               transport='owned-stdio', generation_profile='intent-first')
        return root/'cohort'

    async def test_freeze_registers_both_profiles_and_a_shared_case_deadline(self):
        with TemporaryDirectory() as tmp:
            root = self.freeze(Path(tmp))
            plan = json.loads((root/'registration.json').read_text())
            self.assertEqual(plan['phase_profiles'], {
                'selector': {'max_completion_tokens': 256, 'reasoning': False, 'response_format': selector_format()},
                'reader': {'max_completion_tokens': 256, 'reasoning': False}})
            self.assertEqual(plan['case_timeout_seconds'], 60)

    async def test_native_preflight_accepts_only_the_exact_registered_two_phase_schedule(self):
        from .native_reader_capture import registered_schedule, sha
        with TemporaryDirectory() as tmp:
            base = Path(tmp)
            root = self.freeze(base)
            acceptance = {'generation_profile': 'intent-first', 'scheduled': 1, 'all_strict_required': 1,
                'registrations': {'cohort': sha(root/'registration.json')},
                'schedule': {'cohort': ['controlled:'+VARIANT]},
                'request_schedule': {'cohort': ['selector:controlled:'+VARIANT+':1:1', 'reader:controlled:'+VARIANT+':1:1']},
                'phase_profiles': {'selector': {'max_completion_tokens': 256, 'reasoning': False, 'response_format': selector_format()},
                                   'reader': {'max_completion_tokens': 256, 'reasoning': False}},
                'case_timeout_seconds': 60, 'max_completion_tokens': 256,
                'per_request_seconds': 60, 'global_budget_seconds': 1800}
            self.assertEqual(registered_schedule(base, acceptance, 'controlled'), acceptance['schedule'])

    async def test_capture_uses_the_actual_selector_then_binds_sources(self):
        from .reader_protocol import capture
        row, query, handle, _ = fixture()
        requests = []

        async def complete(**request):
            requests.append(request)
            raw = ('{"skipping":"forbidden","operation":"successor","target":"control","traversal":"default_shallow_members"}'
                   if len(requests) == 1 else json.dumps({'binding': registered_binding(row, {k: v for k, v in query.items() if k != 'operator'})}))
            return {'choices': [{'message': {'content': raw}, 'finish_reason': 'stop'}]}

        with TemporaryDirectory() as tmp:
            root = self.freeze(Path(tmp))
            await capture(root, completion=complete)
            self.assertEqual(len(requests), 2)
            self.assertNotIn(row['memory_context'][0]['value'], str(requests[0]['messages']))
            self.assertIn(row['memory_context'][0]['value'], requests[1]['messages'][-1]['content'])
            self.assertEqual(requests[0]['max_completion_tokens'], 256)
            self.assertEqual(requests[1]['max_completion_tokens'], 256)
            report = json.loads((root/'report.json').read_text())['variants'][VARIANT]
            self.assertEqual(report['completed_correct'], 1)
            attempts = [json.loads(line) for line in (root/'inference-attempts.jsonl').read_text().splitlines()]
            self.assertEqual([a['role'] for a in attempts], ['selector', 'reader'])

    async def test_accounting_binds_both_actual_replies_to_their_own_requests(self):
        from .reader_protocol import capture
        from .native_reader_capture import audit_attempts
        row, query, handle, _ = fixture()
        requests = []

        async def complete(**request):
            requests.append(request)
            raw = ('{"skipping":"forbidden","operation":"successor","target":"control","traversal":"default_shallow_members"}' if len(requests) == 1 else
                   json.dumps({'binding': registered_binding(row, {k: v for k, v in query.items() if k != 'operator'})}))
            return {'choices': [{'message': {'content': raw}, 'finish_reason': 'stop'}]}

        with TemporaryDirectory() as tmp:
            root = self.freeze(Path(tmp))
            await capture(root, completion=complete)
            audit = audit_attempts(root, ['controlled:'+VARIANT])
            self.assertTrue(audit['complete'], audit)
            self.assertEqual(audit['scheduled'], 2)

    async def test_invalid_selector_stops_before_binding_and_keeps_its_reply(self):
        from .reader_protocol import capture
        from .native_reader_capture import audit_attempts
        requests = []

        async def complete(**request):
            requests.append(request)
            return {'choices': [{'message': {'content': 'No final channel'}, 'finish_reason': 'stop'}]}

        with TemporaryDirectory() as tmp:
            root = self.freeze(Path(tmp))
            await capture(root, completion=complete)
            self.assertEqual(len(requests), 1)
            output = json.loads((root/'outputs.json').read_text())[VARIANT]['controlled']
            self.assertEqual(output['intent_output']['response_raw'], 'No final channel')
            self.assertEqual(output['error_stage'], 'selector')
            self.assertEqual(json.loads((root/'report.json').read_text())['variants'][VARIANT]['completed_correct'], 0)
            audit = audit_attempts(root, ['controlled:'+VARIANT])
            self.assertFalse(audit['complete'])
            self.assertEqual(audit['missing'], ['reader:controlled:'+VARIANT+':1:1'])
            self.assertEqual(audit['faults'], [])

    async def test_expired_selector_cannot_dispatch_a_binder_before_the_timer_runs(self):
        import asyncio
        from unittest.mock import patch
        from .reader_protocol import capture
        loop = asyncio.get_running_loop()
        clock = [loop.time()]
        requests = []

        async def complete(**request):
            requests.append(request)
            clock[0] += 61
            return {'choices': [{'message': {'content': '{"skipping":"forbidden","operation":"successor","target":"control","traversal":"default_shallow_members"}'},
                                 'finish_reason': 'stop'}]}

        with TemporaryDirectory() as tmp:
            root = self.freeze(Path(tmp))
            with patch.object(loop, 'time', side_effect=lambda: clock[0]):
                await capture(root, completion=complete)
            self.assertEqual(len(requests), 1)
            output = json.loads((root/'outputs.json').read_text())[VARIANT]['controlled']
            self.assertEqual(output['error'], 'TimeoutError')

    async def test_recording_delay_cannot_dispatch_a_binder_after_the_shared_deadline(self):
        import asyncio
        from unittest.mock import patch
        from .inference_attempts import AttemptRecorder
        from .reader_protocol import capture
        loop = asyncio.get_running_loop()
        clock, requests = [loop.time()], []
        original = AttemptRecorder.event

        def delayed_recording(recorder, row):
            original(recorder, row)
            if row.get('event') == 'attempt_started' and row.get('role') == 'reader':
                clock[0] += 61

        async def complete(**request):
            requests.append(request)
            return {'choices': [{'message': {'content': '{"skipping":"forbidden","operation":"successor","target":"control","traversal":"default_shallow_members"}'},
                                 'finish_reason': 'stop'}]}

        with TemporaryDirectory() as tmp:
            root = self.freeze(Path(tmp))
            with patch.object(loop, 'time', side_effect=lambda: clock[0]), patch.object(AttemptRecorder, 'event', delayed_recording):
                await capture(root, completion=complete)
            self.assertEqual(len(requests), 1)
            output = json.loads((root/'outputs.json').read_text())[VARIANT]['controlled']
            self.assertEqual(output['binding_error'], 'TimeoutError')


class IntentReplayTests(unittest.IsolatedAsyncioTestCase):
    async def test_two_stage_archive_replays_a_real_controlled_capture_without_models(self):
        from .reader_protocol import freeze, capture
        from .intent_bound_reader import phase_profiles
        from .native_reader_capture import sha
        with TemporaryDirectory() as tmp:
            out = Path(tmp)
            row, query, handle, truth = fixture()
            rows, gold = out/'rows.jsonl', out/'truth.json'
            rows.write_text(json.dumps(row)+'\n')
            gold.write_text(json.dumps({'cases': {'controlled': truth}}))
            cohort = out/'cohort'
            freeze(cohort, rows, gold, 'controlled', None, variants=[VARIANT],
                   generation_profile='intent-first', transport='owned-stdio')
            requests = []
            async def complete(**request):
                requests.append(request)
                raw = ('{"skipping":"forbidden","operation":"successor","target":"control","traversal":"default_shallow_members"}' if len(requests) == 1 else
                       json.dumps({'binding': registered_binding(row, {k: v for k, v in query.items() if k != 'operator'})}))
                return {'choices': [{'message': {'content': raw}, 'finish_reason': 'stop'}]}
            await capture(cohort, completion=complete)
            shutil.copyfile(rows, cohort/'rows.jsonl')
            shutil.copyfile(gold, cohort/'truth.json')
            module = Path(__file__).resolve().parent
            names = ('reader_protocol.py', 'inference_attempts.py', 'source_references.py',
                     'exact_answer_quality.py', 'native_reader_capture.py', 'reader_acceptance.py',
                     'source_navigation.py', 'navigation_workflow.py', 'navigation_operators.py',
                     'question_intent.py', 'intent_bound_reader.py')
            for name in names:
                shutil.copyfile(module/name, out/(name+'.source'))
            (out/'ordered-controls.json').write_text(json.dumps({'controlled': 'Help'}))
            acceptance = {'archives': {name: sha(out/(name+'.source')) for name in names},
                'qualification_scope': 'failure-enriched-exposed-development-pilot',
                'registrations': {'cohort': sha(cohort/'registration.json')},
                'scheduled': 1, 'all_strict_required': 1, 'generation_profile': 'intent-first',
                'phase_profiles': phase_profiles(), 'case_timeout_seconds': 60,
                'request_schedule': {'cohort': ['selector:controlled:'+VARIANT+':1:1', 'reader:controlled:'+VARIANT+':1:1']},
                'ordered_controls_sha256': sha(out/'ordered-controls.json'), 'previous_reports': {}}
            (out/'acceptance.json').write_text(json.dumps(acceptance))
            (out/'capture-terminal.json').write_text(json.dumps({'outcome': 'completed', 'owned_runtime_stopped': True}))
            result = subprocess.run([sys.executable, '-B', '-O', '-m', 'evals.longmemeval_v2.reader_replay',
                                     '--output', str(out)], capture_output=True, text=True, timeout=10)
            self.assertEqual(result.returncode, 0, result.stderr)
            report = json.loads(result.stdout)
            self.assertEqual(report['historical_strict_correct'], 1)
            self.assertTrue(report['accounting']['cohort']['complete'])
            self.assertEqual(report['full_history_activation'], 'NOT_ACTIVATED')

