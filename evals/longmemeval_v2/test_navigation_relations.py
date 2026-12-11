"""Public prompt/capture seam for unambiguous adjacency versus role-filtered order."""
import hashlib
import json
from pathlib import Path
import re
from tempfile import TemporaryDirectory
import unittest

from .reader_protocol import capture, freeze, protocol_messages

VARIANT = 'source-query-relations-v3'


class RelationsCaptureTests(unittest.IsolatedAsyncioTestCase):
    async def test_capture_executes_a_role_filtered_successor_without_answer_repair(self):
        source = "[1] toolbar 'Shelf'\n  [2] button 'Run'\n  [3] link 'Help'\n  [4] button 'Keep'\n[5] paragraph 'Outside'\n"
        row = {'question_id': 'role-filtered', 'question_text': 'Among same-level buttons in Shelf, which comes after Run?',
               'prompt_messages': [], 'memory_context': [{'type': 'text', 'value': source}]}
        canonical = {'operation': 'successor', 'scope': {'name': 'Shelf', 'role': 'toolbar'},
                     'traversal': 'children', 'role': 'button',
                     'anchor': {'name': 'Run', 'role': 'button'}, 'relation': 'next_matching'}
        truth = {'cases': {'role-filtered': {'answer_kind': 'positive', 'accepted_answers': ['Keep'],
                 'navigation_intent': {'route': 'query', 'allowed_queries': [canonical]},
                 'evidence_alternatives': [[{'source_item_index': 0,
                     'raw_sha256': hashlib.sha256(source.encode()).hexdigest(), 'raw_range': [0, len(source)]}]]}}}
        async def complete(**request):
            handle = re.search(r'^SOURCE ([^:]+):', request['messages'][-1]['content'], re.MULTILINE)[1]
            query = {**canonical, 'scope': {'node_label': 'Shelf', 'node_role': 'toolbar'},
                     'anchor': {'node_label': 'Run', 'node_role': 'button'}}
            return {'choices': [{'message': {'content': json.dumps({'query': query, 'source_items': [handle]})},
                                 'finish_reason': 'stop'}]}
        with TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root/'rows.jsonl').write_text(json.dumps(row)+'\n')
            (root/'truth.json').write_text(json.dumps(truth))
            freeze(root/'capture', root/'rows.jsonl', root/'truth.json', 'controlled', None,
                   variants=[VARIANT], transport='owned-stdio')
            await capture(root/'capture', completion=complete)
            output = json.loads((root/'capture/outputs.json').read_text())[VARIANT]['role-filtered']
            self.assertEqual(output['navigation_execution']['query'], canonical)
            self.assertEqual(json.loads(output['response_raw'])['answer'], 'Keep')
            self.assertEqual(json.loads((root/'capture/report.json').read_text())['variants'][VARIANT]['completed_correct'], 1)

class RelationsGradingTests(unittest.TestCase):
    def test_adjacent_link_is_not_repaired_into_next_matching_button(self):
        from .navigation_workflow import execute
        from .reader_protocol import classify
        source = "[1] toolbar 'Shelf'\n  [2] button 'Run'\n  [3] link 'Help'\n  [4] button 'Keep'\n[5] paragraph 'Outside'\n"
        row = {'question_id': 'no-repair', 'question_text': 'Among buttons in Shelf, what follows Run?',
               'prompt_messages': [], 'memory_context': [{'type': 'text', 'value': source}]}
        query = {'operation': 'successor', 'scope': {'node_label': 'Shelf', 'node_role': 'toolbar'},
                 'traversal': 'children', 'role': 'button',
                 'anchor': {'node_label': 'Run', 'node_role': 'button'}, 'relation': 'immediate'}
        canonical = {**query, 'scope': {'name': 'Shelf', 'role': 'toolbar'},
                     'anchor': {'name': 'Run', 'role': 'button'}, 'relation': 'next_matching'}
        truth = {'answer_kind': 'positive', 'accepted_answers': ['Keep'],
                 'navigation_intent': {'route': 'query', 'allowed_queries': [canonical]},
                 'evidence_alternatives': [[{'source_item_index': 0,
                     'raw_sha256': hashlib.sha256(source.encode()).hexdigest(), 'raw_range': [0,len(source)]}]]}
        handle = re.search(r'^SOURCE ([^:]+):', protocol_messages(row, VARIANT)[-1]['content'], re.MULTILINE)[1]
        output = execute(row, {'finish_reason': 'stop', 'response_raw': json.dumps(
            {'query': query, 'source_items': [handle]})}, typed_labels=True)
        result = classify(row, truth, output, VARIANT)
        self.assertEqual(output['navigation_execution']['query']['relation'], 'immediate')
        self.assertEqual(json.loads(output['response_raw'])['answer'], 'UNKNOWN')
        self.assertFalse(result['intent_correct'])
        self.assertFalse(result['completed_correct'])

class RelationsPromptTests(unittest.TestCase):
    def test_public_prompt_distinguishes_child_nodes_role_sequences_and_adjacency(self):
        row = {'question_id': 'contract', 'question_text': 'Which button follows Run?',
               'prompt_messages': [], 'memory_context': []}
        instruction = protocol_messages(row, VARIANT)[0]['content']
        self.assertIn('children means immediate child nodes of the scope', instruction)
        self.assertIn('mean next_matching: the role defines the sequence even without the word skip', instruction)
        self.assertIn('"What node is immediately after X?" means immediate', instruction)
        self.assertIn('without markdown fences', instruction)
