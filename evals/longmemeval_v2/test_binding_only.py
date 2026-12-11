"""Source binding cannot choose or repair the question-selected operation."""
from .test_intent_bound_reader import registered_binding
import json
import unittest
from .intent_bound_reader import execute
from .test_intent_bound_reader import fixture

class BindingOnlyTests(unittest.TestCase):
    def test_source_binding_uses_the_recorded_operation_without_repeating_it(self):
        row, query, handle, _ = fixture()
        result = execute(row, {'intent_output': {'finish_reason': 'stop', 'response_raw': json.dumps({
            'operation': 'successor', 'target': 'control', 'skipping': 'forbidden',
            'traversal': 'default_shallow_members'})}, 'finish_reason': 'stop',
            'response_raw': json.dumps({'binding': registered_binding(row, {'scope': query['scope'], 'anchor': query['anchor']})})})
        self.assertEqual(json.loads(result['response_raw'])['answer'], 'Help')
        self.assertEqual(result['navigation_execution']['query']['relation'], 'immediate')

    def test_local_action_region_is_available_without_closing_the_clipped_parent(self):
        from .intent_bound_reader import binding_messages
        row, _, _, _ = fixture()
        row['memory_context'][0]['value'] = "[1] main ''\n  [2] button 'Review'\n  [3] button 'Submit'\n  StaticText 'Details'\n  [4] table ''\n"
        row['question_text'] = 'Count the top action bar.'
        prompt = binding_messages(row, {'finish_reason': 'stop', 'response_raw': json.dumps({
            'operation': 'count', 'target': 'control', 'skipping': 'not_applicable',
            'traversal': 'default_shallow_members'})})
        inventory = json.loads(prompt[1]['content'].split('OBSERVED REGIONS:\n')[1])
        leading, = [choice for choice in inventory if choice['kind'] == 'leading_action_run']
        self.assertEqual(leading['scope'], {
            'node_label':'','node_role':'main','contains':{'node_label':'Submit','node_role':'button'},
            'bounds':{'first':{'node_label':'Review','node_role':'button'},
                      'last':{'node_label':'Submit','node_role':'button'}},'extent':'leading_action_run'})
        self.assertFalse(leading['observations'][0]['parent_closed'])

    def test_executor_retains_both_matching_sources_without_model_citations(self):
        row, query, _, _ = fixture()
        row['memory_context'] = [row['memory_context'][0], {**row['memory_context'][0]}]
        result = execute(row, {'intent_output': {'finish_reason': 'stop', 'response_raw': json.dumps({
            'operation': 'successor', 'target': 'control', 'skipping': 'forbidden',
            'traversal': 'default_shallow_members'})}, 'finish_reason': 'stop',
            'response_raw': json.dumps({'binding': registered_binding(row, {'scope': query['scope'], 'anchor': query['anchor']})})})
        self.assertEqual(json.loads(result['response_raw'])['answer'], 'Help')
        self.assertEqual(result['navigation_execution']['result']['source_item_indices'], [0, 1])
        self.assertEqual(len(json.loads(result['response_raw'])['sources']), 2)

    def test_conflicting_repeated_sources_stay_unknown_and_both_are_retained(self):
        row, query, _, _ = fixture()
        row['memory_context'] = [row['memory_context'][0], {
            'type': 'text', 'value': "[1] toolbar 'Tools'\n  [2] button 'Save'\n  [3] link 'Different'\n[4] heading 'End'\n"}]
        result = execute(row, {'intent_output': {'finish_reason': 'stop', 'response_raw': json.dumps({
            'operation': 'successor', 'target': 'control', 'skipping': 'forbidden',
            'traversal': 'default_shallow_members'})}, 'finish_reason': 'stop',
            'response_raw': json.dumps({'binding': registered_binding(row, {'scope': query['scope'], 'anchor': query['anchor']})})})
        self.assertEqual(json.loads(result['response_raw'])['answer'], 'UNKNOWN')
        self.assertEqual(len(json.loads(result['response_raw'])['sources']), 2)

    def test_a_clipped_action_run_has_no_invented_closing_boundary(self):
        from .intent_bound_reader import binding_messages
        row, _, _, _ = fixture()
        row['memory_context'][0]['value'] = "[1] main ''\n  [2] button 'Review'\n  [3] button 'Submit'\n"
        prompt = binding_messages(row, {'finish_reason': 'stop', 'response_raw': json.dumps({
            'operation': 'count', 'target': 'control', 'skipping': 'not_applicable',
            'traversal': 'default_shallow_members'})})
        inventory = json.loads(prompt[1]['content'].split('OBSERVED REGIONS:\n')[1])
        self.assertEqual([c for c in inventory if c['kind'] == 'leading_action_run'], [])
        self.assertFalse(inventory[0]['observations'][0]['parent_closed'])

    def test_unread_irrelevant_items_do_not_consume_the_evidence_budget(self):
        row, query, _, _ = fixture()
        row['memory_context'].append({'type': 'text', 'value': 'Unrelated prose. ' * 600})
        result = execute(row, {'intent_output': {'finish_reason': 'stop', 'response_raw': json.dumps({
            'operation': 'successor', 'target': 'control', 'skipping': 'forbidden',
            'traversal': 'default_shallow_members'})}, 'finish_reason': 'stop',
            'response_raw': json.dumps({'binding': registered_binding(row, {'scope': query['scope'], 'anchor': query['anchor']})})})
        self.assertEqual(json.loads(result['response_raw'])['answer'], 'Help')
        self.assertEqual(len(json.loads(result['response_raw'])['sources']), 1)

    def test_a_clipped_repeat_without_the_discriminator_remains_evidence(self):
        row, _, _, _ = fixture()
        row['memory_context'] = [
            {'type':'text','value':"[1] main ''\n  [2] button 'Review'\n  [3] button 'Submit'\n  StaticText 'Details'\n"},
            {'type':'text','value':"[1] main ''\n  [2] button 'Review'\n"}]
        node = lambda label: {'node_label': label, 'node_role': 'button'}
        result = execute(row, {'intent_output': {'finish_reason': 'stop', 'response_raw': json.dumps({
            'operation': 'count', 'target': 'control', 'skipping': 'not_applicable',
            'traversal': 'default_shallow_members'})}, 'finish_reason': 'stop', 'response_raw': json.dumps({
                'binding': registered_binding(row, {'scope': {'node_label':'','node_role':'main','contains':node('Submit'),
                    'bounds': {'first':node('Review'),'last':node('Submit')},'extent':'leading_action_run'}, 'anchor':None})})})
        self.assertEqual(json.loads(result['response_raw'])['answer'], 'UNKNOWN')
        self.assertEqual(len(json.loads(result['response_raw'])['sources']), 2)

    def test_a_virtualized_repeat_cannot_disprove_the_discriminator(self):
        row, _, _, _ = fixture()
        row['memory_context'] = [
            {'type':'text','value':"[1] list ''\n  [2] listitem ''\n    [3] link 'Review'\n  [4] listitem ''\n    [5] link 'Submit'\n[6] heading 'End'\n"},
            {'type':'text','value':"[1] list '', virtualized=true\n  [2] listitem ''\n    [3] link 'Review'\n[4] heading 'End'\n"}]
        result = execute(row, {'intent_output': {'finish_reason': 'stop', 'response_raw': json.dumps({
            'operation': 'enumerate', 'target': 'control', 'skipping': 'not_applicable',
            'traversal': 'default_shallow_members'})}, 'finish_reason': 'stop', 'response_raw': json.dumps({
                'binding': registered_binding(row, {'scope': {'node_label':'','node_role':'list',
                    'contains':{'node_label':'Submit','node_role':'link'}, 'bounds':None}, 'anchor':None})})})
        self.assertEqual(json.loads(result['response_raw'])['answer'], 'UNKNOWN')
        self.assertEqual(len(json.loads(result['response_raw'])['sources']), 2)

    def test_right_value_from_the_wrong_reference_does_not_pass(self):
        from .intent_bound_reader import classify
        from .reader_protocol import project_sources
        row, query, _, truth = fixture()
        row['memory_context'][0]['value'] = "[1] toolbar 'Tools'\n  [2] button 'Save'\n  [3] link 'Help'\n  [4] button 'Other'\n  [5] link 'Help'\n[6] heading 'End'\n"
        query['anchor'] = {'node_label': 'Other', 'node_role': 'button'}
        result = execute(row, {'intent_output': {'finish_reason':'stop', 'response_raw':json.dumps({
            'operation':'successor','target':'control','skipping':'forbidden',
            'traversal':'default_shallow_members'})}, 'finish_reason':'stop', 'response_raw':json.dumps({
                'binding': registered_binding(row, {'scope':query['scope'],'anchor':query['anchor']})})})
        # New source bytes need independent evidence identity, while intended reference stays Save.
        from .source_references import item_catalog
        source, = item_catalog(project_sources(row['memory_context']), row['question_id']).values()
        truth['evidence_alternatives'] = [[{'source_item_index':0,'raw_sha256':source['raw_sha256'],
            'raw_range':[0,len(row['memory_context'][0]['value'])]}]]
        grade = classify(row, truth, result, project_sources(row['memory_context']))
        self.assertTrue(grade['value_correct'])
        self.assertTrue(grade['source_bound'])
        self.assertFalse(grade['intent_correct'])
        self.assertFalse(grade['completed_correct'])

    def test_disjoint_anonymous_partial_observation_is_not_associated_by_role_alone(self):
        row, _, _, _ = fixture()
        row['memory_context'] = [
            {'type':'text','value':"[1] list ''\n  [2] listitem ''\n    [3] link 'Review'\n  [4] listitem ''\n    [5] link 'Submit'\n[6] heading 'End'\n"},
            {'type':'text','value':"[1] list ''\n  [2] listitem ''\n    [3] link 'Other page'\n"}]
        result = execute(row, {'intent_output': {'finish_reason':'stop','response_raw':json.dumps({
            'operation':'enumerate','target':'control','skipping':'not_applicable',
            'traversal':'default_shallow_members'})}, 'finish_reason':'stop','response_raw':json.dumps({
                'binding':registered_binding(row, {'scope':{'node_label':'','node_role':'list','contains':{
                    'node_label':'Submit','node_role':'link'},'bounds':None},'anchor':None})})})
        self.assertEqual(json.loads(result['response_raw'])['answer'], 'Review; Submit')
        self.assertEqual(result['navigation_execution']['result']['source_item_indices'], [0])

    def test_disjoint_wrapped_list_cannot_change_direct_list_traversal(self):
        row, _, _, _ = fixture()
        row['memory_context'] = [
            {'type':'text','value':"[1] list ''\n  [2] link 'Review'\n  [3] link 'Submit'\n[4] heading 'End'\n"},
            {'type':'text','value':"[1] list ''\n  [2] listitem ''\n    [3] link 'Unrelated'\n[4] heading 'End'\n"}]
        result = execute(row, {'intent_output': {'finish_reason':'stop','response_raw':json.dumps({
            'operation':'enumerate','target':'control','skipping':'not_applicable',
            'traversal':'default_shallow_members'})}, 'finish_reason':'stop','response_raw':json.dumps({
                'binding':registered_binding(row, {'scope':{'node_label':'','node_role':'list','contains':{
                    'node_label':'Submit','node_role':'link'},'bounds':None},'anchor':None})})})
        self.assertEqual(json.loads(result['response_raw'])['answer'], 'Review; Submit')
        self.assertEqual(result['navigation_execution']['query']['traversal'], 'children')
        self.assertEqual(result['navigation_execution']['result']['source_item_indices'], [0])

    def test_binding_region_metadata_fits_wire_budget_without_losing_observations(self):
        from .intent_bound_reader import binding_messages
        row={'question_id':'wire-budget','question_text':'Count buttons in Tools.',
            'memory_context':[{'type':'text','value':"[1] toolbar 'Tools'\n  [2] button 'Review'\n[3] heading 'Outside'\n"}]}
        intent={'finish_reason':'stop','response_raw':json.dumps({'operation':'count','target':'button',
            'skipping':'not_applicable','traversal':'default_shallow_members'})}
        content=binding_messages(row,intent)[1]['content']
        inventory=content.split('OBSERVED REGIONS:\n',1)[1]
        self.assertEqual(json.loads(inventory),[{'kind':'container',
            'scope':{'node_label':'Tools','node_role':'toolbar'},
            'observations':[{'source_item_index':0,'parent_line':1,'parent_closed':True,'ancestor_path':[]}],
            'region_id':'container:0'}])
        self.assertLessEqual(len(inventory.encode()),200)
