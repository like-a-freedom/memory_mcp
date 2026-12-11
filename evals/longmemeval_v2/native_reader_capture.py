"""Optional offline MLX pipe coordinator; invoke inside process_deadline.

Deterministic protocol tests and replay do not import MLX or require this adapter.
The owned worker must inherit the coordinator's supervised POSIX process group.
"""
import argparse
import asyncio
import hashlib
import importlib.metadata
import json
import os
from pathlib import Path
import platform
import sys
import time

from .reader_protocol import NAVIGATION_VARIANTS, NAVIGATION_INTENT_VARIANT, capture
from .source_references import unique_object

ROOT = Path(__file__).resolve().parents[2]


def audit_attempts(path, scheduled):
    """Reconcile the fixed single-attempt schedule, preserving malformed traces."""
    roles = lambda case: ('selector', 'reader') if case.rsplit(':', 1)[-1] == NAVIGATION_INTENT_VARIANT else ('reader',)
    expected = {f'{role}:{case}:1:1': (case, role) for case in scheduled for role in roles(case)}
    starts, terminals, finished, faults = {}, {}, {}, []
    if len(set(scheduled)) != len(scheduled):
        faults.append('duplicate scheduled identity')
    for filename, target, event in (
            ('inference-events.jsonl', starts, 'attempt_started'),
            ('inference-attempts.jsonl', terminals, None)):
        log = path/filename
        if not log.exists():
            continue
        for number, line in enumerate(log.read_text().splitlines(), 1):
            try:
                destination = target
                row = json.loads(line, object_pairs_hook=unique_object)
                if not isinstance(row, dict):
                    raise ValueError('non-object record')
                if event and row.get('event') == 'attempt_finished':
                    destination = finished
                elif event and row.get('event') != event:
                    raise ValueError('unknown event')
                request = row.get('request_id')
                identity = expected.get(request)
                case, role = identity if identity else (None, None)
                if (case is None or row.get('question_id') != case
                        or row.get('logical_id') != f'{role}:{case}:1'
                        or row.get('role') != role
                        or type(row.get('attempt')) is not int or row['attempt'] != 1):
                    raise ValueError('foreign request identity')
                if request in destination:
                    raise ValueError('duplicate request record')
                if event is None and row.get('terminal') is not True:
                    raise ValueError('non-terminal single attempt')
                destination[request] = row
            except (ValueError, TypeError) as error:
                faults.append(f'{filename}:{number}: {error}')
    pending = sorted(starts.keys() - terminals.keys())
    orphaned = sorted(terminals.keys() - starts.keys())
    missing = sorted(expected.keys() - starts.keys())
    failed = sorted(key for key, row in terminals.items() if row.get('outcome') != 'success')
    mirrored = ('question_id', 'role', 'logical_id', 'request_id', 'attempt', 'terminal',
                'outcome', 'finish_reason', 'response_content_sha256')
    if finished.keys() != terminals.keys() or any(
            any(row.get(field) != finished.get(key, {}).get(field) for field in mirrored)
            for key, row in terminals.items()):
        faults.append('terminal log and finished events disagree')
    navigation = {request: (*case.rsplit(':', 1), role) for request, (case, role) in expected.items()
                  if case.rsplit(':', 1)[-1] in NAVIGATION_VARIANTS}
    if navigation:
        try:
            outputs = json.loads((path/'outputs.json').read_text(), object_pairs_hook=unique_object)
            for request, (question, variant, role) in navigation.items():
                if request not in terminals:
                    # Missing/pending already disqualifies the fixed schedule;
                    # no received reply exists to compare against a content hash.
                    continue
                output = outputs[variant][question]
                if role == 'selector':
                    output = output.get('intent_output', {})
                elif variant == NAVIGATION_INTENT_VARIANT and output.get('binding_error'):
                    output = {'error': output['binding_error']}
                raw = output.get('model_response_raw', output.get('response_raw'))
                terminal = terminals.get(request, {})
                # A failed attempt without a reply has no content hash to bind.
                # It stays in failed and cannot qualify the capture.
                if (terminal.get('outcome') != 'success'
                        and terminal.get('error_type') and output.get('error') == terminal['error_type']
                        and terminal.get('response_content_sha256') is None
                        and terminal.get('finish_reason') is None
                        and raw is None and output.get('finish_reason') is None):
                    continue
                if (not isinstance(raw, str)
                        or hashlib.sha256(raw.encode('utf-8', 'surrogatepass')).hexdigest()
                        != terminal.get('response_content_sha256')
                        or not isinstance(output.get('finish_reason'), str)
                        or output['finish_reason'] != terminal.get('finish_reason')):
                    faults.append('captured response differs from inference journal: '+request)
        except (OSError, ValueError, TypeError, KeyError) as error:
            faults.append('captured response binding failed: '+str(error))
    return {'scheduled': len(expected), 'started': len(starts),
            'terminal': len(terminals), 'pending': pending, 'orphaned': orphaned,
            'missing': missing, 'failed': failed, 'faults': faults,
            'complete': not (pending or orphaned or missing or failed or faults)}


