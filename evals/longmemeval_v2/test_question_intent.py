"""Question-only operator diagnostics do not qualify source traversal or answers."""
import unittest

from . import question_intent


class QuestionIntentTests(unittest.TestCase):
    def test_reasoning_protocol_separates_final_answer_without_rewriting_raw_reply(self):
        output = {'response_raw':'Compare immediate adjacency with filtered succession.\n</think>\n{"operator":"adjacent_button"}',
                  'finish_reason':'stop'}
        original = dict(output)
        result = question_intent.classify_reasoned_selection(['adjacent_button'], output)
        self.assertTrue(result['intent_correct'])
        self.assertEqual(output, original)

    def test_correct_operator_in_reasoning_does_not_override_wrong_final_answer(self):
        result = question_intent.classify_reasoned_selection(['adjacent_link'],
            {'response_raw':'The answer should be adjacent_link.\n</think>\n{"operator":"next_link"}',
             'finish_reason':'stop'})
        self.assertTrue(result['reasoning_protocol_valid'])
        self.assertFalse(result['intent_correct'])

    def test_empty_reasoning_with_explicit_close_and_correct_final_answer_is_valid(self):
        result = question_intent.classify_reasoned_selection(['adjacent_link'],
            {'response_raw':'\n</think>\n{"operator":"adjacent_link"}',
             'finish_reason':'stop'})
        self.assertTrue(result['intent_correct'])

    def test_unterminated_reasoning_cannot_pass_with_embedded_correct_json(self):
        result = question_intent.classify_reasoned_selection(['next_link'],
            {'response_raw':'{"operator":"next_link"}', 'finish_reason':'stop'})
        self.assertFalse(result['reasoning_protocol_valid'])
        self.assertFalse(result['intent_correct'])

    def test_multiple_reasoning_boundaries_are_not_repaired(self):
        result = question_intent.classify_reasoned_selection(['next_link'],
            {'response_raw':'First</think>Second</think>{"operator":"next_link"}',
             'finish_reason':'stop'})
        self.assertFalse(result['intent_correct'])

    def test_truncated_reasoning_completion_with_valid_final_json_is_not_success(self):
        result = question_intent.classify_reasoned_selection(['next_link'],
            {'response_raw':'Reasoning</think>{"operator":"next_link"}',
             'finish_reason':'length'})
        self.assertFalse(result['intent_correct'])

    def test_reasoning_profile_does_not_strip_final_json_fences(self):
        result = question_intent.classify_reasoned_selection(['next_link'],
            {'response_raw':'Reasoning</think>```json\n{"operator":"next_link"}\n```',
             'finish_reason':'stop'})
        self.assertFalse(result['format_valid'])

    def test_reasoning_profile_does_not_accept_multiple_final_answers(self):
        result = question_intent.classify_reasoned_selection(['next_link'],
            {'response_raw':'Reasoning</think>{"operator":"next_link"}{"operator":"next_link"}',
             'finish_reason':'stop'})
        self.assertFalse(result['format_valid'])

    def test_operator_only_selection_does_not_require_unobservable_source_layout(self):
        result = question_intent.classify_selection(['adjacent_control'],
            {'response_raw':'{"operator":"adjacent_control"}', 'finish_reason':'stop'})
        self.assertTrue(result['intent_correct'])

    def test_wrong_target_role_fails(self):
        result = question_intent.classify_selection(['adjacent_control'],
            {'response_raw':'{"operator":"adjacent_button"}', 'finish_reason':'stop'})
        self.assertTrue(result['format_valid'])
        self.assertFalse(result['intent_correct'])

    def test_messages_supply_only_question_and_contract(self):
        messages = question_intent.intent_messages('Which action follows Launch?')
        self.assertEqual(messages[-1], {'role':'user','content':'QUESTION:\nWhich action follows Launch?'})
        self.assertIn('adjacent_control', messages[0]['content'])

    def test_duplicate_operator_is_not_repaired(self):
        result = question_intent.classify_selection(['next_button'],
            {'response_raw':'{"operator":"adjacent_node","operator":"next_button"}', 'finish_reason':'stop'})
        self.assertFalse(result['format_valid'])

    def test_truncated_valid_json_is_not_a_success(self):
        result = question_intent.classify_selection(['next_button'],
            {'response_raw':'{"operator":"next_button"}', 'finish_reason':'length'})
        self.assertFalse(result['intent_correct'])

    def test_source_dependent_traversal_is_not_part_of_the_operator_result(self):
        result = question_intent.classify_selection(['next_button'],
            {'response_raw':'{"operator":"next_button","traversal":"children"}', 'finish_reason':'stop'})
        self.assertFalse(result['format_valid'])

    def test_transport_error_is_not_a_semantic_success(self):
        result = question_intent.classify_selection(['next_button'],
            {'response_raw':'{"operator":"next_button"}', 'finish_reason':'stop','error':'TimeoutError'})
        self.assertFalse(result['intent_correct'])

    def test_missing_result_remains_in_the_denominator(self):
        result = question_intent.classify_selection(['next_button'], None)
        self.assertFalse(result['format_valid'])
        self.assertFalse(result['terminal_ok'])
        self.assertFalse(result['intent_correct'])


