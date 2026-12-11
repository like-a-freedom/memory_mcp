"""Local region claims remain distinct from whole-scope completeness."""
import unittest

from . import source_navigation


class SourceRegionTests(unittest.TestCase):
    def test_anonymous_list_can_be_selected_by_an_observed_member(self):
        source = "[1] list ''\n  [2] listitem ''\n    [3] link 'Start'\n  [4] listitem ''\n    [5] button 'Finish'\n[6] list ''\n  [7] listitem ''\n    [8] link 'Other'\n[9] heading 'Outside'\n"
        result = source_navigation.navigate_regions([{'type': 'text', 'value': source}], {
            'operation': 'enumerate',
            'scope': {'name': '', 'role': 'list',
                      'contains': {'name': 'Start', 'role': 'link'}, 'bounds': None},
            'traversal': 'list_items', 'role': 'interactive',
            'anchor': None, 'relation': None,
        })
        self.assertEqual(result, {
            'state': 'known', 'values': ['Start', 'Finish'], 'source_item_indices': [0],
        })

    def test_inclusive_observed_bounds_close_only_the_local_action_interval(self):
        source = "[1] main ''\n  [2] button 'Review'\n  [3] link 'Help'\n  [4] button 'Submit'\n  [5] button 'Search'\n"
        result = source_navigation.navigate_regions([{'type': 'text', 'value': source}], {
            'operation': 'count',
            'scope': {'name': '', 'role': 'main',
                      'contains': {'name': 'Review', 'role': 'button'},
                      'bounds': {'first': {'name': 'Review', 'role': 'button'},
                                 'last': {'name': 'Submit', 'role': 'button'}}},
            'traversal': 'children', 'role': 'interactive',
            'anchor': None, 'relation': None,
        })
        self.assertEqual(result, {
            'state': 'known', 'values': ['3'], 'source_item_indices': [0],
        })

    def test_whole_scope_mode_still_refuses_the_same_clipped_main(self):
        source = "[1] main 'Editor'\n  [2] button 'Review'\n  [3] button 'Submit'\n"
        result = source_navigation.navigate([{'type': 'text', 'value': source}], {
            'operation': 'count', 'scope': {'name': 'Editor', 'role': 'main'},
            'traversal': 'children', 'role': 'interactive',
            'anchor': None, 'relation': None,
        })
        self.assertEqual(result['state'], 'unknown')

    def test_missing_end_does_not_close_a_matching_region(self):
        source = "[1] main ''\n  [2] button 'Review'\n  [3] button 'Search'\n"
        result = source_navigation.navigate_regions(items(source), bounded_query())
        self.assertEqual(result['state'], 'unknown')

    def test_reversed_boundaries_do_not_close_a_region(self):
        source = "[1] main ''\n  [2] button 'Submit'\n  [3] button 'Review'\n"
        result = source_navigation.navigate_regions(items(source), bounded_query())
        self.assertEqual(result['state'], 'unknown')

    def test_duplicate_boundary_does_not_choose_one_interval(self):
        source = "[1] main ''\n  [2] button 'Review'\n  [3] button 'Review'\n  [4] button 'Submit'\n"
        result = source_navigation.navigate_regions(items(source), bounded_query())
        self.assertEqual(result['state'], 'unknown')

    def test_conflicting_regions_across_items_do_not_choose_the_first(self):
        first = "[1] main ''\n  [2] button 'Review'\n  [3] button 'Submit'\n"
        second = "[1] main ''\n  [2] button 'Review'\n  [3] link 'Help'\n  [4] button 'Submit'\n"
        result = source_navigation.navigate_regions(items(first) + items(second), bounded_query())
        self.assertEqual(result, {'state': 'unknown', 'values': [], 'source_item_indices': [0, 1]})

    def test_unresolved_matching_region_prevents_agreement(self):
        first = "[1] main ''\n  [2] button 'Review'\n  [3] button 'Submit'\n"
        clipped = "[1] main ''\n  [2] button 'Review'\n"
        result = source_navigation.navigate_regions(items(first) + items(clipped), bounded_query())
        self.assertEqual(result['state'], 'unknown')

    def test_unparsed_gap_cannot_create_a_contiguous_region(self):
        source = "[1] main ''\n  [2] button 'Review'\n  [3] unknown broken '\n  [4] button 'Submit'\n"
        result = source_navigation.navigate_regions(items(source), bounded_query())
        self.assertEqual(result['state'], 'unknown')

    def test_virtualized_boundary_does_not_establish_complete_membership(self):
        source = "[1] main ''\n  [2] button 'Review', virtualized=true\n  [3] button 'Submit'\n"
        result = source_navigation.navigate_regions(items(source), bounded_query())
        self.assertEqual(result['state'], 'unknown')

    def test_position_gaps_do_not_establish_complete_membership(self):
        source = "[1] main ''\n  [2] button 'Review', aria-posinset=1, aria-setsize=4\n  [3] button 'Submit', aria-posinset=4, aria-setsize=4\n"
        result = source_navigation.navigate_regions(items(source), bounded_query())
        self.assertEqual(result['state'], 'unknown')

    def test_inconsistent_sibling_indentation_does_not_establish_a_region(self):
        source = "[1] main ''\n\t[2] button 'Review'\n  [3] button 'Submit'\n"
        result = source_navigation.navigate_regions(items(source), bounded_query())
        self.assertEqual(result['state'], 'unknown')

    def test_observed_adjacent_question_boundaries_have_no_intervening_action(self):
        source = "[1] main ''\n  [2] button 'Review'\n  [3] button 'Submit'\n  [4] button 'Search'\n"
        query = bounded_query()
        query.update(operation='between', anchor={
            'first': {'name': 'Review', 'role': 'button'},
            'last': {'name': 'Submit', 'role': 'button'},
        })
        result = source_navigation.navigate_regions(items(source), query)
        self.assertEqual(result, {'state': 'known', 'values': [], 'source_item_indices': [0]})

    def test_successor_absence_is_local_to_the_explicit_region_end(self):
        source = "[1] main ''\n  [2] button 'Review'\n  [3] button 'Submit'\n  [4] button 'Search'\n"
        query = bounded_query()
        query.update(operation='successor', anchor={'name': 'Submit', 'role': 'button'}, relation='immediate')
        result = source_navigation.navigate_regions(items(source), query)
        self.assertEqual(result, {'state': 'absent', 'values': [], 'source_item_indices': [0]})

    def test_missing_question_anchor_does_not_prove_absence(self):
        source = "[1] main ''\n  [2] button 'Review'\n  [3] button 'Submit'\n"
        query = bounded_query()
        query.update(operation='successor', anchor={'name': 'Missing', 'role': 'button'}, relation='immediate')
        result = source_navigation.navigate_regions(items(source), query)
        self.assertEqual(result['state'], 'unknown')

    def test_unassociated_partial_scope_does_not_establish_the_requested_region(self):
        source = "[1] main ''\n  [2] button 'Other'\n"
        result = source_navigation.navigate_regions(items(source), bounded_query())
        self.assertEqual(result, {'state': 'unknown', 'values': [], 'source_item_indices': []})

    def test_bounds_cannot_flatten_descendants_into_a_child_interval(self):
        query = bounded_query()
        query['traversal'] = 'descendants'
        with self.assertRaises(ValueError):
            source_navigation.navigate_regions([], query)

    def test_empty_boundary_cannot_select_an_arbitrary_child(self):
        query = bounded_query()
        query['scope']['bounds']['first']['name'] = ''
        with self.assertRaises(ValueError):
            source_navigation.navigate_regions([], query)

    def test_empty_discriminator_cannot_select_an_arbitrary_member(self):
        query = bounded_query()
        query['scope']['contains']['name'] = ''
        with self.assertRaises(ValueError):
            source_navigation.navigate_regions([], query)

    def test_malformed_matching_list_row_cannot_disappear_from_agreement(self):
        first = "[1] list ''\n  [2] listitem ''\n    [3] link 'Tags'\n  [4] listitem ''\n    [5] link 'Alphabetical'\n[6] heading 'Outside'\n"
        malformed = "[1] list ''\n  [2] listitem ''\n    [3] link 'Tags'\n    [4] link 'Unexpected'\n  [5] listitem ''\n    [6] link 'Other'\n[7] heading 'Outside'\n"
        result = source_navigation.navigate_regions(items(first) + items(malformed), {
            'operation': 'enumerate',
            'scope': {'name': '', 'role': 'list',
                      'contains': {'name': 'Tags', 'role': 'link'}, 'bounds': None},
            'traversal': 'list_items', 'role': 'interactive',
            'anchor': None, 'relation': None,
        })
        self.assertEqual(result, {'state': 'unknown', 'values': [], 'source_item_indices': [0, 1]})


def items(source):
    return [{'type': 'text', 'value': source}]


def bounded_query():
    return {
        'operation': 'count',
        'scope': {'name': '', 'role': 'main',
                  'contains': {'name': 'Review', 'role': 'button'},
                  'bounds': {'first': {'name': 'Review', 'role': 'button'},
                             'last': {'name': 'Submit', 'role': 'button'}}},
        'traversal': 'children', 'role': 'interactive',
        'anchor': None, 'relation': None,
    }
