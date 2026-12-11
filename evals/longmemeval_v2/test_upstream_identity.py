from contextlib import contextmanager
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
from types import ModuleType
import unittest
from unittest.mock import patch

from evals.longmemeval_v2.upstream_identity import verify_upstream


class UpstreamIdentityTests(unittest.TestCase):
    @contextmanager
    def checkout(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            modules = {}
            for name in ('evaluation', 'evaluation.harness', 'evaluation.qa_eval_metrics',
                         'memory_modules', 'memory_modules.memory'):
                path = root.joinpath(*name.split('.'))
                path = path / '__init__.py' if '.' not in name else path.with_suffix('.py')
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text('# controlled upstream source\n')
                module = ModuleType(name)
                module.__file__ = str(path)
                modules[name] = module
            subprocess.run(['git', 'init', '-q', str(root)], check=True)
            subprocess.run(['git', '-C', str(root), 'add', '.'], check=True)
            subprocess.run([
                'git', '-C', str(root), '-c', 'user.name=Eval Test',
                '-c', 'user.email=eval@example.invalid', '-c', 'commit.gpgsign=false',
                'commit', '-qm', 'controlled source',
            ], check=True)
            revision = subprocess.check_output(
                ['git', '-C', str(root), 'rev-parse', 'HEAD'], text=True,
            ).strip()
            # Keep unrelated optional upstream imports out of this controlled checkout.
            imported = {name: module for name, module in sys.modules.items()
                        if name.split('.')[0] not in {'evaluation', 'memory_modules'}}
            imported.update(modules)
            with (
                patch.dict(sys.modules, imported, clear=True),
                patch('evals.longmemeval_v2.upstream_identity.PINNED_COMMIT', revision),
            ):
                yield root, modules, revision

    def test_clean_pinned_checkout_records_the_imported_source_hashes(self):
        with self.checkout() as (_root, modules, revision):
            receipt = verify_upstream(modules['evaluation.harness'])
            self.assertEqual(receipt['commit'], revision)
            self.assertEqual(len(receipt['source_sha256']), 5)
            self.assertIn('evaluation/qa_eval_metrics.py', receipt['source_sha256'])

    def test_changed_harness_is_refused(self):
        with self.checkout() as (root, modules, _revision):
            (root / 'evaluation/harness.py').write_text('# changed\n')
            with self.assertRaisesRegex(ValueError, 'upstream'):
                verify_upstream(modules['evaluation.harness'])

    def test_changed_scorer_is_refused(self):
        with self.checkout() as (root, modules, _revision):
            (root / 'evaluation/qa_eval_metrics.py').write_text('# changed\n')
            with self.assertRaisesRegex(ValueError, 'upstream'):
                verify_upstream(modules['evaluation.harness'])

    def test_wrong_revision_is_refused(self):
        with self.checkout() as (_root, modules, _revision):
            with patch('evals.longmemeval_v2.upstream_identity.PINNED_COMMIT', '0' * 40):
                with self.assertRaisesRegex(ValueError, 'upstream revision'):
                    verify_upstream(modules['evaluation.harness'])

    def test_scorer_imported_outside_the_checkout_is_refused(self):
        with self.checkout() as (root, modules, _revision):
            modules['evaluation.qa_eval_metrics'].__file__ = str(root / 'foreign.py')
            with self.assertRaisesRegex(ValueError, 'outside the pinned checkout'):
                verify_upstream(modules['evaluation.harness'])

    def test_untracked_upstream_python_is_refused(self):
        with self.checkout() as (root, modules, _revision):
            (root / 'evaluation/untracked.py').write_text('# additional code\n')
            with self.assertRaisesRegex(ValueError, 'untracked Python'):
                verify_upstream(modules['evaluation.harness'])
