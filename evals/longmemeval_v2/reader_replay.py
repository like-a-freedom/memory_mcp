"""Portable model-free replay of archived reader code, inputs and strict gates."""
import argparse
import hashlib
import json
from pathlib import Path
import sys
import types


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def require(condition, message):
    if not condition:
        raise ValueError(message)


def frozen_modules(out, acceptance):
    names = ('exact_answer_quality.py', 'inference_attempts.py', 'source_references.py',
             'reader_protocol.py', 'native_reader_capture.py', 'reader_acceptance.py')
    navigation = ('source_navigation.py', 'navigation_workflow.py')
    if any(name in acceptance['archives'] for name in navigation):
        require(all(name in acceptance['archives'] for name in navigation), 'navigation archive incomplete')
        names += navigation
    if 'navigation_operators.py' in acceptance['archives']:
        require(all(name in acceptance['archives'] for name in navigation), 'operator navigation archive incomplete')
        names += ('navigation_operators.py',)
    if 'intent_bound_reader.py' in acceptance['archives']:
        require('navigation_operators.py' in names and 'question_intent.py' in acceptance['archives'],
                'intent binding archive incomplete')
        names += ('question_intent.py', 'intent_bound_reader.py')
    # Check all archives before executing any archived code, also under python -O.
    for name, expected in acceptance['archives'].items():
        require(Path(name).name == name, 'invalid archive name')
        require(sha(out/(name+'.source')) == expected, 'archived code identity changed')
    require(set(names) <= set(acceptance['archives']), 'required grader archive missing')
    package_name = '_reader_replay_' + sha(out/'acceptance.json')[:16]
    package = types.ModuleType(package_name)
    package.__path__ = []
    sys.modules[package_name] = package
    transport = types.ModuleType(package_name+'.scored_coverage')
    def no_capture(*args, **kwargs):
        raise RuntimeError('capture disabled during archived replay')
    transport.loopback_endpoint = no_capture
    sys.modules[transport.__name__] = transport
    modules = {}
    for name in names:
        path = out/(name+'.source')
        short = name[:-3]
        module = types.ModuleType(package_name+'.'+short)
        module.__package__, module.__file__ = package_name, str(path)
        sys.modules[module.__name__] = module
        exec(compile(path.read_text(), str(path), 'exec'), module.__dict__)
        modules[short] = module
    return modules


