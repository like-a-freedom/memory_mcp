"""Factorized relation choices through public source-bound execution."""
from .test_intent_bound_reader import registered_binding
import json
import unittest
from .test_intent_bound_reader import fixture
from .intent_bound_reader import execute
from .reader_protocol import project_sources
from .source_references import item_catalog


class FactorizedIntentTests(unittest.TestCase):
    def test_forbidden_skipping_does_not_jump_over_a_link_to_a_button(self):
        row, query, _, _ = fixture()
        row['memory_context'][0]['value'] = "[1] toolbar 'Tools'\n  [2] button 'Save'\n  [3] link 'Help'\n  [4] button 'Ship'\n[5] heading 'End'\n"
        handle, = item_catalog(project_sources(row['memory_context']), row['question_id'])
        query['operator'] = 'adjacent_button'
        output = execute(row, {'intent_output': {'finish_reason': 'stop', 'response_raw': json.dumps({
            'skipping': 'forbidden', 'operation': 'successor', 'target': 'button',
            'traversal': 'default_shallow_members'})}, 'finish_reason': 'stop',
            'response_raw': json.dumps({'binding': registered_binding(row, {k: v for k, v in query.items() if k != 'operator'})})})
        self.assertEqual(json.loads(output['response_raw'])['answer'], 'UNKNOWN')
        self.assertEqual(output['navigation_execution']['query']['relation'], 'immediate')

    def test_required_skipping_finds_the_button_after_an_intervening_link(self):
        row, query, _, _ = fixture()
        row['memory_context'][0]['value'] = "[1] toolbar 'Tools'\n  [2] button 'Save'\n  [3] link 'Help'\n  [4] button 'Ship'\n[5] heading 'End'\n"
        handle, = item_catalog(project_sources(row['memory_context']), row['question_id'])
        query['operator'] = 'next_button'
        output = execute(row, {'intent_output': {'finish_reason': 'stop', 'response_raw': json.dumps({
            'skipping': 'required', 'operation': 'successor', 'target': 'button',
            'traversal': 'default_shallow_members'})}, 'finish_reason': 'stop',
            'response_raw': json.dumps({'binding': registered_binding(row, {k: v for k, v in query.items() if k != 'operator'})})})
        self.assertEqual(json.loads(output['response_raw'])['answer'], 'Ship')
        self.assertEqual(output['navigation_execution']['query']['relation'], 'next_matching')

    def test_old_compound_operator_cannot_silently_select_a_new_operation(self):
        row, query, handle, _ = fixture()
        with self.assertRaises(ValueError):
            execute(row, {'intent_output': {'finish_reason': 'stop', 'response_raw':
                '{"operator":"immediate_following_control","traversal":"default_shallow_members"}'},
                'finish_reason': 'stop', 'response_raw': json.dumps({'binding': registered_binding(row, {k: v for k, v in query.items() if k != 'operator'})})})

    def test_control_target_includes_a_link_without_inheriting_the_button_anchor_role(self):
        row, query, handle, _ = fixture()
        output = execute(row, {'intent_output': {'finish_reason': 'stop', 'response_raw': json.dumps({
            'operation': 'successor', 'target': 'control', 'skipping': 'forbidden',
            'traversal': 'default_shallow_members'})}, 'finish_reason': 'stop',
            'response_raw': json.dumps({'binding': registered_binding(row, {k: v for k, v in query.items() if k != 'operator'})})})
        self.assertEqual(json.loads(output['response_raw'])['answer'], 'Help')
        self.assertEqual(output['navigation_execution']['query']['role'], 'interactive')
