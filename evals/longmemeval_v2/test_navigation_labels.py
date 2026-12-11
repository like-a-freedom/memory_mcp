"""Public workflow controls for distinct source and node identities."""
import hashlib
import json
import re
import unittest

from .reader_protocol import classify, protocol_messages
from .navigation_workflow import execute

VARIANT = 'source-query-labels-v2'


class NavigationLabelsTests(unittest.TestCase):
    def test_a_node_label_and_item_reference_have_distinct_roles(self):
        source = "[1] toolbar 'Tools'\n  [2] button 'Save'\n  [3] button 'Open'\n[4] paragraph 'Outside'\n"
        row = {'question_id': 'controlled', 'question_text': 'What immediately follows Save in Tools?',
               'prompt_messages': [], 'memory_context': [{'type': 'text', 'value': source}]}
        query = {'operation': 'successor', 'scope': {'node_label': 'Tools', 'node_role': 'toolbar'},
                 'traversal': 'children', 'role': 'button',
                 'anchor': {'node_label': 'Save', 'node_role': 'button'}, 'relation': 'immediate'}
        truth = {'answer_kind': 'positive', 'accepted_answers': ['Open'],
                 'navigation_intent': {'route': 'query', 'allowed_queries': [{**query,
                     'scope': {'name': 'Tools', 'role': 'toolbar'},
                     'anchor': {'name': 'Save', 'role': 'button'}}]},
                 'evidence_alternatives': [[{'source_item_index': 0,
                     'raw_sha256': hashlib.sha256(source.encode()).hexdigest(), 'raw_range': [0, len(source)]}]]}
        prompt = protocol_messages(row, VARIANT)
        handle = re.search(r'^SOURCE ([^:]+):', prompt[-1]['content'], re.MULTILINE)[1]
        output = execute(row, {'finish_reason': 'stop', 'response_raw': json.dumps(
            {'query': query, 'source_items': [handle]})}, typed_labels=True)
        result = classify(row, truth, output, VARIANT)
        self.assertTrue(result['navigation_executed'])
        self.assertTrue(result['completed_correct'])

    def test_a_requested_missing_anchor_remains_unknown(self):
        source = "[1] toolbar 'Tools'\n  [2] button 'Open'\n[3] paragraph 'Outside'\n"
        row = {'question_id': 'missing', 'question_text': 'What follows Save in Tools?',
               'prompt_messages': [], 'memory_context': [{'type': 'text', 'value': source}]}
        query = {'operation': 'successor', 'scope': {'node_label': 'Tools', 'node_role': 'toolbar'},
                 'traversal': 'children', 'role': 'button',
                 'anchor': {'node_label': 'Save', 'node_role': 'button'}, 'relation': 'immediate'}
        handle = re.search(r'^SOURCE ([^:]+):', protocol_messages(row, VARIANT)[-1]['content'], re.MULTILINE)[1]
        output = execute(row, {'finish_reason': 'stop', 'response_raw': json.dumps(
            {'query': query, 'source_items': [handle]})}, typed_labels=True)
        self.assertEqual(output['navigation_execution']['result']['state'], 'unknown')
        self.assertEqual(json.loads(output['response_raw'])['answer'], 'UNKNOWN')

    def test_an_item_handle_is_not_silently_resolved_to_a_node_label(self):
        source = "[1] toolbar 'Tools'\n  [2] button 'Save'\n[3] paragraph 'Outside'\n"
        row = {'question_id': 'confused', 'question_text': 'What follows Save in Tools?',
               'prompt_messages': [], 'memory_context': [{'type': 'text', 'value': source}]}
        handle = re.search(r'^SOURCE ([^:]+):', protocol_messages(row, VARIANT)[-1]['content'], re.MULTILINE)[1]
        query = {'operation': 'successor', 'scope': {'node_label': handle, 'node_role': 'toolbar'},
                 'traversal': 'children', 'role': 'button',
                 'anchor': {'node_label': 'Save', 'node_role': 'button'}, 'relation': 'immediate'}
        output = execute(row, {'finish_reason': 'stop', 'response_raw': json.dumps(
            {'query': query, 'source_items': [handle]})}, typed_labels=True)
        self.assertEqual(output['navigation_execution']['query']['scope']['name'], handle)
        self.assertEqual(output['navigation_execution']['result']['state'], 'unknown')

    def test_a_bare_typed_query_is_rejected_without_envelope_repair(self):
        row = {'question_id': 'bare', 'memory_context': []}
        query = {'operation': 'count', 'scope': {'node_label': 'Tools', 'node_role': 'toolbar'},
                 'traversal': 'children', 'role': 'button', 'anchor': None, 'relation': None}
        with self.assertRaisesRegex(ValueError, 'query and'):
            execute(row, {'finish_reason': 'stop', 'response_raw': json.dumps(query)}, typed_labels=True)


class NavigationLabelsCaptureTests(unittest.IsolatedAsyncioTestCase):
    async def test_capture_executes_typed_labels_and_retains_the_original_reply(self):
        from pathlib import Path
        from tempfile import TemporaryDirectory
        from .reader_protocol import capture, freeze
        source = "[1] toolbar 'Tools'\n  [2] button 'Save'\n[3] paragraph 'Outside'\n"
        row = {'question_id': 'controlled', 'question_text': 'What follows Save in Tools?',
               'prompt_messages': [], 'memory_context': [{'type': 'text', 'value': source}]}
        query = {'operation': 'successor', 'scope': {'node_label': 'Tools', 'node_role': 'toolbar'},
                 'traversal': 'children', 'role': 'button',
                 'anchor': {'node_label': 'Save', 'node_role': 'button'}, 'relation': 'immediate'}
        canonical = {**query, 'scope': {'name': 'Tools', 'role': 'toolbar'},
                     'anchor': {'name': 'Save', 'role': 'button'}}
        truth = {'cases': {'controlled': {'answer_kind': 'false_premise', 'accepted_answers': ['None'],
                 'navigation_intent': {'route': 'query', 'allowed_queries': [canonical]},
                 'evidence_alternatives': [[{'source_item_index': 0,
                     'raw_sha256': hashlib.sha256(source.encode()).hexdigest(), 'raw_range': [0, len(source)]}]]}}}
        replies = []
        async def complete(**request):
            handle = re.search(r'^SOURCE ([^:]+):', request['messages'][-1]['content'], re.MULTILINE)[1]
            replies.append(json.dumps({'query': query, 'source_items': [handle]}))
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
