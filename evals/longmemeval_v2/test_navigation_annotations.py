"""Annotation regressions through actual public workflow grading and source controls."""
import hashlib
import json
from pathlib import Path
import re
import unittest

from .navigation_workflow import execute
from .reader_protocol import classify, protocol_messages
from .source_navigation import navigate

VARIANT = 'source-query-relations-v3'
CORPUS = Path(__file__).resolve().parents[1]/'corpora/navigation-intent-v2'


class ReviewedNavigationAnnotationTests(unittest.TestCase):
    def test_unqualified_between_accepts_the_requested_any_item_query(self):
        old = Path(__file__).resolve().parent/'results/2026-11-28-navigation-labels-workflow/shared40'
        row = next(json.loads(line) for line in (old/'rows.jsonl').read_text().splitlines()
                   if json.loads(line)['question_id']=='adjacent-negative')
        truth = json.loads((CORPUS/'shared40-truth.json').read_text())['cases']['adjacent-negative']
        query = {'operation':'between','scope':{'node_label':'Review stages','node_role':'list'},
                 'traversal':'list_items','role':None,
                 'anchor':{'first':{'node_label':'Staging','node_role':'link'},
                           'last':{'node_label':'Review','node_role':'link'}},'relation':None}
        handles = re.findall(r'^SOURCE ([^:]+):',protocol_messages(row,VARIANT)[-1]['content'],re.MULTILINE)
        output = execute(row,{'finish_reason':'stop','response_raw':json.dumps({'query':query,'source_items':[handles[1]]})},typed_labels=True)
        result = classify(row,truth,output,VARIANT)
        self.assertTrue(result['proof_covered'])
        self.assertTrue(result['value_correct'])
        self.assertTrue(result['completed_correct'])

    def mixed_row_grade(self, *, role=None, source=None, answer='Confirm', anchor='Staging', traversal='list_items'):
        source = source or ("[1] list 'Review stages'\n  [2] listitem ''\n    [3] link 'Staging'\n"
                            "  [4] listitem ''\n    [5] button 'Confirm'\n  [6] listitem ''\n"
                            "    [7] link 'Review'\n[8] heading 'Outside'\n")
        row = {'question_id':'mixed-items','question_text':'Which item is between Staging and Review in Review stages?',
               'prompt_messages':[],'memory_context':[{'type':'text','value':source}]}
        truth = json.loads((CORPUS/'shared40-truth.json').read_text())['cases']['adjacent-negative']
        truth = {**truth,'accepted_answers':[answer],'answer_kind':'unknown' if answer=='UNKNOWN' else 'positive',
                 'evidence_alternatives':[[{'source_item_index':0,'raw_sha256':hashlib.sha256(source.encode()).hexdigest(),
                                            'raw_range':[0,len(source)]}]]}
        query = {'operation':'between','scope':{'node_label':'Review stages','node_role':'list'},
                 'traversal':traversal,'role':role,
                 'anchor':{'first':{'node_label':anchor,'node_role':'link'},
                           'last':{'node_label':'Review','node_role':'link'}},'relation':None}
        handle = re.search(r'^SOURCE ([^:]+):',protocol_messages(row,VARIANT)[-1]['content'],re.MULTILINE)[1]
        output = execute(row,{'finish_reason':'stop','response_raw':json.dumps({'query':query,'source_items':[handle]})},typed_labels=True)
        return classify(row,truth,output,VARIANT)

    def test_unqualified_item_includes_a_button_between_link_boundaries(self):
        result = self.mixed_row_grade()
        self.assertEqual(result['answer'],'Confirm')
        self.assertTrue(result['completed_correct'])

    def test_link_only_query_cannot_hide_a_non_link_item(self):
        result = self.mixed_row_grade(role='link')
        self.assertEqual(result['answer'],'None')
        self.assertFalse(result['value_correct'])
        self.assertFalse(result['completed_correct'])

    def test_missing_anchor_cannot_be_repaired_by_the_new_annotation(self):
        result = self.mixed_row_grade(anchor='Missing')
        self.assertEqual(result['answer'],'UNKNOWN')
        self.assertFalse(result['intent_correct'])
        self.assertFalse(result['completed_correct'])

    def test_wrong_traversal_cannot_pass_the_new_annotation(self):
        result = self.mixed_row_grade(traversal='children')
        self.assertFalse(result['intent_correct'])
        self.assertFalse(result['completed_correct'])

    def test_clipped_list_remains_unknown_with_broader_item_role(self):
        source = ("[1] list 'Review stages'\n  [2] listitem ''\n    [3] link 'Staging'\n"
                  "  [4] listitem ''\n    [5] button 'Confirm'\n  [6] listitem ''\n    [7] link 'Review'\n")
        result = self.mixed_row_grade(source=source,answer='UNKNOWN')
        self.assertEqual(result['answer'],'UNKNOWN')
        self.assertTrue(result['completed_correct'])

    def test_conflicting_occurrences_are_not_collapsed_to_one_answer(self):
        source = ("[1] list 'Review stages'\n  [2] listitem ''\n    [3] link 'Staging'\n"
                  "  [4] listitem ''\n    [5] button 'Confirm'\n  [6] listitem ''\n    [7] link 'Review'\n"
                  "[8] list 'Review stages'\n  [9] listitem ''\n    [10] link 'Staging'\n"
                  "  [11] listitem ''\n    [12] button 'Reject'\n  [13] listitem ''\n    [14] link 'Review'\n"
                  "[15] heading 'Outside'\n")
        result = self.mixed_row_grade(source=source,answer='UNKNOWN')
        self.assertEqual(result['answer'],'UNKNOWN')
        self.assertTrue(result['completed_correct'])
