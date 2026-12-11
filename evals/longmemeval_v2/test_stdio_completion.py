"""Owned-pipe integration; controlled Python children, no model/network."""
import sys
import unittest


class OwnedCompletionProcessIntegrationTests(unittest.IsolatedAsyncioTestCase):
    async def test_correlated_completion_preserves_actual_finish_and_usage(self):
        from evals.longmemeval_v2.stdio_completion import OwnedCompletionProcess
        response = {'choices': [{'message': {'content': 'Board'}, 'finish_reason': 'length'}],
                    'usage': {'completion_tokens': 1}}
        command = [sys.executable, '-u', '-c',
            'import json,sys; print(json.dumps({"event":"ready","model":"controlled"}),flush=True);'
            'r=json.loads(sys.stdin.readline());'
            f'print(json.dumps({{"id":r["id"],"response":{response!r}}}),flush=True);'
            'sys.stdin.read()']
        worker = OwnedCompletionProcess(command, model='controlled', startup_timeout=5)
        async with worker:
            actual = await worker.complete(model='controlled', messages=[], timeout=1)
        self.assertEqual(actual, response)
        self.assertIsNotNone(worker.returncode)

    async def test_timeout_stops_child_and_prevents_late_reply_reuse(self):
        from evals.longmemeval_v2.stdio_completion import OwnedCompletionProcess
        command = [sys.executable, '-u', '-c',
            'import json,sys; print(json.dumps({"event":"ready","model":"controlled"}),flush=True);'
            'sys.stdin.read()']
        worker = OwnedCompletionProcess(command, model='controlled', startup_timeout=5)
        async with worker:
            with self.assertRaises(TimeoutError):
                await worker.complete(model='controlled', messages=[], timeout=0.05)
            with self.assertRaisesRegex(ConnectionError, 'not running'):
                await worker.complete(model='controlled', messages=[], timeout=1)
        self.assertIsNotNone(worker.returncode)

    async def test_unavailable_worker_is_recorded_as_transport_failure(self):
        import json
        from pathlib import Path
        from tempfile import TemporaryDirectory
        from .inference_attempts import AttemptRecorder
        from .stdio_completion import OwnedCompletionProcess
        worker = OwnedCompletionProcess([], model='controlled')
        with TemporaryDirectory() as temporary:
            root = Path(temporary)
            recorder = AttemptRecorder(root, max_retries=0, timeout_seconds=60)
            with self.assertRaises(ConnectionError):
                await recorder.call_async('one', 'reader',
                    lambda: worker.complete(model='controlled', messages=[], timeout=1))
            event = json.loads((root/'inference-attempts.jsonl').read_text())
            self.assertEqual(event['outcome'], 'transport_error')
            self.assertNotIn('response_content_sha256', event)
        self.assertEqual(worker.sequence, 0)

    async def test_foreign_reply_id_is_rejected_and_child_is_stopped(self):
        from evals.longmemeval_v2.stdio_completion import OwnedCompletionProcess
        command = [sys.executable, '-u', '-c',
            'import json,sys; print(json.dumps({"event":"ready","model":"controlled"}),flush=True);'
            'sys.stdin.readline(); print(json.dumps({"id":999,"response":{"choices":[]}}),flush=True);'
            'sys.stdin.read()']
        worker = OwnedCompletionProcess(command, model='controlled', startup_timeout=5)
        async with worker:
            with self.assertRaisesRegex(ValueError, 'identity'):
                await worker.complete(model='controlled', messages=[], timeout=1)
        self.assertIsNotNone(worker.returncode)
