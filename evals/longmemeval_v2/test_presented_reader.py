"""Original-task presentation is observed and cannot rescue a wrong query."""
from .test_intent_bound_reader import registered_binding
import unittest
from .test_intent_bound_reader import fixture
from .intent_bound_reader import execute
import json


class PresentedReaderTests(unittest.TestCase):
    def test_numeric_value_is_not_an_english_number_presentation(self):
        from .presented_reader import grade_presentation
        self.assertFalse(grade_presentation(r'\boxed{9}', {'presentation_contract':'english_integer','accepted_answers':['nine','9']}))

    def test_english_number_is_accepted_in_the_required_box(self):
        from .presented_reader import grade_presentation
        self.assertTrue(grade_presentation(r'\boxed{nine}', {'presentation_contract':'english_integer','accepted_answers':['nine','9']}))

    def test_semicolon_list_does_not_satisfy_comma_presentation(self):
        from .presented_reader import grade_presentation
        self.assertFalse(grade_presentation(r'\boxed{North; South}', {'presentation_contract':'comma_list','accepted_answers':['North, South']}))

    def test_comma_list_preserves_order_and_multiplicity(self):
        from .presented_reader import grade_presentation
        self.assertFalse(grade_presentation(r'\boxed{South, North}', {'presentation_contract':'comma_list','accepted_answers':['North, South']}))


