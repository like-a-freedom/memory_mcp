"""Application controls for model-selected, source-only navigation."""
import hashlib
import json
import re
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from .reader_protocol import capture, classify, freeze, protocol_messages, summarize
from .reader_acceptance import decide
from .navigation_workflow import execute

VARIANT = 'source-query-execution-v1'
EXPECTED_QUERY = {'operation': 'successor', 'scope': {'name': 'Tools', 'role': 'toolbar'},
                  'traversal': 'children', 'role': 'button',
                  'anchor': {'name': 'Save', 'role': 'button'}, 'relation': 'immediate'}


class NavigationWorkflowTests(unittest.IsolatedAsyncioTestCase):
    def test_model_free_preflight_rejects_an_unregistered_task_intent(self):
        source = "[1] toolbar 'Tools'\n  [2] button 'Save'\n[3] paragraph 'Outside'\n"
        row = {'question_id': 'controlled', 'question_text': 'What follows Save in Tools?',
               'prompt_messages': [], 'memory_context': [{'type': 'text', 'value': source}]}
        truth = {'answer_kind': 'false_premise', 'accepted_answers': ['None'],
                 'evidence_alternatives': [[{'source_item_index': 0,
                    'raw_sha256': hashlib.sha256(source.encode()).hexdigest(), 'raw_range': [0, len(source)]}]]}
        with self.assertRaisesRegex(ValueError, 'intent'):
            summarize([row], {'controlled': truth}, {}, VARIANT)

    def test_prose_answer_requires_the_registered_direct_route(self):
        source = 'Cedar retention is 45 days.'
        row = {'question_id': 'prose', 'question_text': 'What is Cedar retention?',
               'prompt_messages': [], 'memory_context': [{'type': 'text', 'value': source}]}
        truth = {'answer_kind': 'positive', 'accepted_answers': ['45 days'],
                 'navigation_intent': {'route': 'direct'},
                 'evidence_alternatives': [[{'source_item_index': 0,
                    'raw_sha256': hashlib.sha256(source.encode()).hexdigest(), 'raw_range': [0, len(source)]}]]}
        handle = re.search(r'^SOURCE ([^:]+):', protocol_messages(row, VARIANT)[-1]['content'], re.MULTILINE)[1]
        output = execute(row, {'finish_reason': 'stop', 'response_raw': json.dumps(
            {'answer': '45 days', 'sources': [handle]})})
        self.assertTrue(classify(row, truth, output, VARIANT)['completed_correct'])

    def test_direct_answer_cannot_bypass_a_structural_task(self):
        source = "[1] toolbar 'Tools'\n  [2] button 'Save'\n[3] paragraph 'Outside'\n"
        row = {'question_id': 'controlled', 'question_text': 'What follows Save in Tools?',
               'prompt_messages': [], 'memory_context': [{'type': 'text', 'value': source}]}
        truth = {'answer_kind': 'false_premise', 'accepted_answers': ['None'],
                 'navigation_intent': {'route': 'query', 'allowed_queries': [EXPECTED_QUERY]},
                 'evidence_alternatives': [[{'source_item_index': 0,
                    'raw_sha256': hashlib.sha256(source.encode()).hexdigest(), 'raw_range': [0, len(source)]}]]}
        handle = re.search(r'^SOURCE ([^:]+):', protocol_messages(row, VARIANT)[-1]['content'], re.MULTILINE)[1]
        output = execute(row, {'finish_reason': 'stop', 'response_raw': json.dumps(
            {'answer': 'None', 'sources': [handle]})})
        result = classify(row, truth, output, VARIANT)
        self.assertTrue(result['value_correct'])
        self.assertFalse(result['intent_correct'])
        self.assertFalse(result['completed_correct'])

    def test_right_value_from_the_wrong_operation_does_not_pass(self):
        source = "[1] toolbar 'Tools'\n  [2] button 'Save'\n[3] paragraph 'Outside'\n"
        row = {'question_id': 'controlled', 'question_text': 'What follows Save in Tools?',
               'prompt_messages': [], 'memory_context': [{'type': 'text', 'value': source}]}
        truth = {'answer_kind': 'false_premise', 'accepted_answers': ['None'],
                 'navigation_intent': {'route': 'query', 'allowed_queries': [EXPECTED_QUERY]},
                 'evidence_alternatives': [[{'source_item_index': 0,
                    'raw_sha256': hashlib.sha256(source.encode()).hexdigest(), 'raw_range': [0, len(source)]}]]}
        handle = re.search(r'^SOURCE ([^:]+):', protocol_messages(row, VARIANT)[-1]['content'], re.MULTILINE)[1]
        wrong = {**EXPECTED_QUERY, 'operation': 'enumerate', 'role': 'link', 'anchor': None, 'relation': None}
        output = execute(row, {'finish_reason': 'stop', 'response_raw': json.dumps({'query': wrong, 'sources': [handle]})})
        result = classify(row, truth, output, VARIANT)
        self.assertTrue(result['value_correct'])
        self.assertFalse(result['completed_correct'])

    def test_a_receipt_with_a_boolean_source_index_is_rejected(self):
        source = "[1] toolbar 'Tools'\n  [2] button 'Save'\n[3] paragraph 'Outside'\n"
        row = {'question_id': 'controlled', 'question_text': 'What follows Save in Tools?',
               'prompt_messages': [], 'memory_context': [{'type': 'text', 'value': source}]}
        truth = {'answer_kind': 'false_premise', 'accepted_answers': ['None'],
                 'navigation_intent': {'route': 'query', 'allowed_queries': [EXPECTED_QUERY]},
                 'evidence_alternatives': [[{'source_item_index': 0,
                    'raw_sha256': hashlib.sha256(source.encode()).hexdigest(), 'raw_range': [0, len(source)]}]]}
        handle = re.search(r'^SOURCE ([^:]+):', protocol_messages(row, VARIANT)[-1]['content'], re.MULTILINE)[1]
        query = {'operation': 'successor', 'scope': {'name': 'Tools', 'role': 'toolbar'},
                 'traversal': 'children', 'role': 'button',
                 'anchor': {'name': 'Save', 'role': 'button'}, 'relation': 'immediate'}
        output = execute(row, {'finish_reason': 'stop', 'response_raw': json.dumps({'query': query, 'sources': [handle]})})
        output['navigation_execution']['result']['source_item_indices'] = [False]
        result = classify(row, truth, output, VARIANT)
        self.assertFalse(result['navigation_executed'])
        self.assertFalse(result['completed_correct'])

    def test_a_correct_answer_without_an_executed_query_cannot_pass(self):
        source = "[1] toolbar 'Tools'\n  [2] button 'Save'\n[3] paragraph 'Outside'\n"
        row = {'question_id': 'controlled', 'question_text': 'What follows Save in Tools?',
               'prompt_messages': [], 'memory_context': [{'type': 'text', 'value': source}]}
        truth = {'answer_kind': 'false_premise', 'accepted_answers': ['None'],
                 'navigation_intent': {'route': 'query', 'allowed_queries': [EXPECTED_QUERY]},
                 'evidence_alternatives': [[{'source_item_index': 0,
                    'raw_sha256': hashlib.sha256(source.encode()).hexdigest(), 'raw_range': [0, len(source)]}]]}
        handle = re.search(r'^SOURCE ([^:]+):', protocol_messages(row, VARIANT)[-1]['content'], re.MULTILINE)[1]
        result = classify(row, truth, {'finish_reason': 'stop', 'response_raw': json.dumps(
            {'answer': 'None', 'sources': [handle]})}, VARIANT)
        self.assertTrue(result['value_correct'])
        self.assertTrue(result['source_bound'])
        self.assertFalse(result['navigation_executed'])
        self.assertFalse(result['completed_correct'])

    def test_registered_workflow_replays_without_a_model_or_live_modules(self):
        source = "[1] toolbar 'Tools'\n  [2] button 'Save'\n[3] paragraph 'Outside'\n"
        row = {'question_id': 'controlled', 'question_text': 'What follows Save in Tools?',
               'prompt_messages': [], 'memory_context': [{'type': 'text', 'value': source}]}
        truth = {'cases': {'controlled': {'answer_kind': 'false_premise', 'accepted_answers': ['None'],
                 'navigation_intent': {'route': 'query', 'allowed_queries': [EXPECTED_QUERY]},
                 'evidence_alternatives': [[{'source_item_index': 0,
                    'raw_sha256': hashlib.sha256(source.encode()).hexdigest(), 'raw_range': [0, len(source)]}]]}}}
        with TemporaryDirectory() as directory:
            root = Path(directory)
            (root/'rows.jsonl').write_text(json.dumps(row)+'\n')
            (root/'truth.json').write_text(json.dumps(truth))
            freeze(root/'one', root/'rows.jsonl', root/'truth.json', 'controlled', None,
                   variants=[VARIANT], transport='owned-stdio')
            (root/'one/rows.jsonl').write_bytes((root/'rows.jsonl').read_bytes())
            (root/'one/truth.json').write_bytes((root/'truth.json').read_bytes())
            archives = {}
            for name in ('exact_answer_quality.py', 'inference_attempts.py', 'source_references.py',
                         'reader_protocol.py', 'native_reader_capture.py', 'reader_acceptance.py',
                         'source_navigation.py', 'navigation_workflow.py'):
                data = Path(__file__).with_name(name).read_bytes()
                (root/(name+'.source')).write_bytes(data)
                archives[name] = hashlib.sha256(data).hexdigest()
            (root/'ordered-controls.json').write_text('{}')
            acceptance = {'archives': archives, 'registrations': {'one': hashlib.sha256(
                (root/'one/registration.json').read_bytes()).hexdigest()}, 'previous_reports': {},
                'ordered_controls_sha256': hashlib.sha256(b'{}').hexdigest(), 'scheduled': 1, 'all_strict_required': 1}
            (root/'acceptance.json').write_text(json.dumps(acceptance))
            result = subprocess.run([sys.executable, '-O', '-B', '-m', 'evals.longmemeval_v2.reader_replay',
                                     '--output', str(root), '--validate-only'], text=True,
                                    capture_output=True, timeout=20)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(json.loads(result.stdout)['validated_cases'], 1)

    async def test_capture_rejects_a_different_executor_before_calling_the_model(self):
        source = "[1] toolbar 'Tools'\n  [2] button 'Save'\n[3] paragraph 'Outside'\n"
        row = {'question_id': 'controlled', 'question_text': 'What follows Save in Tools?',
               'prompt_messages': [], 'memory_context': [{'type': 'text', 'value': source}]}
        truth = {'cases': {'controlled': {'answer_kind': 'false_premise', 'accepted_answers': ['None'],
                 'navigation_intent': {'route': 'query', 'allowed_queries': [EXPECTED_QUERY]},
                 'evidence_alternatives': [[{'source_item_index': 0,
                    'raw_sha256': hashlib.sha256(source.encode()).hexdigest(), 'raw_range': [0, len(source)]}]]}}}
        calls = []
        async def complete(**request):
            calls.append(request)
            raise RuntimeError('must not call an unregistered executor')
        with TemporaryDirectory() as directory:
            root = Path(directory)
            (root/'rows.jsonl').write_text(json.dumps(row)+'\n')
            (root/'truth.json').write_text(json.dumps(truth))
            freeze(root/'capture', root/'rows.jsonl', root/'truth.json', 'controlled', None,
                   variants=[VARIANT], transport='owned-stdio')
            registration = root/'capture/registration.json'
            plan = json.loads(registration.read_text())
            plan['navigation_executor_sha256'] = '0' * 64
            registration.write_text(json.dumps(plan))
            with self.assertRaises(ValueError):
                await capture(root/'capture', completion=complete)
            self.assertEqual(calls, [])

    async def test_capture_executes_model_query_and_persists_the_original_reply(self):
        source = "[1] toolbar 'Tools'\n  [2] button 'Save'\n[3] paragraph 'Outside'\n"
        row = {'question_id': 'controlled', 'question_text': 'What follows Save in Tools?',
               'prompt_messages': [], 'memory_context': [{'type': 'text', 'value': source}]}
        truth = {'cases': {'controlled': {'answer_kind': 'false_premise', 'accepted_answers': ['None'],
                 'navigation_intent': {'route': 'query', 'allowed_queries': [EXPECTED_QUERY]},
                 'evidence_alternatives': [[{'source_item_index': 0,
                    'raw_sha256': hashlib.sha256(source.encode()).hexdigest(), 'raw_range': [0, len(source)]}]]}}}
        query = {'operation': 'successor', 'scope': {'name': 'Tools', 'role': 'toolbar'},
                 'traversal': 'children', 'role': 'button',
                 'anchor': {'name': 'Save', 'role': 'button'}, 'relation': 'immediate'}
        replies = []
        async def complete(**request):
            handle = re.search(r'^SOURCE ([^:]+):', request['messages'][-1]['content'], re.MULTILINE)[1]
            replies.append(json.dumps({'query': query, 'sources': [handle]}))
            return {'choices': [{'message': {'content': replies[-1]}, 'finish_reason': 'stop'}]}
        with TemporaryDirectory() as directory:
            root = Path(directory)
            (root/'rows.jsonl').write_text(json.dumps(row)+'\n')
            (root/'truth.json').write_text(json.dumps(truth))
            freeze(root/'capture', root/'rows.jsonl', root/'truth.json', 'controlled', None,
                   variants=[VARIANT], transport='owned-stdio')
            await capture(root/'capture', completion=complete)
            output = json.loads((root/'capture/outputs.json').read_text())[VARIANT]['controlled']
            self.assertEqual(output['model_response_raw'], replies[0])
            self.assertEqual(output['navigation_execution']['result']['state'], 'absent')
            report = json.loads((root/'capture/report.json').read_text())
            self.assertEqual(report['variants'][VARIANT]['completed_correct'], 1)
            acceptance = decide({'controlled': report['variants'][VARIANT]}, {}, {}, scheduled=1)
            self.assertEqual(acceptance['decision'], 'PASS')

    def test_freeze_pins_the_navigation_executor_and_source_catalog(self):
        source = "[1] toolbar 'Tools'\n  [2] button 'Save'\n[3] paragraph 'Outside'\n"
        row = {'question_id': 'controlled', 'question_text': 'What follows Save in Tools?',
               'prompt_messages': [], 'memory_context': [{'type': 'text', 'value': source}]}
        truth = {'cases': {'controlled': {'answer_kind': 'false_premise', 'accepted_answers': ['None'],
                 'navigation_intent': {'route': 'query', 'allowed_queries': [EXPECTED_QUERY]},
                 'evidence_alternatives': [[{'source_item_index': 0,
                    'raw_sha256': hashlib.sha256(source.encode()).hexdigest(), 'raw_range': [0, len(source)]}]]}}}
        with TemporaryDirectory() as directory:
            root = Path(directory)
            (root/'rows.jsonl').write_text(json.dumps(row)+'\n')
            (root/'truth.json').write_text(json.dumps(truth))
            freeze(root/'capture', root/'rows.jsonl', root/'truth.json', 'controlled', None,
                   variants=[VARIANT], transport='owned-stdio')
            plan = json.loads((root/'capture/registration.json').read_text())
            self.assertEqual(plan['navigation_executor_sha256'], hashlib.sha256(
                Path(__file__).with_name('source_navigation.py').read_bytes()).hexdigest())
            self.assertEqual(plan['navigation_workflow_sha256'], hashlib.sha256(
                Path(__file__).with_name('navigation_workflow.py').read_bytes()).hexdigest())
            catalog = json.loads((root/'capture/item-reference-catalog.json').read_text())
            self.assertEqual(len(catalog['controlled']), 1)

    def test_prompt_delivers_the_query_contract_and_original_source(self):
        source = "[1] toolbar 'Tools'\n  [2] button 'Save'\n[3] paragraph 'Outside'\n"
        row = {'question_id': 'controlled', 'question_text': 'What follows Save in Tools?',
               'memory_context': [{'type': 'text', 'value': source}]}
        messages = protocol_messages(row, VARIANT)
        self.assertIn('next_matching', messages[0]['content'])
        self.assertIn('immediate', messages[0]['content'])
        self.assertIn(source, messages[-1]['content'])
        self.assertIn(row['question_text'], messages[-1]['content'])


if __name__ == '__main__':
    unittest.main()
