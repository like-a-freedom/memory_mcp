"""Anonymous accessible scopes are source data, never invented labels."""
import unittest

from .source_navigation import navigate


class AnonymousNavigationTests(unittest.TestCase):
    def test_closed_anonymous_list_preserves_its_items(self):
        source = "[1] list ''\n  [2] listitem ''\n    [3] link 'Winter'\n  [4] listitem ''\n    [5] button 'Spring'\n[6] paragraph 'Outside'\n"
        result = navigate([{'type': 'text', 'value': source}], {
            'operation': 'enumerate', 'scope': {'name': '', 'role': 'list'},
            'traversal': 'list_items', 'role': None,
            'anchor': None, 'relation': None,
        }, anonymous_scopes=True)
        self.assertEqual(result, {
            'state': 'known', 'values': ['Winter', 'Spring'],
            'source_item_indices': [0],
        })

    def test_default_contract_still_rejects_anonymous_scope(self):
        with self.assertRaises(ValueError):
            navigate([], {
                'operation': 'count', 'scope': {'name': '', 'role': 'list'},
                'traversal': 'list_items', 'role': None,
                'anchor': None, 'relation': None,
            })

    def test_conflicting_anonymous_lists_do_not_select_the_first(self):
        source = "[1] list ''\n  [2] listitem ''\n    [3] link 'Winter'\n[4] list ''\n  [5] listitem ''\n    [6] link 'Summer'\n[7] paragraph 'Outside'\n"
        result = navigate([{'type': 'text', 'value': source}], {
            'operation': 'enumerate', 'scope': {'name': '', 'role': 'list'},
            'traversal': 'list_items', 'role': None,
            'anchor': None, 'relation': None,
        }, anonymous_scopes=True)
        self.assertEqual(result['state'], 'unknown')
        self.assertEqual(result['values'], [])

    def test_clipped_anonymous_list_does_not_establish_complete_membership(self):
        source = "[1] list ''\n  [2] listitem ''\n    [3] link 'Winter'\n"
        result = navigate([{'type': 'text', 'value': source}], {
            'operation': 'enumerate', 'scope': {'name': '', 'role': 'list'},
            'traversal': 'list_items', 'role': None,
            'anchor': None, 'relation': None,
        }, anonymous_scopes=True)
        self.assertEqual(result['state'], 'unknown')
        self.assertEqual(result['values'], [])

    def test_anonymous_scope_option_does_not_allow_unlabeled_anchor(self):
        with self.assertRaises(ValueError):
            navigate([], {
                'operation': 'successor', 'scope': {'name': '', 'role': 'list'},
                'traversal': 'list_items', 'role': None,
                'anchor': {'name': '', 'role': 'link'}, 'relation': 'immediate',
            }, anonymous_scopes=True)
