"""Finite output generation protects syntax without choosing semantics."""
from .test_intent_bound_reader import registered_binding
import unittest

class FiniteChoiceTests(unittest.TestCase):
    def test_branches_keep_both_relations_and_allow_eos_only_at_complete_output(self):
        from .mlx_reader_worker import FiniteChoiceTokens
        grammar=FiniteChoiceTokens([[10,20],[10,30]],{99})
        self.assertEqual(grammar.allowed([]),{10})
        self.assertEqual(grammar.allowed([10]),{20,30})
        self.assertEqual(grammar.allowed([10,20]),{99})
        with self.assertRaises(ValueError):grammar.allowed([10,40])

class ExplicitRelationTests(unittest.TestCase):
    def test_explicit_immediate_wire_operation_keeps_canonical_adjacent_semantics(self):
        import json
        from .test_intent_bound_reader import fixture
        from .intent_bound_reader import execute
        row,query,handle,_=fixture()
        output=execute(row,{'intent_output':{'finish_reason':'stop','response_raw':'{"skipping":"forbidden","operation":"successor","target":"control","traversal":"default_shallow_members"}'},'finish_reason':'stop','response_raw':json.dumps({'binding':registered_binding(row, {k:v for k,v in query.items() if k != 'operator'})})})
        self.assertEqual(output['navigation_execution']['query']['relation'],'immediate')
        self.assertEqual(json.loads(output['response_raw'])['answer'],'Help')

class StructuredWorkerTests(unittest.TestCase):
    def test_registered_selector_schema_reaches_the_backend_without_output_repair(self):
        import io,json
        from .intent_bound_reader import selector_format
        from .mlx_reader_worker import serve
        request={'model':'controlled','messages':[],'temperature':0,'max_completion_tokens':256,'timeout':60,
            'extra_body':{'chat_template_kwargs':{'enable_thinking':False},'response_format':selector_format()}}
        received=[]
        reply={'choices':[{'message':{'content':'{"skipping":"forbidden","operation":"successor","target":"button","traversal":"default_shallow_members"}'},'finish_reason':'stop'}]}
        def complete(actual):
            received.append(actual)
            return reply
        out=io.StringIO()
        serve(io.StringIO(json.dumps({'id':1,'request':request})+'\n'),out,model='controlled',complete=complete,intent_first=True)
        self.assertEqual(received,[request])
        self.assertEqual(json.loads(out.getvalue().splitlines()[1])['response'],reply)

class SkippingRemainsExplicitTests(unittest.TestCase):
    def test_explicit_later_button_can_skip_an_intervening_link(self):
        import json
        from .test_intent_bound_reader import fixture
        from .intent_bound_reader import execute
        from .reader_protocol import project_sources
        from .source_references import item_catalog
        row,query,_,_=fixture()
        row['memory_context'][0]['value']="[1] toolbar 'Tools'\n  [2] button 'Save'\n  [3] link 'Help'\n  [4] button 'Ship'\n[5] heading 'End'\n"
        handle,=item_catalog(project_sources(row['memory_context']),row['question_id'])
        query['operator']='next_button'
        output=execute(row,{'intent_output':{'finish_reason':'stop','response_raw':'{"skipping":"required","operation":"successor","target":"button","traversal":"default_shallow_members"}'},'finish_reason':'stop','response_raw':json.dumps({'binding':registered_binding(row, {k:v for k,v in query.items() if k != 'operator'})})})
        self.assertEqual(output['navigation_execution']['query']['relation'],'next_matching')
        self.assertEqual(json.loads(output['response_raw'])['answer'],'Ship')

    def test_schema_cannot_remove_unwanted_semantic_alternatives(self):
        import io,json
        from .intent_bound_reader import selector_format
        from .mlx_reader_worker import serve
        schema=selector_format()
        schema['json_schema']['schema']['enum']=schema['json_schema']['schema']['enum'][:1]
        request={'model':'controlled','messages':[],'temperature':0,'max_completion_tokens':256,'timeout':60,
            'extra_body':{'chat_template_kwargs':{'enable_thinking':False},'response_format':schema}}
        def forbidden(request):self.fail('restricted semantic set reached generation')
        with self.assertRaisesRegex(ValueError,'registered'):
            serve(io.StringIO(json.dumps({'id':1,'request':request})+'\n'),io.StringIO(),model='controlled',complete=forbidden,intent_first=True)

class GenerationLookaheadTests(unittest.TestCase):
    def test_backend_lookahead_after_terminal_eos_stays_terminal(self):
        from .mlx_reader_worker import FiniteChoiceTokens
        grammar=FiniteChoiceTokens([[10,20],[10,30]],{99})
        self.assertEqual(grammar.allowed([10,20,99]),{99})
        with self.assertRaises(ValueError):grammar.allowed([10,99])
        with self.assertRaises(ValueError):grammar.allowed([10,20,99,30])


class ExplicitTraversalVocabularyTests(unittest.TestCase):
    def test_default_shallow_membership_maps_to_semantic_members(self):
        from .intent_bound_reader import selected_intent
        result=selected_intent({'finish_reason':'stop','response_raw':
            '{"skipping":"not_applicable","operation":"count","target":"button","traversal":"default_shallow_members"}'})
        self.assertEqual(result,{'operator':'count_buttons','traversal':'members'})

    def test_explicit_recursive_selection_preserves_recursive_execution(self):
        from .intent_bound_reader import selected_intent
        result=selected_intent({'finish_reason':'stop','response_raw':
            '{"skipping":"not_applicable","operation":"count","target":"button","traversal":"explicit_recursive_depth_first"}'})
        self.assertEqual(result,{'operator':'count_buttons','traversal':'descendants'})

    def test_ambiguous_old_traversal_vocabulary_is_not_silently_accepted(self):
        from .intent_bound_reader import selected_intent
        with self.assertRaises(ValueError):
            selected_intent({'finish_reason':'stop','response_raw':
                '{"skipping":"not_applicable","operation":"count","target":"button","traversal":"descendants"}'})
