"""CLI integration controls; no models, runtime service or network required."""
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest


class NativeReaderCaptureIntegrationTests(unittest.TestCase):
    def test_validation_failure_records_terminal_without_reader_attempts(self):
        self.rejected_identity([])

    def test_optimized_python_still_rejects_unpinned_acceptance(self):
        self.rejected_identity(['-O'])

    def rejected_identity(self, flags):
        with TemporaryDirectory() as tmp:
            out = Path(tmp)
            (out/'acceptance.json').write_text(json.dumps({
                'registrations': {}, 'scheduled': 0,
                'model_bundle_sha256': 'not-a-valid-bundle-digest'}))
            result = subprocess.run([sys.executable, *flags, '-B', '-m',
                'evals.longmemeval_v2.native_reader_capture', '--output', str(out),
                '--acceptance-sha256', '0'*64],
                stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=10)
            self.assertNotEqual(result.returncode, 0)
            terminal = json.loads((out/'capture-terminal.json').read_text())
            self.assertEqual(terminal['outcome'], 'failed')
            self.assertEqual(terminal['stage'], 'validation')
            self.assertIn('acceptance identity', result.stderr.decode())
            self.assertTrue(terminal['owned_runtime_stopped'])
            self.assertEqual(terminal['attempted_requests'], 0)


class NativeReaderScheduleIntegrationTests(unittest.TestCase):
    def fixture(self, root):
        import hashlib
        from .reader_protocol import freeze
        from .source_references import TREE_VARIANT
        corpus = Path(__file__).resolve().parents[1]/'corpora/reader-traversal-v2'
        freeze(root/'cohort', corpus/'rows.jsonl', corpus/'truth.json', 'controlled', None,
               variants=[TREE_VARIANT], transport='owned-stdio')
        plan = root/'cohort/registration.json'
        rows = [json.loads(line) for line in (corpus/'rows.jsonl').read_text().splitlines()]
        cases = [row['question_id']+':'+TREE_VARIANT for row in rows]
        return {'registrations': {'cohort': hashlib.sha256(plan.read_bytes()).hexdigest()},
                'scheduled': 12, 'all_strict_required': 12,
                'schedule': {'cohort': cases}, 'per_request_seconds': 60,
                'max_completion_tokens': 256, 'global_budget_seconds': 1800}

    def test_removed_cohort_cannot_preserve_successful_denominator(self):
        from .native_reader_capture import registered_schedule
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            acceptance = self.fixture(root)
            acceptance['registrations'] = {}
            with self.assertRaisesRegex(ValueError, 'denominator'):
                registered_schedule(root, acceptance, 'controlled')

    def test_same_size_foreign_schedule_is_rejected(self):
        from .native_reader_capture import registered_schedule
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            acceptance = self.fixture(root)
            acceptance['schedule']['cohort'][0] = 'foreign'
            with self.assertRaisesRegex(ValueError, 'exact schedule'):
                registered_schedule(root, acceptance, 'controlled')

    def test_acceptance_cannot_enable_reasoning_for_nonreasoning_registration(self):
        from .native_reader_capture import registered_schedule
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            acceptance = self.fixture(root)
            acceptance['generation_profile'] = 'reasoning-1024'
            with self.assertRaisesRegex(ValueError, 'generation profile'):
                registered_schedule(root, acceptance, 'controlled')

    def test_exact_frozen_schedule_is_accepted(self):
        from .native_reader_capture import registered_schedule
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            acceptance = self.fixture(root)
            result = registered_schedule(root, acceptance, 'controlled')
            self.assertEqual(result, acceptance['schedule'])

    def test_terminal_measures_actual_owned_worker_cleanup(self):
        import asyncio
        import os
        from types import SimpleNamespace
        from unittest.mock import patch
        from . import native_reader_capture as adapter, stdio_completion
        clock = SimpleNamespace(seconds=0)

        class ControlledWorker:
            cleanup_error = None
            returncode = None
            process = SimpleNamespace(pid=os.getpid())

            def __init__(self, *args, **kwargs):
                pass

            async def __aenter__(self):
                return self

            async def __aexit__(self, *_):
                await self.close()

            async def close(self):
                if self.returncode is None:
                    clock.seconds += 10
                    self.returncode = 0

            async def complete(self, **request):
                return {'choices': [{'message': {'content': '{"answer":"UNKNOWN","sources":[]}'},
                                     'finish_reason': 'stop'}]}

        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            out = root/'capture'
            out.mkdir()
            acceptance = self.fixture(out)
            model = root/'model'
            model.mkdir()
            (model/'weights').write_bytes(b'controlled')
            manifest = root/'evals/results/local-inference-startup-2026-11-27/model-bundle.json'
            manifest.parent.mkdir(parents=True)
            # Real file/bundle validation, controlled completion transport.
            plan_path = out/'cohort/registration.json'
            plan = json.loads(plan_path.read_text())
            plan['model'] = str(model)
            plan_path.write_text(json.dumps(plan))
            acceptance['registrations']['cohort'] = adapter.sha(plan_path)
            manifest.write_text(json.dumps({'model': str(model), 'files': [
                {'path': 'weights', 'bytes': 10, 'sha256': adapter.sha(model/'weights')}]}))
            acceptance['model_bundle_sha256'] = adapter.sha(manifest)
            module = Path(adapter.__file__).parent
            for field, name in (('native_coordinator_sha256', 'native_reader_capture.py'),
                                ('worker_sha256', 'mlx_reader_worker.py'),
                                ('stdio_transport_sha256', 'stdio_completion.py'),
                                ('watchdog_sha256', 'process_deadline.py'),
                                ('acceptance_grader_sha256', 'reader_acceptance.py'),
                                ('replay_sha256', 'reader_replay.py')):
                acceptance[field] = adapter.sha(module/name)
            corpus = module.parent/'corpora/reader-traversal-v2/ordered-controls.json'
            (out/'ordered-controls.json').write_bytes(corpus.read_bytes())
            acceptance['ordered_controls_sha256'] = adapter.sha(out/'ordered-controls.json')
            acceptance['ordered_required'] = 2
            (out/'acceptance.json').write_text(json.dumps(acceptance))
            with patch.object(adapter, 'ROOT', root), \
                 patch.object(adapter.platform, 'system', return_value='Darwin'), \
                 patch.object(adapter.platform, 'machine', return_value='arm64'), \
                 patch.object(adapter.importlib.metadata, 'version', return_value='controlled'), \
                 patch.object(adapter.time, 'monotonic', side_effect=lambda: clock.seconds), \
                 patch.object(stdio_completion, 'OwnedCompletionProcess', ControlledWorker):
                asyncio.run(adapter.run(out, adapter.sha(out/'acceptance.json')))
            terminal = json.loads((out/'capture-terminal.json').read_text())
            self.assertEqual(terminal['cleanup_seconds'], 10)
            self.assertTrue(terminal['owned_runtime_stopped'])
