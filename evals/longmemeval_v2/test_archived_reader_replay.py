"""Archived-grade CLI integration; no model, service or active grader required."""
from pathlib import Path
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest


class ArchivedReaderReplayIntegrationTests(unittest.TestCase):
    def test_optimized_python_rejects_changed_archived_grader(self):
        fixtures = Path(__file__).resolve().parent/'results'
        with TemporaryDirectory() as tmp:
            parent = Path(tmp)/'repo/evals/longmemeval_v2/results'
            out = parent/'2026-11-28-raw-item-qualification'
            shutil.copytree(fixtures/out.name, out, ignore=shutil.ignore_patterns('runtime.log'))
            old = '2026-11-27-source-item-qualification'
            shutil.copytree(fixtures/old, parent/old, ignore=shutil.ignore_patterns('runtime.log'))
            scorer = out/'exact_answer_quality.py.source'
            scorer.write_text(scorer.read_text()+'\n# changed bytes\n')
            result = subprocess.run([sys.executable, '-O', '-B', str(out/'replay_comparison.py')],
                stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=10)
            self.assertNotEqual(result.returncode, 0, result.stdout.decode())
