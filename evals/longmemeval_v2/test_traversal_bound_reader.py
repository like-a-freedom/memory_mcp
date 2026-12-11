"""Requested traversal is fixed before source binding, through public execution."""
from .test_intent_bound_reader import registered_binding
import json
import unittest
from .intent_bound_reader import execute
from .reader_protocol import classify,project_sources
from .source_references import item_catalog
from .test_intent_bound_reader import fixture

class TraversalBoundReaderTests(unittest.TestCase):
    def test_semantic_members_are_executed_without_binder_traversal(self):
        row,query,handle,truth=fixture()
        output=execute(row,{'intent_output':{'finish_reason':'stop','response_raw':'{"skipping":"forbidden","operation":"successor","target":"control","traversal":"default_shallow_members"}'},'finish_reason':'stop','response_raw':json.dumps({'binding':registered_binding(row, {k:v for k,v in query.items() if k != 'operator'})})})
        grade=classify(row,truth,output,'source-query-intent-v21',generation_profile='intent-first')
        self.assertTrue(grade['completed_correct'])

    def test_members_of_list_with_direct_actions_use_direct_order(self):
        row,_,_,_=fixture()
        row['memory_context'][0]['value']="[1] list 'Harbour'\n  [2] link 'East'\n  [3] link 'West'\n[4] heading 'End'\n"
        handle,=item_catalog(project_sources(row['memory_context']),row['question_id'])
        request={'binding':registered_binding(row, {'scope':{'node_label':'Harbour','node_role':'list'},
                         'anchor':{'node_label':'East','node_role':'link'}})}
        output=execute(row,{'intent_output':{'finish_reason':'stop','response_raw':
            '{"skipping":"forbidden","operation":"successor","target":"node","traversal":"default_shallow_members"}'},
            'finish_reason':'stop','response_raw':json.dumps(request)})
        self.assertEqual(json.loads(output['response_raw'])['answer'],'West')
        self.assertEqual(output['navigation_execution']['query']['traversal'],'children')

    def test_members_do_not_skip_an_opaque_wrapper_in_a_direct_list(self):
        row,_,_,_=fixture()
        row['memory_context'][0]['value']="[1] list 'Harbour'\n  [2] link 'East'\n  [3] group 'Opaque'\n    [4] link 'Hidden'\n  [5] link 'West'\n[6] heading 'End'\n"
        handle,=item_catalog(project_sources(row['memory_context']),row['question_id'])
        request={'binding':registered_binding(row, {'scope':{'node_label':'Harbour','node_role':'list'},
                         'anchor':{'node_label':'East','node_role':'link'}})}
        output=execute(row,{'intent_output':{'finish_reason':'stop','response_raw':
            '{"skipping":"forbidden","operation":"successor","target":"node","traversal":"default_shallow_members"}'},
            'finish_reason':'stop','response_raw':json.dumps(request)})
        self.assertEqual(json.loads(output['response_raw'])['answer'],'Opaque')

    def test_mixed_direct_and_wrapped_occurrences_cannot_select_a_convenient_layout(self):
        row,_,_,_=fixture()
        row['memory_context']=[{'type':'text','value':"[1] list 'Harbour'\n  [2] link 'East'\n  [3] link 'West'\n[4] heading 'End'\n"},
            {'type':'text','value':"[1] list 'Harbour'\n  [2] listitem ''\n    [3] link 'East'\n  [4] listitem ''\n    [5] link 'West'\n[6] heading 'End'\n"}]
        handles=list(item_catalog(project_sources(row['memory_context']),row['question_id']))
        request={'binding':registered_binding(row, {'scope':{'node_label':'Harbour','node_role':'list'},
                         'anchor':{'node_label':'East','node_role':'link'}})}
        output=execute(row,{'intent_output':{'finish_reason':'stop','response_raw':
            '{"skipping":"forbidden","operation":"successor","target":"node","traversal":"default_shallow_members"}'},
            'finish_reason':'stop','response_raw':json.dumps(request)})
        self.assertEqual(json.loads(output['response_raw'])['answer'],'UNKNOWN')
        self.assertEqual(output['navigation_execution']['result']['source_item_indices'],[0,1])

    def test_malformed_member_cannot_disappear_from_a_direct_list_order(self):
        row,_,_,_=fixture()
        row['memory_context'][0]['value']="[1] list 'Harbour'\n  [2] link 'East'\n  [3] listitem 'Broken\n  [4] link 'West'\n[5] heading 'End'\n"
        handle,=item_catalog(project_sources(row['memory_context']),row['question_id'])
        request={'binding':registered_binding(row, {'scope':{'node_label':'Harbour','node_role':'list'},
                         'anchor':{'node_label':'East','node_role':'link'}})}
        output=execute(row,{'intent_output':{'finish_reason':'stop','response_raw':
            '{"skipping":"forbidden","operation":"successor","target":"node","traversal":"default_shallow_members"}'},
            'finish_reason':'stop','response_raw':json.dumps(request)})
        self.assertEqual(json.loads(output['response_raw'])['answer'],'UNKNOWN')

    def test_literal_children_cannot_pass_a_registered_semantic_membership_request(self):
        row,query,handle,truth=fixture()
        truth['semantic_selections']=[{'operator':'adjacent_control','traversal':'members'}]
        output=execute(row,{'intent_output':{'finish_reason':'stop','response_raw':
            '{"skipping":"forbidden","operation":"successor","target":"control","traversal":"literal_direct_children"}'},
            'finish_reason':'stop','response_raw':json.dumps({'binding':registered_binding(row, {k:v for k,v in query.items() if k != 'operator'})})})
        grade=classify(row,truth,output,'source-query-intent-v21',generation_profile='intent-first')
        self.assertTrue(grade['value_correct'])
        self.assertTrue(grade['intent_correct'])
        self.assertFalse(grade['completed_correct'])

    def test_registered_semantic_membership_passes_with_correct_raw_selection(self):
        row,query,handle,truth=fixture()
        truth['semantic_selections']=[{'operator':'adjacent_control','traversal':'members'}]
        output=execute(row,{'intent_output':{'finish_reason':'stop','response_raw':
            '{"skipping":"forbidden","operation":"successor","target":"control","traversal":"default_shallow_members"}'},
            'finish_reason':'stop','response_raw':json.dumps({'binding':registered_binding(row, {k:v for k,v in query.items() if k != 'operator'})})})
        grade=classify(row,truth,output,'source-query-intent-v21',generation_profile='intent-first')
        self.assertTrue(grade['semantic_selection_correct'])
        self.assertTrue(grade['completed_correct'])

    def test_incomplete_registered_semantics_are_rejected_before_grading(self):
        row,_,_,truth=fixture()
        truth['semantic_selections']=[{'operator':'adjacent_control'}]
        with self.assertRaisesRegex(ValueError,'registered semantic selection'):
            classify(row,truth,{},'source-query-intent-v21',generation_profile='intent-first')

    def test_binder_cannot_supply_its_own_traversal(self):
        row,query,handle,_=fixture()
        query['traversal']='descendants'
        with self.assertRaisesRegex(ValueError,'selected operator'):
            execute(row,{'intent_output':{'finish_reason':'stop','response_raw':'{"skipping":"forbidden","operation":"successor","target":"control","traversal":"default_shallow_members"}'},'finish_reason':'stop','response_raw':json.dumps({'binding':registered_binding(row, {k:v for k,v in query.items() if k != 'operator'})})})

    def test_recursive_count_keeps_nested_controls(self):
        self.check_count('descendants','3')

    def test_member_count_excludes_nested_controls(self):
        self.check_count('members','2')

    def test_literal_children_do_not_silently_flatten_list_rows(self):
        self.check_list('children','UNKNOWN')

    def test_list_members_follow_row_order(self):
        self.check_list('members','Lantern')

    def test_wrong_selected_traversal_with_same_value_stays_strictly_wrong(self):
        row,query,handle,truth=fixture()
        query['operator']='count_buttons'
        query['anchor']=None
        truth['accepted_answers']=['1']
        truth['navigation_intent']['allowed_queries']=[{'operation':'count','scope':{'name':'Tools','role':'toolbar'},'traversal':'children','role':'button','anchor':None,'relation':None}]
        output=execute(row,{'intent_output':{'finish_reason':'stop','response_raw':'{"skipping":"not_applicable","operation":"count","target":"button","traversal":"explicit_recursive_depth_first"}'},'finish_reason':'stop','response_raw':json.dumps({'binding':registered_binding(row, {k:v for k,v in query.items() if k != 'operator'})})})
        grade=classify(row,truth,output,'source-query-intent-v21',generation_profile='intent-first')
        self.assertTrue(grade['value_correct'])
        self.assertFalse(grade['intent_correct'])
        self.assertFalse(grade['completed_correct'])

    def check_count(self,traversal,answer):
        row,_,_,_=fixture()
        row['memory_context'][0]['value']="[1] toolbar 'Studio'\n  [2] button 'Blue'\n  [3] group 'Nested'\n    [4] button 'Green'\n  [5] button 'Red'\n[6] heading 'End'\n"
        handle,=item_catalog(project_sources(row['memory_context']),row['question_id'])
        raw=json.dumps({'binding':registered_binding(row, {'scope':{'node_label':'Studio','node_role':'toolbar'},'anchor':None})})
        output=execute(row,{'intent_output':{'finish_reason':'stop','response_raw':''+json.dumps({'skipping':'not_applicable','operation':'count','target':'button','traversal':{'members':'default_shallow_members','children':'literal_direct_children','descendants':'explicit_recursive_depth_first'}[traversal]})},'finish_reason':'stop','response_raw':raw})
        self.assertEqual(json.loads(output['response_raw'])['answer'],answer)

    def check_list(self,traversal,answer):
        row,_,_,_=fixture()
        row['memory_context'][0]['value']="[1] list 'Waterfront'\n  [2] listitem ''\n    [3] link 'North'\n  [4] listitem ''\n    [5] link 'Lantern'\n  [6] listitem ''\n    [7] link 'South'\n[8] heading 'End'\n"
        handle,=item_catalog(project_sources(row['memory_context']),row['question_id'])
        raw=json.dumps({'binding':registered_binding(row, {'scope':{'node_label':'Waterfront','node_role':'list'},'anchor':{'first':{'node_label':'North','node_role':'link'},'last':{'node_label':'South','node_role':'link'}}})})
        output=execute(row,{'intent_output':{'finish_reason':'stop','response_raw':''+json.dumps({'skipping':'not_applicable','operation':'between','target':'node','traversal':{'members':'default_shallow_members','children':'literal_direct_children','descendants':'explicit_recursive_depth_first'}[traversal]})},'finish_reason':'stop','response_raw':raw})
        self.assertEqual(json.loads(output['response_raw'])['answer'],answer)