def sha(path):
    value = hashlib.sha256()
    with Path(path).open('rb') as stream:
        for block in iter(lambda: stream.read(8 * 1024 * 1024), b''):
            value.update(block)
    return value.hexdigest()


def save(path, value):
    with path.open('x') as stream:
        json.dump(value, stream, indent=2)
        stream.write('\n')


def require(condition, message):
    if not condition:
        raise ValueError(message)


def registered_schedule(out, acceptance, model):
    schedules, request_schedules = {}, {}
    profile = acceptance.get('generation_profile', 'nonreasoning-256')
    require(profile in ('nonreasoning-256', 'reasoning-1024', 'intent-first'), 'unregistered generation profile')
    for name, expected in acceptance['registrations'].items():
        require(Path(name).name == name and name not in ('.', '..'), 'invalid cohort name')
        path = out/name/'registration.json'
        require(sha(path) == expected, 'registration identity changed')
        plan = json.loads(path.read_text(), object_pairs_hook=unique_object)
        require(plan['model'] == model and plan.get('transport') == 'owned-stdio'
                and plan['endpoint'] is None, 'registered owned runtime identity mismatch')
        require(plan.get('generation_profile', 'nonreasoning-256') == profile,
                'registered generation profile differs')
        require(acceptance['max_completion_tokens'] == (1024 if profile == 'reasoning-1024' else 256),
                'generation profile token budget differs')
        require(profile != 'reasoning-1024' or plan['variants'] == ['source-query-operators-v4'],
                'reasoning profile requires atomic operators only')
        if profile == 'intent-first':
            from .intent_bound_reader import validate_registration
            validate_registration(plan)
            require(plan['variants'] == [NAVIGATION_INTENT_VARIANT], 'intent-first variant differs')
            require(acceptance.get('phase_profiles') == plan['phase_profiles']
                    and acceptance.get('case_timeout_seconds') == plan['case_timeout_seconds'],
                    'intent-first phase allowance differs')
        require(plan['max_retries'] == 0 and plan['repetitions'] == 1
                and plan['timeout_seconds'] == acceptance['per_request_seconds']
                and plan['sampling'] == {'temperature': 0, 'max_completion_tokens': acceptance['max_completion_tokens']}
                and plan['capture_budget_seconds'] == acceptance['global_budget_seconds'],
                'registered execution budget differs')
        rows_path = Path(plan['rows_path'])
        require(sha(rows_path) == plan['rows_sha256'], 'row identity changed')
        require(sha(Path(plan['truth_path'])) == plan['truth_sha256'], 'truth identity changed')
        rows = [json.loads(line, object_pairs_hook=unique_object)
                for line in rows_path.read_text().splitlines() if line.strip()]
        variants = plan['variants']
        require(variants and len(set(variants)) == len(variants), 'invalid variant schedule')
        cases = [row['question_id'] + ':' + variant for row in rows for variant in variants]
        require(cases and len(set(cases)) == len(cases), 'empty or duplicate schedule')
        schedules[name] = cases
        if profile == 'intent-first':
            from .intent_bound_reader import request_schedule
            request_schedules[name] = request_schedule(cases)
            require(plan.get('request_schedule') == request_schedules[name], 'registered phase request schedule differs')
    total = sum(map(len, schedules.values()))
    require(total > 0 and total == acceptance['scheduled'] == acceptance['all_strict_required'],
            'registered schedule denominator mismatch')
    require(schedules == acceptance['schedule'], 'registered exact schedule mismatch')
    if profile == 'intent-first':
        require(acceptance.get('request_schedule') == request_schedules, 'registered exact phase schedule mismatch')
    return schedules


