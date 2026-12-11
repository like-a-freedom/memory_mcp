"""Observed region choices preserve scope meaning and all matching evidence."""
import json
import unittest
from .intent_bound_reader import execute

class RegionBindingTests(unittest.TestCase):
    def row(self):
        return {'question_id':'region-control','prompt_messages':[],'question_text':'Count the top action bar.',
            'memory_context':[{'type':'text','value':"[1] main ''\n  [2] button 'Review'\n  [3] button 'Submit'\n  StaticText 'Details'\n  [4] table ''\n"}]}

    def test_selected_leading_region_closes_without_closing_the_parent(self):
        from .source_navigation import binding_regions
        row=self.row();choices=binding_regions(row['memory_context'])
        selected=next(c for c in choices if c['kind']=='leading_action_run')
        output=execute(row,{'intent_output':{'finish_reason':'stop','response_raw':json.dumps({
            'operation':'count','target':'control','skipping':'not_applicable','traversal':'default_shallow_members'})},
            'finish_reason':'stop','response_raw':json.dumps({'binding':{'region_id':selected['region_id'],'anchor':None}})})
        self.assertEqual(json.loads(output['response_raw'])['answer'],'2')
        self.assertEqual(output['navigation_execution']['query']['scope']['extent'],'leading_action_run')

    def test_whole_region_does_not_silently_become_a_leading_run(self):
        from .source_navigation import binding_regions
        row=self.row();selected=next(c for c in binding_regions(row['memory_context']) if c['kind']=='container')
        output=execute(row,{'intent_output':{'finish_reason':'stop','response_raw':json.dumps({
            'operation':'count','target':'control','skipping':'not_applicable','traversal':'default_shallow_members'})},
            'finish_reason':'stop','response_raw':json.dumps({'binding':{'region_id':selected['region_id'],'anchor':None}})})
        self.assertEqual(json.loads(output['response_raw'])['answer'],'UNKNOWN')

    def test_an_unregistered_region_handle_cannot_bind_a_source(self):
        row=self.row()
        with self.assertRaises(ValueError):
            execute(row,{'intent_output':{'finish_reason':'stop','response_raw':json.dumps({
                'operation':'count','target':'control','skipping':'not_applicable','traversal':'default_shallow_members'})},
                'finish_reason':'stop','response_raw':json.dumps({'binding':{'region_id':'foreign','anchor':None}})})

    def test_a_reconstructed_scope_cannot_bypass_the_region_contract(self):
        row=self.row()
        with self.assertRaises(ValueError):
            execute(row,{'intent_output':{'finish_reason':'stop','response_raw':json.dumps({
                'operation':'count','target':'control','skipping':'not_applicable','traversal':'default_shallow_members'})},
                'finish_reason':'stop','response_raw':json.dumps({'binding':{'scope':{'node_label':'','node_role':'main',
                    'contains':{'node_label':'Submit','node_role':'button'},'bounds':None},'anchor':None}})})

    def test_one_region_handle_keeps_both_repeated_sources(self):
        from .source_navigation import binding_regions
        row=self.row();row['memory_context'].append(dict(row['memory_context'][0]))
        selected=next(c for c in binding_regions(row['memory_context']) if c['kind']=='leading_action_run')
        output=execute(row,{'intent_output':{'finish_reason':'stop','response_raw':json.dumps({
            'operation':'count','target':'control','skipping':'not_applicable','traversal':'default_shallow_members'})},
            'finish_reason':'stop','response_raw':json.dumps({'binding':{'region_id':selected['region_id'],'anchor':None}})})
        self.assertEqual(output['navigation_execution']['result']['source_item_indices'],[0,1])
        self.assertEqual(len(json.loads(output['response_raw'])['sources']),2)

    def test_menu_containers_are_bindable_without_a_container_role_allowlist(self):
        from .source_navigation import binding_regions
        row=self.row();row['memory_context']=[{'type':'text','value':"[1] menu 'Actions'\n  [2] menuitem 'Review'\n  [3] menuitem 'Submit'\n[4] heading 'End'\n"}]
        selected=next(c for c in binding_regions(row['memory_context']) if c['kind']=='container')
        output=execute(row,{'intent_output':{'finish_reason':'stop','response_raw':json.dumps({
            'operation':'enumerate','target':'control','skipping':'not_applicable','traversal':'default_shallow_members'})},
            'finish_reason':'stop','response_raw':json.dumps({'binding':{'region_id':selected['region_id'],'anchor':None}})})
        self.assertEqual(json.loads(output['response_raw'])['answer'],'Review; Submit')

    def test_observed_closed_empty_toolbar_has_known_zero_members(self):
        from .source_navigation import binding_regions
        row=self.row();row['memory_context']=[{'type':'text','value':"[1] toolbar 'Empty'\n[2] heading 'Outside'\n"}]
        selected,=binding_regions(row['memory_context'])
        output=execute(row,{'intent_output':{'finish_reason':'stop','response_raw':json.dumps({
            'operation':'count','target':'control','skipping':'not_applicable','traversal':'default_shallow_members'})},
            'finish_reason':'stop','response_raw':json.dumps({'binding':{'region_id':selected['region_id'],'anchor':None}})})
        self.assertEqual(json.loads(output['response_raw'])['answer'],'0')

    def test_observed_clipped_empty_toolbar_does_not_prove_zero_members(self):
        from .source_navigation import binding_regions
        row=self.row();row['memory_context']=[{'type':'text','value':"[1] toolbar 'Empty'\n"}]
        selected,=binding_regions(row['memory_context'])
        output=execute(row,{'intent_output':{'finish_reason':'stop','response_raw':json.dumps({
            'operation':'count','target':'control','skipping':'not_applicable','traversal':'default_shallow_members'})},
            'finish_reason':'stop','response_raw':json.dumps({'binding':{'region_id':selected['region_id'],'anchor':None}})})
        self.assertEqual(json.loads(output['response_raw'])['answer'],'UNKNOWN')

    def test_named_container_is_not_offered_as_a_shorter_action_run(self):
        from .source_navigation import binding_regions
        row=self.row();row['memory_context']=[{'type':'text','value':"[1] toolbar 'Tools'\n  [2] button 'Review'\n  StaticText 'Details'\n  [3] button 'Submit'\n[4] heading 'End'\n"}]
        choices=[c for c in binding_regions(row['memory_context']) if c['scope']['node_label']=='Tools']
        self.assertEqual([c['kind'] for c in choices],['container'])

    def test_literal_quotes_inside_a_label_are_not_stripped(self):
        from .source_navigation import binding_regions
        row=self.row();row['question_text']="Which control follows the literal quoted label?"
        row['memory_context']=[{'type':'text','value':"[1] toolbar 'Tools'\n  [2] button 'Review'\n  [3] button ''Review''\n  [4] button 'Submit'\n[5] heading 'End'\n"}]
        selected=next(c for c in binding_regions(row['memory_context']) if c['kind']=='container')
        output=execute(row,{'intent_output':{'finish_reason':'stop','response_raw':json.dumps({
            'operation':'successor','target':'control','skipping':'forbidden','traversal':'default_shallow_members'})},
            'finish_reason':'stop','response_raw':json.dumps({'binding':{'region_id':selected['region_id'],
                'anchor':{'node_label':"'Review'",'node_role':'button'}}})})
        self.assertEqual(json.loads(output['response_raw'])['answer'],'Submit')

    def test_region_choice_tokens_have_a_bounded_short_wire_representation(self):
        from .source_navigation import binding_regions
        row=self.row()
        selected=next(c for c in binding_regions(row['memory_context']) if c['kind']=='leading_action_run')
        self.assertLessEqual(len(selected['region_id']),32)

    def test_region_ids_keep_their_meaning_when_source_order_changes(self):
        from .source_navigation import binding_regions
        row=self.row();other={'type':'text','value':"[1] toolbar 'Other'\n  [2] button 'Act'\n[3] heading 'End'\n"}
        first=binding_regions([*row['memory_context'],other])
        second=binding_regions([other,*row['memory_context']])
        self.assertEqual({c['region_id']:c['scope'] for c in first},{c['region_id']:c['scope'] for c in second})

    def test_a_local_handle_cannot_reuse_a_receipt_after_source_bytes_change(self):
        from .source_navigation import binding_regions
        from .intent_bound_reader import classify
        from .reader_protocol import project_sources
        row=self.row();selected=next(c for c in binding_regions(row['memory_context']) if c['kind']=='leading_action_run')
        output=execute(row,{'intent_output':{'finish_reason':'stop','response_raw':json.dumps({
            'operation':'count','target':'control','skipping':'not_applicable','traversal':'default_shallow_members'})},
            'finish_reason':'stop','response_raw':json.dumps({'binding':{'region_id':selected['region_id'],'anchor':None}})})
        truth={'answer_kind':'positive','accepted_answers':['2'],'navigation_intent':{
            'route':'query','allowed_queries':[output['navigation_execution']['query']]}}
        row['memory_context'][0]['value']=row['memory_context'][0]['value'].replace('Review','Changed')
        from .source_references import item_catalog
        sources=project_sources(row['memory_context'])
        source,=item_catalog(sources,row['question_id']).values()
        truth['evidence_alternatives']=[[{'source_item_index':0,'raw_sha256':source['raw_sha256'],
            'raw_range':[0,len(row['memory_context'][0]['value'])]}]]
        grade=classify(row,truth,output,sources)
        self.assertFalse(grade['intent_binding_verified'])
        self.assertFalse(grade['completed_correct'])

    def test_nested_region_exposes_source_ancestor_path_without_changing_scope(self):
        from .source_navigation import binding_regions
        row=self.row();row['memory_context']=[{'type':'text','value':"[1] main 'Registry'\n  [2] list 'Harbor'\n    [3] listitem ''\n      [4] link 'Beacon'\n[5] heading 'Outside'\n"}]
        choices=binding_regions(row['memory_context'])
        nested=next(c for c in choices if c['scope']['node_role']=='listitem')
        self.assertEqual(nested['scope']['node_label'],'')
        self.assertEqual(nested['observations'][0]['ancestor_path'],[
            {'node_label':'Registry','node_role':'main'}, {'node_label':'Harbor','node_role':'list'}])

    def test_parent_container_context_remains_distinct_from_nested_item(self):
        from .source_navigation import binding_regions
        row=self.row();row['memory_context']=[{'type':'text','value':"[1] main 'Registry'\n  [2] list 'Harbor'\n    [3] listitem ''\n      [4] link 'Beacon'\n[5] heading 'Outside'\n"}]
        selected=next(c for c in binding_regions(row['memory_context']) if c['scope']['node_label']=='Harbor')
        self.assertEqual(selected['observations'][0]['ancestor_path'],[{'node_label':'Registry','node_role':'main'}])
        self.assertEqual(selected['scope'],{'node_label':'Harbor','node_role':'list'})

    def test_successor_request_exposes_only_its_required_reference_shape(self):
        from .intent_bound_reader import binding_messages
        row=self.row();row['question_text']='Which node immediately follows Review?'
        intent={'finish_reason':'stop','response_raw':json.dumps({'operation':'successor','target':'node','skipping':'forbidden','traversal':'default_shallow_members'})}
        instruction=binding_messages(row,intent)[0]['content']
        self.assertIn('Anchor must be a SELECTOR object, never null',instruction)
        self.assertNotIn('anchor must be null',instruction)
        self.assertNotIn('For count/enumerate use null',instruction)

    def test_count_request_does_not_receive_successor_reference_guidance(self):
        from .intent_bound_reader import binding_messages
        row=self.row();intent={'finish_reason':'stop','response_raw':json.dumps({'operation':'count','target':'control','skipping':'not_applicable','traversal':'default_shallow_members'})}
        instruction=binding_messages(row,intent)[0]['content']
        self.assertIn('anchor must be null',instruction)
        self.assertNotIn('never changes the anchor',instruction)
        self.assertNotIn('anchor is X',instruction)
