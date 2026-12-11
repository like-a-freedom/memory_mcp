"""Atomic query selection through the public registered reader workflow."""
import hashlib
import json
from pathlib import Path
import re
from tempfile import TemporaryDirectory
import unittest

from .reader_protocol import capture, classify, freeze, protocol_messages

VARIANT = 'source-query-operators-v4'
SOURCE = "[1] toolbar 'Shelf'\n  [2] button 'Run'\n  [3] link 'Help'\n  [4] button 'Keep'\n[5] paragraph 'Outside'\n"


def example():
    row = {'question_id': 'filtered', 'question_text': 'Among buttons in Shelf, which follows Run?',
           'prompt_messages': [], 'memory_context': [{'type': 'text', 'value': SOURCE}]}
    query = {'operation': 'successor', 'scope': {'name': 'Shelf', 'role': 'toolbar'},
             'traversal': 'children', 'role': 'button',
             'anchor': {'name': 'Run', 'role': 'button'}, 'relation': 'next_matching'}
    truth = {'answer_kind': 'positive', 'accepted_answers': ['Keep'],
             'navigation_intent': {'route': 'query', 'allowed_queries': [query]},
             'evidence_alternatives': [[{'source_item_index': 0,
                 'raw_sha256': hashlib.sha256(SOURCE.encode()).hexdigest(), 'raw_range': [0, len(SOURCE)]}]]}
    return row, truth, query


def reply(row, operator='next_button'):
    handle = re.search(r'^SOURCE ([^:]+):', protocol_messages(row, VARIANT)[-1]['content'], re.MULTILINE)[1]
    return {'query': {'operator': operator,
                     'scope': {'node_label': 'Shelf', 'node_role': 'toolbar'},
                     'traversal': 'children', 'anchor': {'node_label': 'Run', 'node_role': 'button'}},
            'source_items': [handle]}


class OperatorCaptureTests(unittest.IsolatedAsyncioTestCase):
    async def test_capture_executes_filtered_next_without_a_separate_relation_choice(self):
        row, truth, canonical = example()
        async def complete(**request):
            return {'choices': [{'message': {'content': json.dumps(reply(row))}, 'finish_reason': 'stop'}]}
        with TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root/'rows.jsonl').write_text(json.dumps(row)+'\n')
            (root/'truth.json').write_text(json.dumps({'cases': {'filtered': truth}}))
            freeze(root/'capture', root/'rows.jsonl', root/'truth.json', 'controlled', None,
                   variants=[VARIANT], transport='owned-stdio')
            await capture(root/'capture', completion=complete)
            output = json.loads((root/'capture/outputs.json').read_text())[VARIANT]['filtered']
            self.assertEqual(output['navigation_execution']['query'], canonical)
            self.assertEqual(json.loads(output['response_raw'])['answer'], 'Keep')
            self.assertTrue(classify(row, truth, output, VARIANT)['completed_correct'])

    async def test_registered_reasoning_profile_reaches_backend_and_strict_grader(self):
        row, truth, _ = example()
        calls = []
        async def complete(**request):
            calls.append(request)
            return {'choices': [{'message': {'content': 'trace</think>'+json.dumps(reply(row))},
                                 'finish_reason': 'stop'}]}
        with TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root/'rows.jsonl').write_text(json.dumps(row)+'\n')
            (root/'truth.json').write_text(json.dumps({'cases': {'filtered': truth}}))
            freeze(root/'capture', root/'rows.jsonl', root/'truth.json', 'controlled', None,
                   variants=[VARIANT], transport='owned-stdio', generation_profile='reasoning-1024')
            await capture(root/'capture', completion=complete)
            self.assertEqual(calls[0]['max_completion_tokens'], 1024)
            self.assertIs(calls[0]['extra_body']['chat_template_kwargs']['enable_thinking'], True)
            report = json.loads((root/'capture/report.json').read_text())
            self.assertEqual(report['variants'][VARIANT]['completed_correct'], 1)

    async def test_reasoning_sampling_mismatch_is_rejected_before_any_request(self):
        row, truth, _ = example()
        calls = []
        async def complete(**request):
            calls.append(request)
            raise RuntimeError('must not reach backend')
        with TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root/'rows.jsonl').write_text(json.dumps(row)+'\n')
            (root/'truth.json').write_text(json.dumps({'cases': {'filtered': truth}}))
            freeze(root/'capture', root/'rows.jsonl', root/'truth.json', 'controlled', None,
                   variants=[VARIANT], transport='owned-stdio', generation_profile='reasoning-1024')
            path = root/'capture/registration.json'
            plan = json.loads(path.read_text())
            plan['sampling']['max_completion_tokens'] = 256
            path.write_text(json.dumps(plan))
            with self.assertRaisesRegex(ValueError, 'sampling'):
                await capture(root/'capture', completion=complete)
            self.assertEqual(calls, [])
            self.assertFalse((root/'capture/capture-started.json').exists())

    async def test_changed_operator_adapter_pin_is_rejected_before_any_request(self):
        row, truth, _ = example()
        calls = []
        async def complete(**request):
            calls.append(request)
            return {'choices': [{'message': {'content': json.dumps(reply(row))}, 'finish_reason': 'stop'}]}
        with TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root/'rows.jsonl').write_text(json.dumps(row)+'\n')
            (root/'truth.json').write_text(json.dumps({'cases': {'filtered': truth}}))
            freeze(root/'capture', root/'rows.jsonl', root/'truth.json', 'controlled', None,
                   variants=[VARIANT], transport='owned-stdio')
            path = root/'capture/registration.json'
            plan = json.loads(path.read_text())
            plan['navigation_operators_sha256'] = '0'*64
            path.write_text(json.dumps(plan))
            with self.assertRaisesRegex(ValueError, 'scorer identity'):
                await capture(root/'capture', completion=complete)
            self.assertEqual(calls, [])