class FrozenTraversalRegressionIntegrationTests(unittest.TestCase):
    """Exercise unchanged historical task inputs, not a fabricated model success."""
    def test_clipped_list_preserves_unknown_with_correct_member_query(self):
        self.check_frozen_case('clipped-terminal-unknown')

    def test_direct_button_count_preserves_children_semantics(self):
        self.check_frozen_case('range-count')

    def test_between_list_members_preserves_wrapped_row_order(self):
        self.check_frozen_case('middle-positive')

    def check_frozen_case(self,key):
        from pathlib import Path
        root=Path(__file__).parent/'results/2026-11-28-intent-first-source-pilot/shared'
        rows={row['question_id']:row for row in map(json.loads,(root/'rows.jsonl').read_text().splitlines())}
        truth=json.loads((root/'truth.json').read_text())['cases'][key]
        previous=json.loads((root/'outputs.json').read_text())['source-query-intent-v5'][key]
        request=json.loads(previous['model_response_raw'])
        request['query'].pop('traversal')
        request['query'].pop('operator')
        request['binding'] = registered_binding(rows[key], request.pop('query'))
        request.pop('source_items')
        output=execute(rows[key],{'intent_output':{'finish_reason':'stop','response_raw':''+json.dumps({'adjacent_node':{'skipping':'forbidden','operation':'successor','target':'node','traversal':'default_shallow_members'},'between_nodes':{'skipping':'not_applicable','operation':'between','target':'node','traversal':'default_shallow_members'},'count_buttons':{'skipping':'not_applicable','operation':'count','target':'button','traversal':'default_shallow_members'}}[previous['intent_execution']['operator']])},'finish_reason':'stop','response_raw':json.dumps(request)})
        grade=classify(rows[key],truth,output,'source-query-intent-v21',generation_profile='intent-first')
        self.assertTrue(grade['completed_correct'])
        self.assertTrue(grade['source_bound'])
        self.assertTrue(grade['proof_covered'])

class BoundedSelectionTests(unittest.TestCase):
    def test_plain_semantic_selection_executes_without_reasoning_generation(self):
        row,query,handle,_=fixture()
        output=execute(row,{'intent_output':{'finish_reason':'stop','response_raw':'{"skipping":"forbidden","operation":"successor","target":"control","traversal":"default_shallow_members"}'},'finish_reason':'stop','response_raw':json.dumps({'binding':registered_binding(row, {k:v for k,v in query.items() if k != 'operator'})})})
        self.assertEqual(json.loads(output['response_raw'])['answer'],'Help')

    def test_reasoning_text_cannot_be_repaired_into_a_plain_selection(self):
        row,query,handle,_=fixture()
        with self.assertRaises(ValueError):
            execute(row,{'intent_output':{'finish_reason':'stop','response_raw':'Reasoning.</think>{"skipping":"forbidden","operation":"successor","target":"control","traversal":"default_shallow_members"}'},'finish_reason':'stop','response_raw':json.dumps({'binding':registered_binding(row, {k:v for k,v in query.items() if k != 'operator'})})})
