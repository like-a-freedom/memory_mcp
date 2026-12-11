"""Anonymous repeats require positive observed identity, independent of order."""
import unittest
from .source_navigation import navigate_regions

CLOSED = "[1] list ''\n  [2] listitem ''\n    [3] link 'Review'\n  [4] listitem ''\n    [5] link 'Submit'\n[6] heading 'End'\n"
QUERY = {'operation':'enumerate','scope':{'name':'','role':'list',
    'contains':{'name':'Submit','role':'link'},'bounds':None},
    'traversal':'list_items','role':'interactive','anchor':None,'relation':None}

def read(*texts):
    return navigate_regions([{'type':'text','value':text} for text in texts], QUERY)

class ScopeAssociationTests(unittest.TestCase):
    def test_partial_repeat_before_the_identified_scope_is_retained(self):
        result = read("[1] list ''\n  [2] listitem ''\n    [3] link 'Review'\n", CLOSED)
        self.assertEqual(result, {'state':'unknown','values':[],'source_item_indices':[0,1]})

    def test_same_label_with_a_different_role_does_not_establish_identity(self):
        result = read(CLOSED, "[1] list ''\n  [2] listitem ''\n    [3] button 'Review'\n")
        self.assertEqual(result, {'state':'known','values':['Review','Submit'],'source_item_indices':[0]})

    def test_a_label_prefix_does_not_establish_identity(self):
        result = read(CLOSED, "[1] list ''\n  [2] listitem ''\n    [3] link 'Revi'\n")
        self.assertEqual(result, {'state':'known','values':['Review','Submit'],'source_item_indices':[0]})

    def test_partial_observations_cannot_create_a_transitive_identity_chain(self):
        result = read(CLOSED,
            "[1] list ''\n  [2] listitem ''\n    [3] link 'Review'\n  [4] listitem ''\n    [5] link 'Bridge'\n",
            "[1] list ''\n  [2] listitem ''\n    [3] link 'Bridge'\n")
        self.assertEqual(result, {'state':'unknown','values':[],'source_item_indices':[0,1]})

    def test_unrelated_malformed_anonymous_header_is_not_matched_by_role_alone(self):
        result = read(CLOSED, "[1] list '\n  [2] link 'Unrelated'\n")
        self.assertEqual(result, {'state':'known','values':['Review','Submit'],'source_item_indices':[0]})

    def test_malformed_anonymous_header_with_a_positive_witness_remains_unknown(self):
        result = read(CLOSED, "[1] list '\n  [2] link 'Review'\n")
        self.assertEqual(result, {'state':'unknown','values':[],'source_item_indices':[0,1]})

    def test_exact_named_scope_identity_retains_a_disjoint_partial_repeat(self):
        query = {**QUERY,'scope':{**QUERY['scope'],'name':'Tools'}}
        result = navigate_regions([{'type':'text','value':CLOSED.replace("list ''", "list 'Tools'")},
            {'type':'text','value':"[1] list 'Tools'\n  [2] listitem ''\n    [3] link 'Other'\n"}], query)
        self.assertEqual(result, {'state':'unknown','values':[],'source_item_indices':[0,1]})

    def test_unassociated_partial_observations_are_retained_as_diagnostics(self):
        result = navigate_regions([{'type':'text','value':CLOSED},
            {'type':'text','value':"[1] list ''\n  [2] listitem ''\n    [3] link 'Other'\n"}],
            QUERY, include_observations=True)
        self.assertEqual(result['unassociated_observations'], [
            {'source_item_index':1,'scope_line':1,'reason':'no_positive_anonymous_identity'}])

    def test_closed_leading_run_is_not_conflated_with_a_different_page_run(self):
        query = {'operation':'count','scope':{'name':'','role':'main',
            'contains':{'name':'Submit','role':'button'},'bounds':{
                'first':{'name':'Back','role':'button'},'last':{'name':'Submit','role':'button'}},
            'extent':'leading_action_run'},'traversal':'children','role':'interactive',
            'anchor':None,'relation':None}
        result = navigate_regions([
            {'type':'text','value':"[1] main ''\n  [2] button 'Back'\n  [3] button 'Submit'\n  StaticText 'Details'\n"},
            {'type':'text','value':"[1] main ''\n  [2] button 'Back'\n  [3] button 'Cancel'\n  StaticText 'Other details'\n"}], query)
        self.assertEqual(result, {'state':'known','values':['2'],'source_item_indices':[0]})

    def test_a_clipped_leading_run_does_not_close_at_the_supplied_last_bound(self):
        query = {'operation':'count','scope':{'name':'','role':'main',
            'contains':{'name':'Submit','role':'button'},'bounds':{
                'first':{'name':'Back','role':'button'},'last':{'name':'Submit','role':'button'}},
            'extent':'leading_action_run'},'traversal':'children','role':'interactive',
            'anchor':None,'relation':None}
        result = navigate_regions([{'type':'text','value':"[1] main ''\n  [2] button 'Back'\n  [3] button 'Submit'\n"}],query)
        self.assertEqual(result, {'state':'unknown','values':[],'source_item_indices':[0]})

    def test_a_noninteractive_child_ends_the_run_without_skipping(self):
        query = {'operation':'count','scope':{'name':'','role':'main',
            'contains':{'name':'Submit','role':'button'},'bounds':{
                'first':{'name':'Back','role':'button'},'last':{'name':'Submit','role':'button'}},
            'extent':'leading_action_run'},'traversal':'children','role':'interactive',
            'anchor':None,'relation':None}
        result = navigate_regions([{'type':'text','value':"[1] main ''\n  [2] button 'Back'\n  StaticText 'Details'\n  [3] button 'Submit'\n"}],query)
        self.assertEqual(result, {'state':'unknown','values':[],'source_item_indices':[]})

    def test_renamed_controls_have_the_same_derived_extent_semantics(self):
        query = {'operation':'count','scope':{'name':'','role':'main',
            'contains':{'name':'Publish','role':'button'},'bounds':{
                'first':{'name':'Review','role':'button'},'last':{'name':'Publish','role':'button'}},
            'extent':'leading_action_run'},'traversal':'children','role':'interactive',
            'anchor':None,'relation':None}
        result = navigate_regions([{'type':'text','value':"[1] main ''\n  [2] button 'Review'\n  [3] link 'Help'\n  [4] button 'Publish'\n  StaticText 'Details'\n"}],query)
        self.assertEqual(result, {'state':'known','values':['3'],'source_item_indices':[0]})

    def test_a_virtualized_run_with_a_different_endpoint_is_not_disproved(self):
        query = {'operation':'count','scope':{'name':'','role':'main',
            'contains':{'name':'Submit','role':'button'},'bounds':{
                'first':{'name':'Back','role':'button'},'last':{'name':'Submit','role':'button'}},
            'extent':'leading_action_run'},'traversal':'children','role':'interactive',
            'anchor':None,'relation':None}
        result = navigate_regions([
            {'type':'text','value':"[1] main ''\n  [2] button 'Back'\n  [3] button 'Submit'\n  StaticText 'Details'\n"},
            {'type':'text','value':"[1] main '', virtualized=true\n  [2] button 'Back'\n  [3] button 'Cancel'\n  StaticText 'Details'\n"}],query)
        self.assertEqual(result, {'state':'unknown','values':[],'source_item_indices':[0,1]})
