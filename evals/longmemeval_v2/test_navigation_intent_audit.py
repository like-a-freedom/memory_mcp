"""Grader diagnostics compare each observation, never just the final answer."""
import unittest

from .navigation_intent_audit import audit_query


class NavigationIntentAuditTests(unittest.TestCase):
    def test_narrower_role_accepts_the_same_observed_immediate_successors(self):
        source = "[1] toolbar 'Shelf'\n  [2] button 'Run'\n  [3] button 'Keep'\n[4] paragraph 'Outside'\n"
        registered = {'operation': 'successor', 'scope': {'name': 'Shelf', 'role': 'toolbar'},
                      'traversal': 'children', 'role': 'interactive',
                      'anchor': {'name': 'Run', 'role': 'button'}, 'relation': 'immediate'}
        result = audit_query([{'type': 'text', 'value': source}], registered,
                             {**registered, 'role': 'button'})
        self.assertEqual(result['status'], 'source_equivalent')
        self.assertEqual(result['registered_observations'], [{'state': 'known', 'values': ['Keep']}])

    def test_equal_unknown_totals_do_not_hide_different_successor_evidence(self):
        source = ("[1] toolbar 'Shelf'\n  [2] button 'Run'\n  [3] button 'Keep'\n"
                  "[4] toolbar 'Shelf'\n  [5] button 'Run'\n  [6] link 'Help'\n[7] paragraph 'Outside'\n")
        registered = {'operation': 'successor', 'scope': {'name': 'Shelf', 'role': 'toolbar'},
                      'traversal': 'children', 'role': 'interactive',
                      'anchor': {'name': 'Run', 'role': 'button'}, 'relation': 'immediate'}
        result = audit_query([{'type': 'text', 'value': source}], registered,
                             {**registered, 'role': 'button'})
        self.assertEqual(result['status'], 'different_evidence')
        self.assertEqual(result['registered_observations'], [
            {'state': 'known', 'values': ['Keep']}, {'state': 'known', 'values': ['Help']}])
        self.assertEqual(result['executed_observations'], [
            {'state': 'known', 'values': ['Keep']}, {'state': 'unknown', 'values': []}])

    def test_a_clipped_scope_cannot_prove_role_equivalence(self):
        source = "[1] toolbar 'Shelf'\n  [2] button 'Run'\n"
        registered = {'operation': 'successor', 'scope': {'name': 'Shelf', 'role': 'toolbar'},
                      'traversal': 'children', 'role': 'interactive',
                      'anchor': {'name': 'Run', 'role': 'button'}, 'relation': 'immediate'}
        result = audit_query([{'type': 'text', 'value': source}], registered,
                             {**registered, 'role': 'button'})
        self.assertEqual(result['status'], 'indeterminate')

    def test_a_missing_scope_cannot_prove_role_equivalence(self):
        registered = {'operation': 'successor', 'scope': {'name': 'Shelf', 'role': 'toolbar'},
                      'traversal': 'children', 'role': 'interactive',
                      'anchor': {'name': 'Run', 'role': 'button'}, 'relation': 'immediate'}
        result = audit_query([], registered, {**registered, 'role': 'button'})
        self.assertEqual(result['status'], 'indeterminate')

    def test_an_identical_missing_scope_query_keeps_exact_intent(self):
        registered = {'operation': 'successor', 'scope': {'name': 'Shelf', 'role': 'toolbar'},
                      'traversal': 'children', 'role': 'interactive',
                      'anchor': {'name': 'Run', 'role': 'button'}, 'relation': 'immediate'}
        self.assertEqual(audit_query([], registered, registered)['status'], 'exact')

    def test_a_closed_end_proves_absence_for_both_roles(self):
        source = "[1] toolbar 'Shelf'\n  [2] button 'Run'\n[3] paragraph 'Outside'\n"
        registered = {'operation': 'successor', 'scope': {'name': 'Shelf', 'role': 'toolbar'},
                      'traversal': 'children', 'role': 'interactive',
                      'anchor': {'name': 'Run', 'role': 'button'}, 'relation': 'immediate'}
        result = audit_query([{'type': 'text', 'value': source}], registered,
                             {**registered, 'role': 'button'})
        self.assertEqual(result['status'], 'source_equivalent')
        self.assertEqual(result['registered_observations'], [{'state': 'absent', 'values': []}])

    def test_another_traversal_is_not_accepted_from_the_same_final_value(self):
        source = "[1] toolbar 'Shelf'\n  [2] button 'Run'\n  [3] button 'Keep'\n[4] paragraph 'Outside'\n"
        registered = {'operation': 'successor', 'scope': {'name': 'Shelf', 'role': 'toolbar'},
                      'traversal': 'children', 'role': 'interactive',
                      'anchor': {'name': 'Run', 'role': 'button'}, 'relation': 'immediate'}
        result = audit_query([{'type': 'text', 'value': source}], registered,
                             {**registered, 'traversal': 'descendants'})
        self.assertEqual(result['status'], 'different_intent')

    def test_filtered_successor_roles_require_the_registered_intent(self):
        source = "[1] toolbar 'Shelf'\n  [2] button 'Run'\n  [3] button 'Keep'\n[4] paragraph 'Outside'\n"
        registered = {'operation': 'successor', 'scope': {'name': 'Shelf', 'role': 'toolbar'},
                      'traversal': 'children', 'role': 'interactive',
                      'anchor': {'name': 'Run', 'role': 'button'}, 'relation': 'next_matching'}
        result = audit_query([{'type': 'text', 'value': source}], registered,
                             {**registered, 'role': 'button'})
        self.assertEqual(result['status'], 'different_intent')