async def run(out, expected_acceptance_sha256):
    from .stdio_completion import OwnedCompletionProcess
    started = time.monotonic()
    runtime, stage, outcome, error = None, 'validation', 'failed', None
    schedules, accounting, timings = {}, {}, {}
    context_cleanup_started = None
    save(out/'execution-started.json', {'monotonic_started': started})
    try:
        require(sha(out/'acceptance.json') == expected_acceptance_sha256, 'acceptance identity changed')
        acceptance = json.loads((out/'acceptance.json').read_text(), object_pairs_hook=unique_object)
        for field, filename in (('native_coordinator_sha256', 'native_reader_capture.py'),
                                ('worker_sha256', 'mlx_reader_worker.py'),
                                ('stdio_transport_sha256', 'stdio_completion.py'),
                                ('watchdog_sha256', 'process_deadline.py'),
                                ('acceptance_grader_sha256', 'reader_acceptance.py'),
                                ('replay_sha256', 'reader_replay.py')):
            require(sha(Path(__file__).with_name(filename)) == acceptance[field], 'runtime code identity changed: '+filename)
        ordered_path = out/'ordered-controls.json'
        require(sha(ordered_path) == acceptance['ordered_controls_sha256'], 'ordered oracle identity changed')
        require(len(json.loads(ordered_path.read_text(), object_pairs_hook=unique_object))
                == acceptance['ordered_required'] == 2, 'both ordered controls required')
        require(platform.system() == 'Darwin' and platform.machine() == 'arm64', 'native Apple Silicon only')
        manifest = ROOT/'evals/results/local-inference-startup-2026-11-27/model-bundle.json'
        require(sha(manifest) == acceptance['model_bundle_sha256'], 'model bundle identity changed')
        bundle = json.loads(manifest.read_text(), object_pairs_hook=unique_object)
        schedules = registered_schedule(out, acceptance, bundle['model'])
        require(bundle['files'], 'empty model bundle')
        for item in bundle['files']:
            path = Path(bundle['model'])/item['path']
            require(path.resolve().is_relative_to(Path(bundle['model']).resolve()), 'model file escapes bundle')
            require(path.stat().st_size == item['bytes'] and sha(path) == item['sha256'], 'model bytes changed')
        timings['validation_seconds'] = time.monotonic() - started
        command = [sys.executable, '-B', '-m', 'evals.longmemeval_v2.mlx_reader_worker', '--model', bundle['model']]
        if acceptance.get('generation_profile') == 'reasoning-1024':
            command.append('--reasoning')
        elif acceptance.get('generation_profile') == 'intent-first':
            command.append('--intent-first')
        stage = 'startup'
        startup = time.monotonic()
        with (out/'runtime.log').open('x') as log:
            runtime = OwnedCompletionProcess(command, model=bundle['model'], stderr=log)
            async with runtime:
                try:
                    timings['startup_seconds'] = time.monotonic() - startup
                    save(out/'execution-identity.json', {
                        'model_bundle_sha256': sha(manifest), 'all_model_files_rehashed': len(bundle['files']),
                        'architecture': platform.machine(), 'python': sys.version,
                        'packages': {name: importlib.metadata.version(name) for name in ('mlx', 'mlx-lm')},
                        'command': command, 'owned_worker_pid': runtime.process.pid,
                        'owned_worker_pgid': os.getpgid(runtime.process.pid), 'coordinator_pgid': os.getpgrp(),
                        'scheduled': acceptance['scheduled'], **timings,
                        'scope': 'offline native Apple Silicon; owned pipes, no LM Studio or remote inference'})
                    stage = 'capture'
                    capture_started = time.monotonic()
                    for name in schedules:
                        await capture(out/name, completion=runtime.complete)
                    timings['capture_seconds'] = time.monotonic() - capture_started
                finally:
                    context_cleanup_started = time.monotonic()
            stage = 'accounting'
            outcome = 'completed'
    except BaseException as failure:
        error = type(failure).__name__
        raise
    finally:
        cleanup_started = (time.monotonic() if context_cleanup_started is None
                           else context_cleanup_started)
        if runtime is not None:
            await runtime.close()
        timings['cleanup_seconds'] = time.monotonic() - cleanup_started
        for name, schedule in schedules.items():
            try:
                accounting[name] = audit_attempts(out/name, schedule)
            except Exception as failure:
                accounting[name] = {'complete': False, 'started': 0,
                                    'faults': [f'{type(failure).__name__}: {failure}']}
        stopped = runtime is None or runtime.returncode is not None
        cleanup_error = runtime.cleanup_error if runtime else None
        if not accounting or not all(row['complete'] for row in accounting.values()) or not stopped or cleanup_error:
            outcome = 'failed'
        save(out/'capture-terminal.json', {
            'outcome': outcome, 'stage': stage, 'error_type': error,
            'elapsed_seconds': time.monotonic() - started, **timings,
            'attempted_requests': sum(row['started'] for row in accounting.values()),
            'accounting': accounting, 'owned_runtime_stopped': stopped,
            'returncode': runtime.returncode if runtime else None, 'cleanup_error': cleanup_error,
            'cleanup_scope': 'owned worker reaped here; inherited descendants bounded by outer watchdog'})
    require(outcome == 'completed', 'capture accounting or cleanup failed')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--acceptance-sha256', required=True)
    args = parser.parse_args()
    asyncio.run(run(args.output.resolve(), args.acceptance_sha256))


if __name__ == '__main__':
    main()