class OperatorBehaviorTests(unittest.TestCase):
    def execute(self, row, request):
        from .navigation_workflow import execute
        return execute(row, {'finish_reason': 'stop', 'response_raw': json.dumps(request)},
                       typed_labels=True, atomic_operators=True)

    def test_reasoned_execution_retains_full_reply_and_replays_strictly(self):
        from .navigation_workflow import execute, classify as grade
        from .reader_protocol import project_sources
        row, truth, _ = example()
        raw = 'internal selection trace</think>' + json.dumps(reply(row))
        output = execute(row, {'finish_reason': 'stop', 'response_raw': raw},
                         typed_labels=True, atomic_operators=True, reasoning=True)
        self.assertEqual(output['model_response_raw'], raw)
        self.assertEqual(output['navigation_execution']['model_reply_sha256'],
                         hashlib.sha256(raw.encode()).hexdigest())
        self.assertTrue(grade(row, truth, output, project_sources(row['memory_context']),
                             typed_labels=True, atomic_operators=True, reasoning=True)['completed_correct'])
        self.assertFalse(grade(row, truth, output, project_sources(row['memory_context']),
                              typed_labels=True, atomic_operators=True)['completed_correct'])

    def test_reasoning_does_not_repair_wrong_final_operator(self):
        from .navigation_workflow import execute, classify as grade
        from .reader_protocol import project_sources
        row, truth, _ = example()
        raw = json.dumps(reply(row)) + '</think>' + json.dumps(reply(row, 'adjacent_node'))
        output = execute(row, {'finish_reason': 'stop', 'response_raw': raw},
                         typed_labels=True, atomic_operators=True, reasoning=True)
        self.assertEqual(json.loads(output['response_raw'])['answer'], 'Help')
        self.assertFalse(grade(row, truth, output, project_sources(row['memory_context']),
                              typed_labels=True, atomic_operators=True, reasoning=True)['completed_correct'])

    def test_reasoned_reply_without_boundary_is_not_executed(self):
        from .navigation_workflow import execute
        row, _, _ = example()
        with self.assertRaisesRegex(ValueError, 'boundary'):
            execute(row, {'finish_reason': 'stop', 'response_raw': json.dumps(reply(row))},
                    typed_labels=True, atomic_operators=True, reasoning=True)

    def test_changed_reasoning_bytes_invalidate_retained_execution(self):
        from .navigation_workflow import execute, classify as grade
        from .reader_protocol import project_sources
        row, truth, _ = example()
        output = execute(row, {'finish_reason': 'stop',
                              'response_raw': 'original</think>' + json.dumps(reply(row))},
                         typed_labels=True, atomic_operators=True, reasoning=True)
        output['model_response_raw'] = 'changed</think>' + json.dumps(reply(row))
        self.assertFalse(grade(row, truth, output, project_sources(row['memory_context']),
                              typed_labels=True, atomic_operators=True, reasoning=True)['completed_correct'])

    def test_adjacent_node_returns_the_link_instead_of_skipping_it(self):
        row, _, _ = example()
        output = self.execute(row, reply(row, 'adjacent_node'))
        self.assertEqual(json.loads(output['response_raw'])['answer'], 'Help')
        self.assertEqual(output['navigation_execution']['query']['relation'], 'immediate')
        self.assertIsNone(output['navigation_execution']['query']['role'])

    def test_adjacent_button_does_not_repair_a_wrong_role_into_next_button(self):
        row, truth, _ = example()
        output = self.execute(row, reply(row, 'adjacent_button'))
        self.assertEqual(json.loads(output['response_raw'])['answer'], 'UNKNOWN')
        self.assertFalse(classify(row, truth, output, VARIANT)['completed_correct'])

    def test_coincidentally_equal_answer_from_wrong_target_role_fails(self):
        row, truth, _ = example()
        row['memory_context'][0]['value'] = SOURCE.replace("  [3] link 'Help'\n", '')
        source = row['memory_context'][0]['value']
        truth['evidence_alternatives'][0][0].update(raw_sha256=hashlib.sha256(source.encode()).hexdigest(),
                                                  raw_range=[0,len(source)])
        output = self.execute(row, reply(row, 'next_control'))
        result = classify(row, truth, output, VARIANT)
        self.assertTrue(result['value_correct'])
        self.assertFalse(result['intent_correct'])
        self.assertFalse(result['completed_correct'])

    def test_canonical_relation_field_cannot_override_an_atomic_operator(self):
        row, _, _ = example()
        request = reply(row)
        request['query']['relation'] = 'immediate'
        with self.assertRaises(ValueError):
            self.execute(row, request)

    def test_unknown_operator_is_not_guessed_from_the_question(self):
        row, _, _ = example()
        with self.assertRaises(ValueError):
            self.execute(row, reply(row, 'next_node'))

    def test_count_requires_null_anchor(self):
        row, _, _ = example()
        with self.assertRaises(ValueError):
            self.execute(row, reply(row, 'count_buttons'))

    def test_count_controls_includes_both_button_and_link_roles(self):
        row, _, _ = example()
        request = reply(row, 'count_controls')
        request['query']['anchor'] = None
        output = self.execute(row, request)
        self.assertEqual(json.loads(output['response_raw'])['answer'], '3')

    def test_between_nodes_preserves_ordered_typed_boundaries(self):
        row, _, _ = example()
        request = reply(row, 'between_nodes')
        request['query']['anchor'] = {'first': {'node_label': 'Run', 'node_role': 'button'},
                                      'last': {'node_label': 'Keep', 'node_role': 'button'}}
        output = self.execute(row, request)
        self.assertEqual(json.loads(output['response_raw'])['answer'], 'Help')

    def test_region_count_closes_only_the_explicit_observed_interval(self):
        row, truth, _ = example()
        source = "[1] main ''\n  [2] button 'Run'\n  [3] link 'Help'\n  [4] button 'Keep'\n  [5] button 'Other'\n"
        row['memory_context'] = [{'type': 'text', 'value': source}]
        request = reply(row, 'count_controls')
        request['query'].update(anchor=None, scope={'node_label': '', 'node_role': 'main',
            'contains': {'node_label': 'Run', 'node_role': 'button'},
            'bounds': {'first': {'node_label': 'Run', 'node_role': 'button'},
                       'last': {'node_label': 'Keep', 'node_role': 'button'}}})
        canonical = {'operation': 'count', 'scope': {'name': '', 'role': 'main',
            'contains': {'name': 'Run', 'role': 'button'},
            'bounds': {'first': {'name': 'Run', 'role': 'button'}, 'last': {'name': 'Keep', 'role': 'button'}}},
            'traversal': 'children', 'role': 'interactive', 'anchor': None, 'relation': None}
        truth.update(accepted_answers=['3'], navigation_intent={'route': 'query', 'allowed_queries': [canonical]},
                     evidence_alternatives=[[{'source_item_index': 0,
                         'raw_sha256': hashlib.sha256(source.encode()).hexdigest(), 'raw_range': [0,len(source)]}]])
        output = self.execute(row, request)
        self.assertEqual(output['navigation_execution']['query'], canonical)
        self.assertTrue(classify(row, truth, output, VARIANT)['completed_correct'])
        self.assertFalse(classify(row, truth, output, 'source-query-labels-v2')['completed_correct'])

    def test_receipt_mutation_cannot_change_the_executed_operator(self):
        row, truth, _ = example()
        output = self.execute(row, reply(row))
        output['navigation_execution']['query']['role'] = 'interactive'
        self.assertFalse(classify(row, truth, output, VARIANT)['navigation_executed'])

    def test_direct_prose_answer_retains_the_registered_direct_route(self):
        row, truth, _ = example()
        row['memory_context'] = [{'type': 'text', 'value': 'Retention is 45 days.'}]
        source = row['memory_context'][0]['value']
        request = reply(row)
        request = {'answer': '45 days', 'source_items': request['source_items']}
        truth.update(accepted_answers=['45 days'], navigation_intent={'route': 'direct'},
                     evidence_alternatives=[[{'source_item_index':0,
                         'raw_sha256':hashlib.sha256(source.encode()).hexdigest(), 'raw_range':[0,len(source)]}]])
        self.assertTrue(classify(row, truth, self.execute(row, request), VARIANT)['completed_correct'])

    def test_direct_answer_does_not_bypass_a_registered_query(self):
        row, truth, _ = example()
        request = {'answer':'Keep', 'source_items':reply(row)['source_items']}
        result = classify(row, truth, self.execute(row, request), VARIANT)
        self.assertTrue(result['value_correct'])
        self.assertFalse(result['completed_correct'])

    def test_registered_operator_prompts_replay_from_archives_without_live_modules(self):
        import subprocess
        import sys
        row, truth, _ = example()
        with TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root/'rows.jsonl').write_text(json.dumps(row)+'\n')
            (root/'truth.json').write_text(json.dumps({'cases': {'filtered': truth}}))
            freeze(root/'one', root/'rows.jsonl', root/'truth.json', 'controlled', None,
                   variants=[VARIANT], transport='owned-stdio')
            (root/'one/rows.jsonl').write_bytes((root/'rows.jsonl').read_bytes())
            (root/'one/truth.json').write_bytes((root/'truth.json').read_bytes())
            archives = {}
            for name in ('exact_answer_quality.py', 'inference_attempts.py', 'source_references.py',
                         'reader_protocol.py', 'native_reader_capture.py', 'reader_acceptance.py',
                         'source_navigation.py', 'navigation_workflow.py', 'navigation_operators.py'):
                data = Path(__file__).with_name(name).read_bytes()
                (root/(name+'.source')).write_bytes(data)
                archives[name] = hashlib.sha256(data).hexdigest()
            (root/'ordered-controls.json').write_text('{}')
            (root/'acceptance.json').write_text(json.dumps({'archives': archives,
                'registrations': {'one': hashlib.sha256((root/'one/registration.json').read_bytes()).hexdigest()},
                'previous_reports': {}, 'ordered_controls_sha256': hashlib.sha256(b'{}').hexdigest(),
                'scheduled': 1, 'all_strict_required': 1}))
            result = subprocess.run([sys.executable, '-O', '-B', '-m', 'evals.longmemeval_v2.reader_replay',
                                     '--output', str(root), '--validate-only'],
                                    text=True, capture_output=True, timeout=20)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(json.loads(result.stdout)['validated_cases'], 1)