class AuditCliTests(unittest.TestCase):
    def test_missing_capture_fails_without_emitting_a_report(self):
        import subprocess
        import sys
        import tempfile
        with tempfile.TemporaryDirectory() as root:
            result = subprocess.run(
                [sys.executable, '-O', '-B', '-m',
                 'evals.longmemeval_v2.navigation_intent_audit', '--capture', root],
                capture_output=True, text=True, timeout=10)
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(result.stdout, '')

    def test_frozen_capture_diagnostics_preserve_the_original_failed_score(self):
        import json
        from pathlib import Path
        import subprocess
        import sys
        capture = Path(__file__).resolve().parent / 'results/2026-11-28-navigation-labels-workflow'
        result = subprocess.run(
            [sys.executable, '-O', '-B', '-m',
             'evals.longmemeval_v2.navigation_intent_audit', '--capture', str(capture)],
            capture_output=True, text=True, timeout=20)
        self.assertEqual(result.returncode, 0, result.stderr)
        report = json.loads(result.stdout)
        self.assertEqual(report['original_decision'], 'FAIL')
        self.assertEqual(report['original_strict'], 51)
        self.assertEqual(report['scheduled'], 68)
        self.assertEqual(report['model_calls'], 0)
        self.assertFalse(report['promotion'])
        self.assertEqual(report['status_counts'], {
            'exact': 45, 'not_executed': 2, 'different_intent': 6,
            'source_equivalent': 7, 'indeterminate': 2, 'direct_route': 6})

    def test_missing_terminal_cannot_support_verified_diagnostics(self):
        from pathlib import Path
        import shutil
        import subprocess
        import sys
        import tempfile
        source = Path(__file__).resolve().parent / 'results/2026-11-28-navigation-labels-workflow'
        with tempfile.TemporaryDirectory() as temporary:
            capture = Path(temporary) / 'capture'
            shutil.copytree(source, capture)
            (capture / 'capture-terminal.json').unlink()
            result = subprocess.run(
                [sys.executable, '-O', '-B', '-m',
                 'evals.longmemeval_v2.navigation_intent_audit', '--capture', str(capture)],
                capture_output=True, text=True, timeout=20)
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(result.stdout, '')

    def test_altered_actual_reply_journal_cannot_support_diagnostics(self):
        import json
        from pathlib import Path
        import shutil
        import subprocess
        import sys
        import tempfile
        source = Path(__file__).resolve().parent / 'results/2026-11-28-navigation-labels-workflow'
        with tempfile.TemporaryDirectory() as temporary:
            capture = Path(temporary) / 'capture'
            shutil.copytree(source, capture)
            journal = capture / 'shared40/inference-attempts.jsonl'
            entries = [json.loads(line) for line in journal.read_text().splitlines()]
            entries[0]['response_content_sha256'] = '0' * 64
            journal.write_text(''.join(json.dumps(entry) + '\n' for entry in entries))
            result = subprocess.run(
                [sys.executable, '-O', '-B', '-m',
                 'evals.longmemeval_v2.navigation_intent_audit', '--capture', str(capture)],
                capture_output=True, text=True, timeout=20)
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(result.stdout, '')