def registration():
    return {'outer_deadline_seconds':600,'cleanup_grace_seconds':5,'per_request_seconds':60,
            'max_completion_tokens':256,'max_retries':0}


def runtime_receipts():
    terminal={'owned_runtime_stopped':True,'shutdown_requested':True,'returncode':-15,
              'error_type':None,'cleanup_error':None,'elapsed_seconds':20,'cleanup_seconds':0.2}
    process={'schema':'native-process-deadline/v1','deadline_seconds':600,'cleanup_grace_seconds':5,
             'timed_out':False,'error_type':None,'child_returncode':0,'elapsed_seconds':21}
    return terminal,process


class DiagnosticRuntimeTests(unittest.TestCase):
    def test_deliberately_terminated_owned_worker_is_qualified(self):
        terminal,process=runtime_receipts()
        self.assertTrue(question_intent.runtime_qualified(registration(),terminal,process))

    def test_unexpected_worker_crash_is_not_qualified(self):
        terminal,process=runtime_receipts()
        terminal['returncode']=-11
        self.assertFalse(question_intent.runtime_qualified(registration(),terminal,process))

    def test_unrequested_termination_is_not_qualified(self):
        terminal,process=runtime_receipts()
        terminal['shutdown_requested']=False
        self.assertFalse(question_intent.runtime_qualified(registration(),terminal,process))

    def test_a_longer_watchdog_does_not_match_the_registered_budget(self):
        terminal,process=runtime_receipts()
        process['deadline_seconds']=1200
        self.assertFalse(question_intent.runtime_qualified(registration(),terminal,process))

    def test_timeout_is_not_successful_cleanup(self):
        terminal,process=runtime_receipts()
        process['timed_out']=True
        self.assertFalse(question_intent.runtime_qualified(registration(),terminal,process))

    def test_watchdog_failure_is_not_a_successful_capture(self):
        terminal,process=runtime_receipts()
        process['error_type']='OSError'
        self.assertFalse(question_intent.runtime_qualified(registration(),terminal,process))

    def test_elapsed_time_cannot_exceed_the_registered_execution_envelope(self):
        terminal,process=runtime_receipts()
        process['elapsed_seconds']=606
        self.assertFalse(question_intent.runtime_qualified(registration(),terminal,process))


class DiagnosticAttemptTests(unittest.TestCase):
    def test_altered_usage_does_not_match_the_actual_attempt(self):
        terminal={'outcome':'success','terminal':True,'max_retries':0,'timeout_seconds':60,
                  'elapsed_seconds':0.5,'finish_reason':'stop',
                  'usage':{'prompt_tokens':10,'completion_tokens':5,'total_tokens':15},
                  'response_content_sha256':'e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855'}
        finished={**terminal}
        output={'response_raw':'','finish_reason':'stop',
                'usage':{'prompt_tokens':10,'completion_tokens':6,'total_tokens':16}}
        self.assertFalse(question_intent.attempt_qualified(registration(),terminal,finished,output))

    def test_successful_attempt_matches_reply_timing_and_usage(self):
        terminal={'outcome':'success','terminal':True,'max_retries':0,'timeout_seconds':60,
                  'elapsed_seconds':0.5,'finish_reason':'stop',
                  'usage':{'prompt_tokens':10,'completion_tokens':5,'total_tokens':15},
                  'response_content_sha256':'e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855'}
        output={'response_raw':'','finish_reason':'stop','usage':terminal['usage']}
        self.assertTrue(question_intent.attempt_qualified(registration(),terminal,{**terminal},output))

    def test_altered_elapsed_mirror_is_rejected(self):
        terminal={'outcome':'success','terminal':True,'max_retries':0,'timeout_seconds':60,
                  'elapsed_seconds':0.5,'finish_reason':'stop','usage':{},'response_content_sha256':''}
        self.assertFalse(question_intent.attempt_qualified(registration(),terminal,
                          {**terminal,'elapsed_seconds':0.1},{}))