class PresentedCaptureIntegrationTests(unittest.IsolatedAsyncioTestCase):
    async def capture(self, *, wrong_query=False, unknown=False, final_raw=r'\boxed{Help}', final_finish='stop'):
        from tempfile import TemporaryDirectory
        from pathlib import Path
        from .inference_attempts import AttemptRecorder
        from .intent_bound_reader import phase_profiles
        from .presented_reader import capture_case
        from .reader_protocol import project_sources
        row, query, handle, truth = fixture()
        truth['presentation_contract'] = 'boxed'
        if unknown:
            import hashlib
            from .source_references import item_catalog
            text="[1] toolbar 'Tools'\n  [2] button 'Save'\n"
            row['memory_context'][0]['value']=text
            handle,=item_catalog(project_sources(row['memory_context']),row['question_id'])
            truth['evidence_alternatives']=[[{'source_item_index':0,'raw_sha256':hashlib.sha256(text.encode()).hexdigest(),'raw_range':[0,len(text)]}]]
        if wrong_query:
            query['operator']='next_control'
        requests = []
        async def complete(**request):
            requests.append(request)
            raw = [json.dumps({'operation':'successor','target':'control','skipping':'required' if wrong_query else 'forbidden','traversal':'default_shallow_members'}),
                   json.dumps({'binding':registered_binding(row, {k:v for k,v in query.items() if k != 'operator'})}), final_raw][len(requests)-1]
            return {'choices':[{'message':{'content':raw},'finish_reason':final_finish if len(requests)==3 else 'stop'}]}
        with TemporaryDirectory() as tmp:
            core, final = Path(tmp)/'core', Path(tmp)/'final'
            core.mkdir();final.mkdir()
            output = {}
            plan = {'model':'controlled','phase_profiles':phase_profiles(),'case_timeout_seconds':60,'timeout_seconds':60}
            await capture_case(row, complete, AttemptRecorder(core,max_retries=0,timeout_seconds=60),
                AttemptRecorder(final,max_retries=0,timeout_seconds=60),plan,output,lambda:None,budget_seconds=60)
            attempt = json.loads((final/'inference-attempts.jsonl').read_text())
            dispatch = json.loads((final/'presentation-dispatch.jsonl').read_text())
        return row,truth,output,project_sources(row['memory_context']),attempt,dispatch,requests

    async def test_actual_third_reply_is_required_and_bound_to_the_executed_answer(self):
        from .presented_reader import classify
        row,truth,output,sources,attempt,dispatch,requests=await self.capture()
        self.assertTrue(classify(row,truth,output,sources,attempt,dispatch,model='controlled')['completed_correct'])
        self.assertEqual(len(requests),3)
        self.assertNotIn('accepted_answers',json.dumps(requests))

    async def test_changed_final_bytes_cannot_reuse_a_successful_reply_record(self):
        from .presented_reader import classify
        row,truth,output,sources,attempt,dispatch,_=await self.capture()
        output['presentation_output']['response_raw']=r'\boxed{Ship}'
        self.assertFalse(classify(row,truth,output,sources,attempt,dispatch,model='controlled')['presentation_bound'])

    async def test_correct_formatted_value_cannot_rescue_a_wrong_structural_query(self):
        from .presented_reader import classify
        row,truth,output,sources,attempt,dispatch,_=await self.capture(wrong_query=True)
        grade=classify(row,truth,output,sources,attempt,dispatch,model='controlled')
        self.assertTrue(grade['presentation_correct'])
        self.assertFalse(grade['completed_correct'])

    async def test_length_terminated_presentation_cannot_pass_with_complete_looking_box(self):
        from .presented_reader import classify
        row,truth,output,sources,attempt,dispatch,_=await self.capture(final_finish='length')
        self.assertFalse(classify(row,truth,output,sources,attempt,dispatch,model='controlled')['completed_correct'])

    async def test_foreign_request_identity_cannot_reuse_the_same_text(self):
        from .presented_reader import classify
        row,truth,output,sources,attempt,dispatch,_=await self.capture()
        attempt['question_id']='different-question'
        self.assertFalse(classify(row,truth,output,sources,attempt,dispatch,model='controlled')['presentation_bound'])

    async def test_unknown_cannot_be_reformatted_into_a_false_premise_refusal(self):
        from .presented_reader import classify
        row,truth,output,sources,attempt,dispatch,_=await self.capture(unknown=True,final_raw=r'\boxed{None}')
        truth.update(answer_kind='false_premise',accepted_answers=['None'])
        self.assertEqual(json.loads(output['response_raw'])['answer'],'UNKNOWN')
        self.assertFalse(classify(row,truth,output,sources,attempt,dispatch,model='controlled')['completed_correct'])

    async def test_expired_shared_budget_cannot_dispatch_a_presentation_request(self):
        import asyncio
        from tempfile import TemporaryDirectory
        from pathlib import Path
        from unittest.mock import patch
        from .inference_attempts import AttemptRecorder
        from .intent_bound_reader import phase_profiles
        from .presented_reader import capture_case
        row,query,handle,_=fixture()
        requests=[]
        loop=asyncio.get_running_loop();clock=[loop.time()]
        async def complete(**request):
            requests.append(request)
            raw=[json.dumps({'operation':'successor','target':'control','skipping':'forbidden','traversal':'default_shallow_members'}),
                 json.dumps({'binding':registered_binding(row, {k:v for k,v in query.items() if k != 'operator'})})][len(requests)-1]
            return {'choices':[{'message':{'content':raw},'finish_reason':'stop'}]}
        output={}
        def persist():
            if output.get('phase')=='presentation':clock[0]+=61
        plan={'model':'controlled','phase_profiles':phase_profiles(),'case_timeout_seconds':60,'timeout_seconds':60}
        with TemporaryDirectory() as tmp:
            core,final=Path(tmp)/'core',Path(tmp)/'final';core.mkdir();final.mkdir()
            with patch.object(loop,'time',side_effect=lambda:clock[0]),self.assertRaises(TimeoutError):
                await capture_case(row,complete,AttemptRecorder(core,max_retries=0,timeout_seconds=60),
                    AttemptRecorder(final,max_retries=0,timeout_seconds=60),plan,output,persist,budget_seconds=60)
        self.assertEqual(len(requests),2)

    async def test_null_presentation_is_a_failed_outcome_not_a_grader_crash(self):
        from .presented_reader import classify
        row,truth,output,sources,attempt,dispatch,_=await self.capture()
        output['presentation_output']=None
        self.assertFalse(classify(row,truth,output,sources,attempt,dispatch,model='controlled')['completed_correct'])

class PresentedRuntimeTests(unittest.TestCase):
    def test_intentionally_terminated_and_reaped_worker_qualifies(self):
        from .presented_reader import runtime_qualified
        self.assertTrue(runtime_qualified({'outcome':'completed','owned_runtime_stopped':True,'returncode':-15,'cleanup_error':None},
            {'timed_out':False,'child_returncode':0,'error_type':None,'deadline_seconds':600},outer_seconds=600))

    def test_longer_watchdog_cannot_pass_a_registered_shorter_bound(self):
        from .presented_reader import runtime_qualified
        self.assertFalse(runtime_qualified({'outcome':'completed','owned_runtime_stopped':True,'returncode':-15,'cleanup_error':None},
            {'timed_out':False,'child_returncode':0,'error_type':None,'deadline_seconds':1800},outer_seconds=600))
