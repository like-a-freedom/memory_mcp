"""Worker protocol tests use controlled generation; no MLX import or models."""
import io
import json
import unittest


class WorkerProtocolTests(unittest.TestCase):
    def test_intent_first_worker_accepts_the_two_explicit_phase_profiles(self):
        from .mlx_reader_worker import serve
        requests = [
            {'id': 1, 'request': {'model': 'controlled', 'messages': [], 'temperature': 0,
             'max_completion_tokens': 1024, 'timeout': 60,
             'extra_body': {'chat_template_kwargs': {'enable_thinking': True}}}},
            {'id': 2, 'request': {'model': 'controlled', 'messages': [], 'temperature': 0,
             'max_completion_tokens': 256, 'timeout': 60,
             'extra_body': {'chat_template_kwargs': {'enable_thinking': False}}}}]
        received = []
        def complete(request):
            received.append(request)
            return {'choices': [{'message': {'content': 'actual reply'}, 'finish_reason': 'stop'}]}
        serve(io.StringIO('\n'.join(json.dumps(r) for r in requests)+'\n'), io.StringIO(),
              model='controlled', complete=complete, intent_first=True)
        self.assertEqual(received, [r['request'] for r in requests])

    def test_numeric_reasoning_flag_is_not_a_registered_boolean(self):
        from .mlx_reader_worker import serve
        request = {'model':'controlled', 'messages':[], 'temperature':0,
                   'max_completion_tokens':1024, 'timeout':60,
                   'extra_body':{'chat_template_kwargs':{'enable_thinking':1}}}
        def forbidden(received):
            self.fail('numeric flag reached generation')
        with self.assertRaisesRegex(ValueError, 'registered'):
            serve(io.StringIO(json.dumps({'id':1,'request':request})+'\n'),
                  io.StringIO(), model='controlled', complete=forbidden, reasoning=True)

    def test_reasoning_request_requires_worker_opt_in(self):
        from .mlx_reader_worker import serve
        request = {'model':'controlled', 'messages':[], 'temperature':0,
                   'max_completion_tokens':1024, 'timeout':60,
                   'extra_body':{'chat_template_kwargs':{'enable_thinking':True}}}
        def forbidden(received):
            self.fail('reasoning request reached a default worker')
        with self.assertRaisesRegex(ValueError, 'registered'):
            serve(io.StringIO(json.dumps({'id':1,'request':request})+'\n'),
                  io.StringIO(), model='controlled', complete=forbidden)

    def test_reasoning_profile_rejects_a_different_token_allowance_before_generation(self):
        from .mlx_reader_worker import serve
        request = {'model':'controlled', 'messages':[], 'temperature':0,
                   'max_completion_tokens':256, 'timeout':60,
                   'extra_body':{'chat_template_kwargs':{'enable_thinking':True}}}
        def forbidden(received):
            self.fail('unregistered token allowance reached generation')
        with self.assertRaisesRegex(ValueError, 'registered'):
            serve(io.StringIO(json.dumps({'id':1,'request':request})+'\n'),
                  io.StringIO(), model='controlled', complete=forbidden, reasoning=True)

    def test_opted_in_reasoning_profile_preserves_full_generation_and_usage(self):
        from .mlx_reader_worker import serve
        reply = {'choices': [{'message': {'content': 'Compare the relations.\n</think>\n{"operator":"adjacent_link"}'},
                              'finish_reason': 'stop'}],
                 'usage': {'prompt_tokens': 100, 'completion_tokens': 42, 'total_tokens': 142}}
        request = {'model': 'controlled', 'messages': [], 'temperature': 0,
                   'max_completion_tokens': 1024, 'timeout': 60,
                   'extra_body': {'chat_template_kwargs': {'enable_thinking': True}}}
        source = io.StringIO(json.dumps({'id': 1, 'request': request})+'\n')
        output = io.StringIO()
        serve(source, output, model='controlled', complete=lambda received: reply,
              reasoning=True)
        self.assertEqual(json.loads(output.getvalue().splitlines()[1]),
                         {'id': 1, 'response': reply})

    def test_reply_binds_request_and_preserves_actual_generation(self):
        from .mlx_reader_worker import serve
        reply = {'choices': [{'message': {'content': 'Board'}, 'finish_reason': 'length'}]}
        source = io.StringIO(json.dumps({'id': 7, 'request': {
            'model': 'controlled', 'messages': [], 'temperature': 0,
            'max_completion_tokens': 256, 'timeout': 60,
            'extra_body': {'chat_template_kwargs': {'enable_thinking': False}}}})+'\n')
        output = io.StringIO()
        serve(source, output, model='controlled', complete=lambda request: reply)
        self.assertEqual([json.loads(line) for line in output.getvalue().splitlines()], [
            {'event': 'ready', 'model': 'controlled'}, {'id': 7, 'response': reply}])

    def test_nonregistered_generation_is_rejected_before_backend(self):
        from .mlx_reader_worker import serve
        def forbidden(request):
            self.fail('unregistered generation reached backend')
        source = io.StringIO(json.dumps({'id': 1, 'request': {
            'model': 'controlled', 'messages': [], 'temperature': 1}})+'\n')
        with self.assertRaisesRegex(ValueError, 'registered'):
            serve(source, io.StringIO(), model='controlled', complete=forbidden)