def replay(out, *, validate_only=False):
    acceptance = json.loads((out/'acceptance.json').read_text())
    modules = frozen_modules(out, acceptance)
    protocol = modules['reader_protocol']
    ordered_path = out/'ordered-controls.json'
    require(sha(ordered_path) == acceptance['ordered_controls_sha256'], 'ordered oracle identity changed')
    ordered = json.loads(ordered_path.read_text())
    reports, previous, accounting = {}, {}, {}
    case_ids = []
    for cohort, expected in acceptance['registrations'].items():
        require(Path(cohort).name == cohort and cohort not in ('.', '..'), 'invalid cohort name')
        root = out/cohort
        require(sha(root/'registration.json') == expected, 'registration identity changed')
        plan = json.loads((root/'registration.json').read_text())
        for field, name in (('runner_sha256', 'reader_protocol.py'),
                            ('attempt_recorder_sha256', 'inference_attempts.py'),
                            ('source_reference_sha256', 'source_references.py'),
                            ('answer_matcher_sha256', 'exact_answer_quality.py')):
            require(plan[field] == acceptance['archives'][name], 'registered grader differs from archive')
        require(len(plan['variants']) == 1, 'this qualification registers one variant')
        variant = plan['variants'][0]
        if variant in ('source-query-execution-v1', 'source-query-labels-v2', 'source-query-relations-v3', 'source-query-operators-v4', 'source-query-intent-v5', 'source-query-intent-v6', 'source-query-intent-v7', 'source-query-intent-v8', 'source-query-intent-v9', 'source-query-intent-v10', 'source-query-intent-v11', 'source-query-intent-v12', 'source-query-intent-v13', 'source-query-intent-v14', 'source-query-intent-v15', 'source-query-intent-v16', 'source-query-intent-v17', 'source-query-intent-v18', 'source-query-intent-v19', 'source-query-intent-v20', 'source-query-intent-v21'):
            for field, name in (('navigation_executor_sha256', 'source_navigation.py'),
                                ('navigation_workflow_sha256', 'navigation_workflow.py')):
                require(plan.get(field) == acceptance['archives'].get(name)
                        and name in acceptance['archives'], 'registered navigation differs from archive')
        if variant in ('source-query-operators-v4', 'source-query-intent-v5', 'source-query-intent-v6', 'source-query-intent-v7', 'source-query-intent-v8', 'source-query-intent-v9', 'source-query-intent-v10', 'source-query-intent-v11', 'source-query-intent-v12', 'source-query-intent-v13', 'source-query-intent-v14', 'source-query-intent-v15', 'source-query-intent-v16', 'source-query-intent-v17', 'source-query-intent-v18', 'source-query-intent-v19', 'source-query-intent-v20', 'source-query-intent-v21'):
            require('navigation_operators.py' in acceptance['archives']
                    and plan.get('navigation_operators_sha256') == acceptance['archives']['navigation_operators.py'],
                    'registered operator adapter differs from archive')
        if variant in ('source-query-intent-v5', 'source-query-intent-v6', 'source-query-intent-v7', 'source-query-intent-v8', 'source-query-intent-v9', 'source-query-intent-v10', 'source-query-intent-v11', 'source-query-intent-v12', 'source-query-intent-v13', 'source-query-intent-v14', 'source-query-intent-v15', 'source-query-intent-v16', 'source-query-intent-v17', 'source-query-intent-v18', 'source-query-intent-v19', 'source-query-intent-v20', 'source-query-intent-v21'):
            for field, name in (('intent_binding_sha256', 'intent_bound_reader.py'),
                                ('question_intent_sha256', 'question_intent.py')):
                require(name in acceptance['archives'] and plan.get(field) == acceptance['archives'][name],
                        'registered intent binding differs from archive')
            modules['intent_bound_reader'].validate_registration(plan)
            require(plan.get('generation_profile') == acceptance.get('generation_profile') == 'intent-first'
                    and plan['phase_profiles'] == acceptance.get('phase_profiles')
                    and plan['case_timeout_seconds'] == acceptance.get('case_timeout_seconds'),
                    'archived intent profiles differ')
        for name, field in (('rows.jsonl', 'rows_sha256'), ('truth.json', 'truth_sha256')):
            require(sha(root/name) == plan[field], 'archived input identity changed')
        require(sha(root/'item-reference-catalog.json') == plan['item_reference_catalog_sha256'],
                'source catalog identity changed')
        rows = protocol.read_rows(root/'rows.jsonl')
        if variant in ('source-query-intent-v5', 'source-query-intent-v6', 'source-query-intent-v7', 'source-query-intent-v8', 'source-query-intent-v9', 'source-query-intent-v10', 'source-query-intent-v11', 'source-query-intent-v12', 'source-query-intent-v13', 'source-query-intent-v14', 'source-query-intent-v15', 'source-query-intent-v16', 'source-query-intent-v17', 'source-query-intent-v18', 'source-query-intent-v19', 'source-query-intent-v20', 'source-query-intent-v21'):
            expected_requests = modules['intent_bound_reader'].request_schedule([row['question_id']+':'+variant for row in rows])
            require(plan.get('request_schedule') == expected_requests
                    and acceptance.get('request_schedule', {}).get(cohort) == expected_requests,
                    'archived exact phase schedule differs')
        truth = json.loads((root/'truth.json').read_text())['cases']
        case_ids.extend(row['question_id'] for row in rows)
        prompts = {row['question_id']: {variant: protocol.protocol_messages(row, variant)} for row in rows}
        require(json.loads((root/'prompts.json').read_text()) == prompts, 'archived prompts changed')
        profile_args = ({'generation_profile': plan['generation_profile']}
                        if 'generation_profile' in plan else {})
        protocol.summarize(rows, truth, {}, variant, **profile_args)  # Validates complete truth and proof ranges.
        if cohort in acceptance['previous_reports']:
            old = root/'previous-report.json'
            require(sha(old) == acceptance['previous_reports'][cohort], 'previous report identity changed')
            previous[cohort] = json.loads(old.read_text())['variants']['source-item-final-first']
        if validate_only:
            continue
        outputs_path = root/'outputs.json'
        outputs = json.loads(outputs_path.read_text())[variant] if outputs_path.exists() else {}
        report = protocol.summarize(rows, truth, outputs, variant, **profile_args)
        if (root/'report.json').exists():
            require(json.loads((root/'report.json').read_text())['variants'][variant] == report,
                    'recorded report differs from archived regrade')
        reports[cohort] = report
        accounting[cohort] = modules['native_reader_capture'].audit_attempts(
            root, [row['question_id']+':'+variant for row in rows])
    require(len(case_ids) == len(set(case_ids)) == acceptance['scheduled'] == acceptance['all_strict_required'],
            'fixed case denominator mismatch')
    require(set(ordered) <= set(case_ids), 'ordered controls outside schedule')
    if validate_only:
        return {'validated_cases': len(case_ids), 'ordered_controls': len(ordered), 'model_calls': 0}
    value = modules['reader_acceptance'].decide(reports, previous, ordered, scheduled=acceptance['scheduled'])
    terminal_path = out/'capture-terminal.json'
    terminal = json.loads(terminal_path.read_text()) if terminal_path.exists() else None
    runtime_ok = terminal is not None and terminal['outcome'] == 'completed' and terminal['owned_runtime_stopped']
    if not runtime_ok or not all(row['complete'] for row in accounting.values()):
        value['decision'], value['full_history_activation'] = 'FAIL', 'NOT_ACTIVATED'
    if acceptance.get('qualification_scope') == 'failure-enriched-exposed-development-pilot':
        value['full_history_activation'] = 'NOT_ACTIVATED'
    return {**value, 'runtime_ok': runtime_ok, 'accounting': accounting, 'cohorts': reports}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--validate-only', action='store_true')
    args = parser.parse_args()
    print(json.dumps(replay(args.output, validate_only=args.validate_only), indent=2))


if __name__ == '__main__':
    main()
