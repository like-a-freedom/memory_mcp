"""Portable integration control of the diagnostic's public replay command."""
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


class ReasoningDiagnosticReplayTests(unittest.TestCase):
    def test_missing_capture_retains_all_scheduled_cases_as_unverified(self):
        modules = Path(__file__).resolve().parent
        driver = modules/'results/2026-11-28-reasoning-operator-diagnostic/experiment.py'
        sha = lambda data: hashlib.sha256(data).hexdigest()
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)/'a/b/c'
            root.mkdir(parents=True)
            (root/'experiment.py').write_bytes(driver.read_bytes())
            archives = {}
            for name in ('exact_answer_quality.py', 'source_references.py',
                         'navigation_operators.py', 'question_intent.py'):
                data = (modules/name).read_bytes()
                (root/(name+'.source')).write_bytes(data)
                archives[name] = sha(data)
            tasks = [{'id':str(index)} for index in range(12)]
            task_bytes = json.dumps(tasks).encode()
            (root/'tasks.json').write_bytes(task_bytes)
            registration = json.dumps({'scheduled':12, 'tasks_sha256':sha(task_bytes),
                'driver_sha256':sha(driver.read_bytes()), 'archives':archives}).encode()
            (root/'registration.json').write_bytes(registration)
            result = subprocess.run([sys.executable, '-B', str(root/'experiment.py'),
                'replay', '--registration-sha256', sha(registration)],
                capture_output=True, text=True, timeout=5)
            self.assertNotEqual(result.returncode, 0)
            report = json.loads((root/'unqualified-accounting.json').read_text())
            self.assertEqual(report['scheduled'], 12)
            self.assertEqual(report['unverified_case_ids'], [str(index) for index in range(12)])
            self.assertEqual(report['decision'], 'UNQUALIFIED')
            self.assertFalse((root/'result.json').exists())
