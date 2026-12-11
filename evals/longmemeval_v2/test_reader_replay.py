"""Public model-free replay CLI controls against frozen portable input files."""
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest


class ReaderReplayIntegrationTests(unittest.TestCase):
    def fixture(self, out):
        from .reader_protocol import freeze
        from .source_references import TREE_VARIANT
        module = Path(__file__).resolve().parent
        corpus = module.parent/'corpora/reader-traversal-v2'
        freeze(out/'cohort', corpus/'rows.jsonl', corpus/'truth.json', 'controlled', None,
               variants=[TREE_VARIANT], transport='owned-stdio')
        sha = lambda path: hashlib.sha256(path.read_bytes()).hexdigest()
        for name in ('rows.jsonl', 'truth.json'):
            shutil.copyfile(corpus/name, out/'cohort'/name)
        shutil.copyfile(corpus/'ordered-controls.json', out/'ordered-controls.json')
        names = ('reader_protocol.py', 'inference_attempts.py', 'source_references.py',
                 'exact_answer_quality.py', 'native_reader_capture.py', 'reader_acceptance.py')
        archives = {}
        for name in names:
            shutil.copyfile(module/name, out/(name+'.source'))
            archives[name] = sha(out/(name+'.source'))
        acceptance = {'archives': archives,
                      'registrations': {'cohort': sha(out/'cohort/registration.json')},
                      'scheduled': 12, 'all_strict_required': 12,
                      'ordered_controls_sha256': sha(out/'ordered-controls.json'),
                      'previous_reports': {}}
        (out/'acceptance.json').write_text(json.dumps(acceptance))
        return module

    def test_frozen_inputs_validate_without_models_or_capture(self):
        with TemporaryDirectory() as tmp:
            out = Path(tmp)
            module = self.fixture(out)
            result = subprocess.run([sys.executable, '-B', str(module/'reader_replay.py'),
                '--output', str(out), '--validate-only'], capture_output=True, timeout=10)
            self.assertEqual(result.returncode, 0, result.stderr.decode())
            self.assertEqual(json.loads(result.stdout)['validated_cases'], 12)
            self.assertFalse((out/'capture-started.json').exists())

    def test_optimized_replay_rejects_changed_order_oracle(self):
        with TemporaryDirectory() as tmp:
            out = Path(tmp)
            module = self.fixture(out)
            (out/'ordered-controls.json').write_text('{}')
            result = subprocess.run([sys.executable, '-O', '-B', str(module/'reader_replay.py'),
                '--output', str(out), '--validate-only'], capture_output=True, timeout=10)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn('ordered oracle identity', result.stderr.decode())

    def test_missing_capture_retains_fixed_denominator_and_cannot_activate(self):
        with TemporaryDirectory() as tmp:
            out = Path(tmp)
            module = self.fixture(out)
            result = subprocess.run([sys.executable, '-B', str(module/'reader_replay.py'),
                '--output', str(out)], capture_output=True, timeout=10)
            self.assertEqual(result.returncode, 0, result.stderr.decode())
            value = json.loads(result.stdout)
            self.assertEqual(value['scheduled'], 12)
            self.assertEqual(value['historical_strict_correct'], 0)
            self.assertEqual(value['decision'], 'FAIL')
            self.assertEqual(value['full_history_activation'], 'NOT_ACTIVATED')
