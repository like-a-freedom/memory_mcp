"""Terminal accounting controls; each started request needs its own terminal."""
import hashlib
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest


class AttemptAuditTests(unittest.TestCase):
    def test_unchanged_navigation_reply_matches_the_actual_attempt(self):
        from .inference_attempts import AttemptRecorder
        from .native_reader_capture import audit_attempts
        variant = 'source-query-execution-v1'
        raw = '{"query":{"operation":"count"},"sources":["item-0"]}'
        response = {'choices': [{'message': {'content': raw}, 'finish_reason': 'stop'}]}
        with TemporaryDirectory() as tmp:
            path = Path(tmp)
            AttemptRecorder(path, max_retries=0, timeout_seconds=60).call('one:'+variant, 'reader', lambda: response)
            (path/'outputs.json').write_text(json.dumps({variant: {'one': {
                'model_response_raw': raw, 'finish_reason': 'stop'}}}))
            self.assertTrue(audit_attempts(path, ['one:'+variant])['complete'])

    def test_timeout_without_reply_remains_failed_without_false_hash_mismatch(self):
        from .inference_attempts import AttemptRecorder
        from .native_reader_capture import audit_attempts
        variant = 'source-query-operators-v4'
        def timeout():
            raise TimeoutError('controlled request deadline')
        with TemporaryDirectory() as tmp:
            path = Path(tmp)
            with self.assertRaises(TimeoutError):
                AttemptRecorder(path, max_retries=0, timeout_seconds=60).call('one:'+variant, 'reader', timeout)
            (path/'outputs.json').write_text(json.dumps({variant: {'one': {'error': 'TimeoutError'}}}))
            result = audit_attempts(path, ['one:'+variant])
        self.assertFalse(result['complete'])
        self.assertEqual(len(result['failed']), 1)
        self.assertEqual(result['faults'], [])

    def test_changed_navigation_finish_reason_fails_attempt_accounting(self):
        from .inference_attempts import AttemptRecorder
        from .native_reader_capture import audit_attempts
        variant = 'source-query-execution-v1'
        response = {'choices': [{'message': {'content': 'original'}, 'finish_reason': 'stop'}]}
        with TemporaryDirectory() as tmp:
            path = Path(tmp)
            AttemptRecorder(path, max_retries=0, timeout_seconds=60).call('one:'+variant, 'reader', lambda: response)
            (path/'outputs.json').write_text(json.dumps({variant: {'one': {
                'model_response_raw': 'original', 'finish_reason': 'length'}}}))
            self.assertFalse(audit_attempts(path, ['one:'+variant])['complete'])

    def test_changed_typed_navigation_reply_fails_attempt_accounting(self):
        from .inference_attempts import AttemptRecorder
        from .native_reader_capture import audit_attempts
        variant = 'source-query-labels-v2'
        original = '{"query":{"operation":"count"},"source_items":["item-0"]}'
        response = {'choices': [{'message': {'content': original}, 'finish_reason': 'stop'}]}
        with TemporaryDirectory() as tmp:
            path = Path(tmp)
            AttemptRecorder(path, max_retries=0, timeout_seconds=60).call('one:'+variant, 'reader', lambda: response)
            (path/'outputs.json').write_text(json.dumps({variant: {'one': {
                'model_response_raw': original.replace('count', 'enumerate'), 'finish_reason': 'stop'}}}))
            result = audit_attempts(path, ['one:'+variant])
        self.assertFalse(result['complete'])

    def test_changed_original_navigation_reply_fails_attempt_accounting(self):
        from .inference_attempts import AttemptRecorder
        from .native_reader_capture import audit_attempts
        variant = 'source-query-execution-v1'
        original = '{"query":{"operation":"count"},"sources":["item-0"]}'
        response = {'choices': [{'message': {'content': original}, 'finish_reason': 'stop'}]}
        with TemporaryDirectory() as tmp:
            path = Path(tmp)
            AttemptRecorder(path, max_retries=0, timeout_seconds=60).call('one:'+variant, 'reader', lambda: response)
            (path/'outputs.json').write_text(json.dumps({variant: {'one': {
                'model_response_raw': original.replace('count', 'enumerate'), 'finish_reason': 'stop'}}}))
            result = audit_attempts(path, ['one:'+variant])
        self.assertFalse(result['complete'])

    def test_changed_atomic_operator_reply_fails_attempt_accounting(self):
        from .inference_attempts import AttemptRecorder
        from .native_reader_capture import audit_attempts
        variant = 'source-query-operators-v4'
        original = '{"query":{"operator":"count_buttons"},"source_items":["item-0"]}'
        response = {'choices': [{'message': {'content': original}, 'finish_reason': 'stop'}]}
        with TemporaryDirectory() as tmp:
            path = Path(tmp)
            AttemptRecorder(path, max_retries=0, timeout_seconds=60).call('one:'+variant, 'reader', lambda: response)
            (path/'outputs.json').write_text(json.dumps({variant: {'one': {
                'model_response_raw': original.replace('count_buttons', 'enumerate_buttons'), 'finish_reason': 'stop'}}}))
            result = audit_attempts(path, ['one:'+variant])
        self.assertFalse(result['complete'])

    def test_success_journal_binds_response_content_and_finish_to_the_request(self):
        from .inference_attempts import AttemptRecorder
        response = {'choices': [{'message': {'content': 'Board'}, 'finish_reason': 'stop'}]}
        with TemporaryDirectory() as tmp:
            path = Path(tmp)
            AttemptRecorder(path, max_retries=0, timeout_seconds=60).call('one', 'reader', lambda: response)
            terminal = json.loads((path/'inference-attempts.jsonl').read_text())
            self.assertEqual(terminal['request_id'], 'reader:one:1:1')
            self.assertEqual(terminal['finish_reason'], 'stop')
            self.assertEqual(terminal['response_content_sha256'], hashlib.sha256(b'Board').hexdigest())

    def test_actual_recorder_success_reconciles_all_three_records(self):
        import asyncio
        from .inference_attempts import AttemptRecorder
        from .native_reader_capture import audit_attempts
        async def response():
            return {'choices': [{'message': {'content': 'Board'}, 'finish_reason': 'stop'}]}
        with TemporaryDirectory() as tmp:
            path = Path(tmp)
            recorder = AttemptRecorder(path, max_retries=0, timeout_seconds=60)
            asyncio.run(recorder.call_async('one', 'reader', response))
            result = audit_attempts(path, ['one'])
        self.assertTrue(result['complete'])
        self.assertEqual(result['terminal'], 1)

    def test_terminal_without_finished_event_is_not_complete(self):
        from .native_reader_capture import audit_attempts
        row = {'question_id': 'one', 'role': 'reader', 'logical_id': 'reader:one:1',
               'request_id': 'reader:one:1:1', 'attempt': 1, 'terminal': True,
               'outcome': 'success'}
        with TemporaryDirectory() as tmp:
            path = Path(tmp)
            (path/'inference-events.jsonl').write_text(json.dumps({
                **row, 'event': 'attempt_started', 'terminal': False, 'outcome': 'pending'})+'\n')
            (path/'inference-attempts.jsonl').write_text(json.dumps(row)+'\n')
            result = audit_attempts(path, ['one'])
        self.assertFalse(result['complete'])

    def test_unfinished_request_cannot_complete_capture(self):
        from .native_reader_capture import audit_attempts
        with TemporaryDirectory() as tmp:
            path = Path(tmp)
            (path/'inference-events.jsonl').write_text('\n'.join(json.dumps({
                'event': 'attempt_started', 'question_id': case, 'role': 'reader',
                'logical_id': f'reader:{case}:1', 'request_id': f'reader:{case}:1:1',
                'attempt': 1}) for case in ('one', 'two')) + '\n')
            (path/'inference-attempts.jsonl').write_text(json.dumps({
                'question_id': 'one', 'role': 'reader', 'logical_id': 'reader:one:1',
                'request_id': 'reader:one:1:1', 'attempt': 1, 'terminal': True,
                'outcome': 'success'}) + '\n')
            result = audit_attempts(path, ['one', 'two'])
        self.assertFalse(result['complete'])
        self.assertEqual(result['pending'], ['reader:two:1:1'])
        self.assertEqual(result['started'], 2)

    def test_malformed_log_is_a_recorded_fault(self):
        from .native_reader_capture import audit_attempts
        with TemporaryDirectory() as tmp:
            path = Path(tmp)
            (path/'inference-events.jsonl').write_text('{\n')
            result = audit_attempts(path, ['one'])
        self.assertFalse(result['complete'])
        self.assertEqual(len(result['faults']), 1)

    def test_foreign_terminal_does_not_settle_registered_request(self):
        from .native_reader_capture import audit_attempts
        with TemporaryDirectory() as tmp:
            path = Path(tmp)
            (path/'inference-attempts.jsonl').write_text(json.dumps({
                'question_id': 'foreign', 'role': 'reader', 'logical_id': 'reader:foreign:1',
                'request_id': 'reader:foreign:1:1', 'attempt': 1, 'terminal': True,
                'outcome': 'success'}) + '\n')
            result = audit_attempts(path, ['one'])
        self.assertFalse(result['complete'])
        self.assertEqual(len(result['faults']), 1)
