"""External completion boundary: full responses only, bounded streaming lifetime."""
import asyncio
from types import SimpleNamespace
import unittest

from evals.paired import skill_workflow as workflow


class CompletionStream:
    def __init__(self, rows):
        self.rows = iter(rows)
        self.closed = False

    async def __aenter__(self):
        return self

    async def __aexit__(self, *args):
        self.closed = True

    def __aiter__(self):
        return self

    async def __anext__(self):
        try:
            value = next(self.rows)
        except StopIteration:
            raise StopAsyncIteration
        if isinstance(value, BaseException):
            raise value
        return value


def client_for(stream):
    async def create(**kwargs):
        if kwargs.get('stream') is not True or kwargs.get('stream_options') != {'include_usage':True}:
            raise ValueError('test transport requires streaming with usage')
        return stream
    return SimpleNamespace(chat=SimpleNamespace(completions=SimpleNamespace(create=create)))


def chunk(text=None, finish=None):
    return {'choices':[{'index':0,'delta':{'content':text},'finish_reason':finish}]}


class StreamingCompletionTests(unittest.IsolatedAsyncioTestCase):
    async def test_complete_stream_preserves_content_finish_and_actual_usage(self):
        stream = CompletionStream([chunk('{"action":'),chunk('"finish"}', 'stop'),
                                   {'choices':[],'usage':{'prompt_tokens':31,'completion_tokens':7,'total_tokens':38}}])
        result = await workflow.request_completion(client_for(stream), transport='streamed/v1', model='controlled')
        self.assertEqual(result['choices'][0]['message']['content'], '{"action":"finish"}')
        self.assertEqual(result['choices'][0]['finish_reason'],'stop')
        self.assertEqual(result['usage']['total_tokens'],38)
        self.assertTrue(stream.closed)

    async def test_incomplete_stream_never_becomes_a_completed_response(self):
        stream = CompletionStream([chunk('{"action":"finish"}')])
        with self.assertRaisesRegex(ValueError,'terminal'):
            await workflow.request_completion(client_for(stream), transport='streamed/v1',model='controlled')
        self.assertTrue(stream.closed)

    async def test_cancellation_closes_stream_and_does_not_publish_partial_answer(self):
        stream = CompletionStream([chunk('{"action":"finish"}'), asyncio.CancelledError()])
        with self.assertRaises(asyncio.CancelledError):
            await workflow.request_completion(client_for(stream), transport='streamed/v1',model='controlled')
        self.assertTrue(stream.closed)

    async def test_unregistered_transport_is_rejected(self):
        with self.assertRaisesRegex(ValueError,'transport'):
            await workflow.request_completion(client_for(None),transport='unknown',model='controlled')

class StreamingRegistrationTests(unittest.TestCase):
    def test_frozen_transport_is_explicit_and_unregistered_modes_are_refused(self):
        from pathlib import Path
        import sys
        from tempfile import TemporaryDirectory
        with TemporaryDirectory() as directory:
            plan = workflow.freeze(Path(directory)/'plan',Path(sys.executable),
                                   'http://127.0.0.1:9/v1','controlled',completion_transport='streamed/v1')
            workflow.verify_plan(plan)
            self.assertEqual(plan['completion_transport'],'streamed/v1')
            plan['completion_transport'] = 'unknown'
            with self.assertRaisesRegex(ValueError,'transport'):
                workflow.verify_plan(plan)
