"""Worked source examples through the source-only public navigation boundary."""
import copy
import json
import unittest

from .source_navigation import navigate


class NavigationTests(unittest.TestCase):
    def test_interactive_successor_does_not_turn_an_intervening_group_into_an_action(self):
        source = "[1] toolbar 'Tools'\n  [2] button 'Save'\n  [3] group 'More'\n    [4] button 'Hidden'\n  [5] link 'Help'\n[6] paragraph 'Outside'\n"
        result = navigate([{'type': 'text', 'value': source}], {
            'operation': 'successor', 'scope': {'name': 'Tools', 'role': 'toolbar'},
            'traversal': 'children', 'role': 'interactive',
            'anchor': {'name': 'Save', 'role': 'button'}, 'relation': 'immediate',
        })
        self.assertEqual(result['state'], 'unknown')

    def test_between_interactive_actions_includes_a_link(self):
        source = "[1] toolbar 'Tools'\n  [2] button 'Start'\n  [3] link 'Help'\n  [4] button 'End'\n[5] paragraph 'Outside'\n"
        result = navigate([{'type': 'text', 'value': source}], {
            'operation': 'between', 'scope': {'name': 'Tools', 'role': 'toolbar'},
            'traversal': 'children', 'role': 'interactive', 'relation': None,
            'anchor': {'first': {'name': 'Start', 'role': 'button'},
                       'last': {'name': 'End', 'role': 'button'}},
        })
        self.assertEqual(result['values'], ['Help'])

    def test_between_returns_only_nodes_inside_ordered_boundaries(self):
        source = "[1] toolbar 'Tools'\n  [2] button 'Start'\n  [3] button 'Middle'\n  [4] button 'End'\n[5] paragraph 'Outside'\n"
        result = navigate([{'type': 'text', 'value': source}], {
            'operation': 'between', 'scope': {'name': 'Tools', 'role': 'toolbar'},
            'traversal': 'children', 'role': 'button', 'relation': None,
            'anchor': {'first': {'name': 'Start', 'role': 'button'},
                       'last': {'name': 'End', 'role': 'button'}},
        })
        self.assertEqual(result['values'], ['Middle'])
        self.assertEqual(result['state'], 'known')

    def test_missing_anchor_in_a_second_complete_scope_prevents_agreement(self):
        source = "[1] toolbar 'Tools'\n  [2] button 'Save'\n  [3] button 'Open'\n[4] toolbar 'Tools'\n  [5] button 'Other'\n[6] paragraph 'Outside'\n"
        result = navigate([{'type': 'text', 'value': source}], {
            'operation': 'successor', 'scope': {'name': 'Tools', 'role': 'toolbar'},
            'traversal': 'children', 'role': 'button',
            'anchor': {'name': 'Save', 'role': 'button'}, 'relation': 'immediate',
        })
        self.assertEqual(result['state'], 'unknown')

    def test_incompatible_peer_indentation_does_not_invent_adjacency(self):
        source = "[1] toolbar 'Tools'\n\t[2] button 'Save'\n  [3] button 'Open'\n[4] paragraph 'Outside'\n"
        result = navigate([{'type': 'text', 'value': source}], {
            'operation': 'successor', 'scope': {'name': 'Tools', 'role': 'toolbar'},
            'traversal': 'children', 'role': 'button',
            'anchor': {'name': 'Save', 'role': 'button'}, 'relation': 'immediate',
        })
        self.assertEqual(result['state'], 'unknown')

    def test_an_unterminated_matching_scope_cannot_disappear_from_agreement(self):
        source = "[1] toolbar 'Tools'\n  [2] button 'Save'\n  [3] button 'Open'\n[4] paragraph 'Outside'\n[5] toolbar 'Tools'"
        result = navigate([{'type': 'text', 'value': source}], {
            'operation': 'successor', 'scope': {'name': 'Tools', 'role': 'toolbar'},
            'traversal': 'children', 'role': 'button',
            'anchor': {'name': 'Save', 'role': 'button'}, 'relation': 'immediate',
        })
        self.assertEqual(result['state'], 'unknown')

    def test_child_position_metadata_prevents_a_false_complete_count(self):
        source = "[1] toolbar 'Tools'\n  [2] button 'Save', aria-posinset=1, aria-setsize=4\n[3] paragraph 'Outside'\n"
        result = navigate([{'type': 'text', 'value': source}], {
            'operation': 'count', 'scope': {'name': 'Tools', 'role': 'toolbar'},
            'traversal': 'children', 'role': 'button', 'anchor': None, 'relation': None,
        })
        self.assertEqual(result['state'], 'unknown')
        self.assertEqual(result['values'], [])

    def test_escaped_invalid_unicode_scalar_source_is_rejected(self):
        source = json.dumps("[1] toolbar 'Tools'\n  [2] button '\ud800'\n[3] paragraph 'Outside'\n", ensure_ascii=True)
        with self.assertRaises(ValueError):
            navigate([{'type': 'text', 'value': source}], {
                'operation': 'enumerate', 'scope': {'name': 'Tools', 'role': 'toolbar'},
                'traversal': 'children', 'role': 'button', 'anchor': None, 'relation': None,
            })

    def test_invalid_unicode_scalar_source_is_rejected(self):
        source = "[1] toolbar 'Tools'\n  [2] button '\ud800'\n[3] paragraph 'Outside'\n"
        with self.assertRaises(ValueError):
            navigate([{'type': 'text', 'value': source}], {
                'operation': 'enumerate', 'scope': {'name': 'Tools', 'role': 'toolbar'},
                'traversal': 'children', 'role': 'button', 'anchor': None, 'relation': None,
            })

    def test_a_different_scope_does_not_contribute_an_anchor(self):
        source = "[1] toolbar 'Other'\n  [2] button 'Save'\n  [3] button 'Wrong'\n[4] toolbar 'Tools'\n  [5] button 'Save'\n  [6] button 'Open'\n[7] paragraph 'Outside'\n"
        result = navigate([{'type': 'text', 'value': source}], {
            'operation': 'successor', 'scope': {'name': 'Tools', 'role': 'toolbar'},
            'traversal': 'children', 'role': 'button',
            'anchor': {'name': 'Save', 'role': 'button'}, 'relation': 'immediate',
        })
        self.assertEqual(result['values'], ['Open'])
        self.assertEqual(result['state'], 'known')

    def test_same_name_with_a_different_anchor_role_is_not_a_repeat(self):
        source = "[1] toolbar 'Tools'\n  [2] link 'Save'\n  [3] button 'Wrong'\n  [4] button 'Save'\n  [5] button 'Open'\n[6] paragraph 'Outside'\n"
        result = navigate([{'type': 'text', 'value': source}], {
            'operation': 'successor', 'scope': {'name': 'Tools', 'role': 'toolbar'},
            'traversal': 'children', 'role': 'button',
            'anchor': {'name': 'Save', 'role': 'button'}, 'relation': 'immediate',
        })
        self.assertEqual(result['values'], ['Open'])
        self.assertEqual(result['state'], 'known')

    def test_escaped_unicode_names_are_preserved(self):
        source = "[1] toolbar '道具'\n  [2] button '保存'\n  [3] button '開く😀'\n[4] paragraph 'Outside'\n"
        result = navigate([{'type': 'text', 'value': json.dumps(source, ensure_ascii=True)}], {
            'operation': 'successor', 'scope': {'name': '道具', 'role': 'toolbar'},
            'traversal': 'children', 'role': 'button',
            'anchor': {'name': '保存', 'role': 'button'}, 'relation': 'immediate',
        })
        self.assertEqual(result['values'], ['開く😀'])
        self.assertEqual(result['state'], 'known')

    def test_navigation_does_not_mutate_delivered_items_or_query(self):
        items = [{'type': 'text', 'value': "[1] toolbar 'Tools'\n  [2] button 'Save'\n[3] paragraph 'Outside'\n"}]
        query = {'operation': 'successor', 'scope': {'name': 'Tools', 'role': 'toolbar'},
                 'traversal': 'children', 'role': 'button',
                 'anchor': {'name': 'Save', 'role': 'button'}, 'relation': 'immediate'}
        before = copy.deepcopy((items, query))
        navigate(items, query)
        self.assertEqual((items, query), before)

    def test_virtualized_list_row_does_not_establish_full_membership(self):
        source = "[1] list 'Tools'\n  [2] listitem '', virtualized=true\n    [3] link 'Open'\n[4] paragraph 'Outside'\n"
        result = navigate([{'type': 'text', 'value': source}], {
            'operation': 'enumerate', 'scope': {'name': 'Tools', 'role': 'list'},
            'traversal': 'list_items', 'role': 'link', 'anchor': None, 'relation': None,
        })
        self.assertEqual(result['state'], 'unknown')

    def test_an_unresolved_matching_scope_cannot_hide_another_anchor(self):
        first = "[1] toolbar 'Tools'\n  [2] button 'Save'\n  [3] button 'Open'\n[4] paragraph 'Outside'\n"
        second = "[1] toolbar 'Tools'\n  [2] button 'Other'\n"
        result = navigate([{'type': 'text', 'value': first}, {'type': 'text', 'value': second}], {
            'operation': 'successor', 'scope': {'name': 'Tools', 'role': 'toolbar'},
            'traversal': 'children', 'role': 'button',
            'anchor': {'name': 'Save', 'role': 'button'}, 'relation': 'next_matching',
        })
        self.assertEqual(result['state'], 'unknown')
        self.assertEqual(result['source_item_indices'], [0, 1])

    def test_same_level_enumeration_excludes_nested_buttons(self):
        source = "[1] toolbar 'Tools'\n  [2] button 'Save'\n  [3] group 'Folder'\n    [4] button 'Open'\n  [5] button 'Close'\n[6] paragraph 'Outside'\n"
        result = navigate([{'type': 'text', 'value': source}], {
            'operation': 'enumerate', 'scope': {'name': 'Tools', 'role': 'toolbar'},
            'traversal': 'children', 'role': 'button', 'anchor': None, 'relation': None,
        })
        self.assertEqual(result['values'], ['Save', 'Close'])
        self.assertEqual(result['state'], 'known')

    def test_conflicting_anchor_occurrences_are_unknown(self):
        source = "[1] toolbar 'Tools'\n  [2] button 'Save'\n  [3] button 'Open'\n  [4] button 'Save'\n  [5] button 'Close'\n[6] paragraph 'Outside'\n"
        result = navigate([{'type': 'text', 'value': source}], {
            'operation': 'successor', 'scope': {'name': 'Tools', 'role': 'toolbar'},
            'traversal': 'children', 'role': 'button',
            'anchor': {'name': 'Save', 'role': 'button'}, 'relation': 'next_matching',
        })
        self.assertEqual(result['state'], 'unknown')
        self.assertEqual(result['values'], [])

    def test_equal_anchor_occurrences_support_the_common_successor(self):
        source = "[1] toolbar 'Tools'\n  [2] button 'Save'\n  [3] button 'Open'\n  [4] button 'Save'\n  [5] button 'Open'\n[6] paragraph 'Outside'\n"
        result = navigate([{'type': 'text', 'value': source}], {
            'operation': 'successor', 'scope': {'name': 'Tools', 'role': 'toolbar'},
            'traversal': 'children', 'role': 'button',
            'anchor': {'name': 'Save', 'role': 'button'}, 'relation': 'next_matching',
        })
        self.assertEqual(result['state'], 'known')
        self.assertEqual(result['values'], ['Open'])

    def test_clipped_scope_is_unknown_even_after_an_observed_pair(self):
        source = "[1] toolbar 'Tools'\n  [2] button 'Save'\n  [3] button 'Open'\n"
        result = navigate([{'type': 'text', 'value': source}], {
            'operation': 'successor', 'scope': {'name': 'Tools', 'role': 'toolbar'},
            'traversal': 'children', 'role': 'button',
            'anchor': {'name': 'Save', 'role': 'button'}, 'relation': 'next_matching',
        })
        self.assertEqual(result['state'], 'unknown')

    def test_immediate_button_successor_does_not_skip_an_intervening_group(self):
        source = "[1] toolbar 'Tools'\n  [2] button 'Save'\n  [3] group 'Folder'\n    [4] button 'Open'\n  [5] button 'Close'\n[6] paragraph 'Outside'\n"
        result = navigate([{'type': 'text', 'value': source}], {
            'operation': 'successor', 'scope': {'name': 'Tools', 'role': 'toolbar'},
            'traversal': 'children', 'role': 'button',
            'anchor': {'name': 'Save', 'role': 'button'}, 'relation': 'immediate',
        })
        self.assertEqual(result['state'], 'unknown')

    def test_next_matching_sibling_excludes_an_intervening_groups_descendants(self):
        source = "[1] toolbar 'Tools'\n  [2] button 'Save'\n  [3] group 'Folder'\n    [4] button 'Open'\n  [5] button 'Close'\n[6] paragraph 'Outside'\n"
        result = navigate([{'type': 'text', 'value': source}], {
            'operation': 'successor', 'scope': {'name': 'Tools', 'role': 'toolbar'},
            'traversal': 'children', 'role': 'button',
            'anchor': {'name': 'Save', 'role': 'button'}, 'relation': 'next_matching',
        })
        self.assertEqual(result['state'], 'known')
        self.assertEqual(result['values'], ['Close'])

    def test_count_does_not_require_accessible_names(self):
        source = "[1] toolbar 'Tools'\n  [2] button\n[3] paragraph 'Outside'\n"
        result = navigate([{'type': 'text', 'value': source}], {
            'operation': 'count', 'scope': {'name': 'Tools', 'role': 'toolbar'},
            'traversal': 'children', 'role': 'button', 'anchor': None, 'relation': None,
        })
        self.assertEqual(result['state'], 'known')
        self.assertEqual(result['values'], ['1'])

    def test_list_item_traversal_reads_each_single_immediate_action(self):
        source = "[1] list 'Tools'\n  [2] listitem ''\n    [3] link 'Open'\n  [4] listitem ''\n    [5] link 'Save'\n[6] paragraph 'Outside'\n"
        result = navigate([{'type': 'text', 'value': source}], {
            'operation': 'enumerate', 'scope': {'name': 'Tools', 'role': 'list'},
            'traversal': 'list_items', 'role': 'link', 'anchor': None, 'relation': None,
        })
        self.assertEqual(result['state'], 'known')
        self.assertEqual(result['values'], ['Open', 'Save'])

    def test_attribute_like_name_does_not_mark_a_scope_partial(self):
        source = "[1] toolbar 'virtualized=true'\n  [2] button 'Save'\n[3] paragraph 'Outside'\n"
        result = navigate([{'type': 'text', 'value': source}], {
            'operation': 'successor', 'scope': {'name': 'virtualized=true', 'role': 'toolbar'},
            'traversal': 'children', 'role': 'button',
            'anchor': {'name': 'Save', 'role': 'button'}, 'relation': 'next_matching',
        })
        self.assertEqual(result['state'], 'absent')

    def test_immediate_sibling_node_can_be_a_group(self):
        source = "[1] toolbar 'Tools'\n  [2] button 'Save'\n  [3] group 'Folder'\n    [4] button 'Open'\n  [5] button 'Close'\n[6] paragraph 'Outside'\n"
        result = navigate([{'type': 'text', 'value': source}], {
            'operation': 'successor', 'scope': {'name': 'Tools', 'role': 'toolbar'},
            'traversal': 'children', 'role': None,
            'anchor': {'name': 'Save', 'role': 'button'}, 'relation': 'immediate',
        })
        self.assertEqual(result['state'], 'known')
        self.assertEqual(result['values'], ['Folder'])

    def test_recursive_enumeration_cannot_exclude_virtualized_descendants(self):
        source = "[1] toolbar 'Tools'\n  [2] group 'Folder', virtualized=true\n    [3] button 'Open'\n  [4] button 'Close'\n[5] paragraph 'Outside'\n"
        result = navigate([{'type': 'text', 'value': source}], {
            'operation': 'enumerate', 'scope': {'name': 'Tools', 'role': 'toolbar'},
            'traversal': 'descendants', 'role': 'button', 'anchor': None, 'relation': None,
        })
        self.assertEqual(result['state'], 'unknown')
        self.assertEqual(result['values'], [])

    def test_recursive_enumeration_follows_depth_first_source_order(self):
        source = "[1] toolbar 'Tools'\n  [2] button 'Save'\n  [3] group 'Folder'\n    [4] button 'Open'\n  [5] button 'Close'\n[6] paragraph 'Outside'\n"
        result = navigate([{'type': 'text', 'value': source}], {
            'operation': 'enumerate', 'scope': {'name': 'Tools', 'role': 'toolbar'},
            'traversal': 'descendants', 'role': 'button', 'anchor': None, 'relation': None,
        })
        self.assertEqual(result['state'], 'known')
        self.assertEqual(result['values'], ['Save', 'Open', 'Close'])

    def test_count_counts_nodes_rather_than_distinct_names(self):
        source = "[1] toolbar 'Tools'\n  [2] button 'Save'\n  [3] button 'Save'\n[4] paragraph 'Outside'\n"
        result = navigate([{'type': 'text', 'value': source}], {
            'operation': 'count', 'scope': {'name': 'Tools', 'role': 'toolbar'},
            'traversal': 'children', 'role': 'button', 'anchor': None, 'relation': None,
        })
        self.assertEqual(result['state'], 'known')
        self.assertEqual(result['values'], ['2'])

    def test_enumeration_preserves_source_order_and_repeated_names(self):
        source = "[1] toolbar 'Tools'\n  [2] button 'Save'\n  [3] button 'Open'\n  [4] button 'Save'\n[5] paragraph 'Outside'\n"
        result = navigate([{'type': 'text', 'value': source}], {
            'operation': 'enumerate', 'scope': {'name': 'Tools', 'role': 'toolbar'},
            'traversal': 'children', 'role': 'button', 'anchor': None, 'relation': None,
        })
        self.assertEqual(result['state'], 'known')
        self.assertEqual(result['values'], ['Save', 'Open', 'Save'])

    def test_closed_virtualized_scope_does_not_prove_absence(self):
        source = "[1] toolbar 'Tools', virtualized=true\n  [2] button 'Save'\n[3] paragraph 'Outside'\n"
        result = navigate([{'type': 'text', 'value': source}], {
            'operation': 'successor', 'scope': {'name': 'Tools', 'role': 'toolbar'},
            'traversal': 'children', 'role': 'button',
            'anchor': {'name': 'Save', 'role': 'button'}, 'relation': 'next_matching',
        })
        self.assertEqual(result['state'], 'unknown')
        self.assertEqual(result['values'], [])

    def test_unregistered_operation_is_rejected(self):
        with self.assertRaises(ValueError):
            navigate([{'type': 'text', 'value': "[1] toolbar 'Tools'\n  [2] button 'Save'\n[3] paragraph 'Outside'\n"}], {
                'operation': 'guess', 'scope': {'name': 'Tools', 'role': 'toolbar'},
                'traversal': 'children', 'role': 'button',
                'anchor': {'name': 'Save', 'role': 'button'}, 'relation': 'next_matching',
            })

    def test_present_anchor_at_closed_scope_end_proves_absence(self):
        source = "[1] toolbar 'Tools'\n  [2] button 'Save'\n[3] paragraph 'Outside'\n"
        result = navigate([{'type': 'text', 'value': source}], {
            'operation': 'successor', 'scope': {'name': 'Tools', 'role': 'toolbar'},
            'traversal': 'children', 'role': 'button',
            'anchor': {'name': 'Save', 'role': 'button'}, 'relation': 'next_matching',
        })
        self.assertEqual(result['state'], 'absent')
        self.assertEqual(result['values'], [])
        self.assertEqual(result['source_item_indices'], [0])


if __name__ == '__main__':
    unittest.main()
