"""Reproduce this single failure-enriched exposed development registration."""
import hashlib
import json
from pathlib import Path
import shutil

from evals.longmemeval_v2.reader_protocol import freeze
from evals.longmemeval_v2.intent_bound_reader import phase_profiles

ROOT = Path(__file__).resolve().parents[4]
OUT = Path(__file__).resolve().parent
OLD = OUT.parent / '2026-11-28-navigation-relations-qualification'
VARIANT = 'source-query-intent-v5'
SELECTED = {
    'shared': ['heterogeneous-positive', 'ledger-consistent-repeat', 'clipped-terminal-unknown',
               'graph-role-selection', 'range-count', 'range-role',
               'button-count-mixed', 'middle-positive'],
    'fresh': ['item-v3-opaque', 'item-v3-unicode'],
    'traversal': ['traversal-v1-sibling-membership', 'traversal-v1-recursive-membership'],
}
COHORTS = {'shared': 'shared40', 'fresh': 'fresh16', 'traversal': 'traversal12'}
sha = lambda path: hashlib.sha256(path.read_bytes()).hexdigest()


def save(path, value):
    with path.open('x') as stream:
        json.dump(value, stream, indent=2)
        stream.write('\n')


def main():
    previous = json.loads((OLD/'acceptance.json').read_text())
    model = json.loads((OLD/'shared40/registration.json').read_text())['model']
    registrations, schedules, comparisons = {}, {}, {}
    for cohort, keys in SELECTED.items():
        old = OLD / COHORTS[cohort]
        rows = {row['question_id']: row for row in
                (json.loads(line) for line in (old/'rows.jsonl').read_text().splitlines())}
        truth = json.loads((old/'truth.json').read_text())
        inputs = OUT/'inputs'/cohort
        inputs.mkdir(parents=True, exist_ok=False)
        with (inputs/'rows.jsonl').open('x') as stream:
            for key in keys:
                stream.write(json.dumps(rows[key], ensure_ascii=True)+'\n')
        save(inputs/'truth.json', {**truth, 'cases': {key: truth['cases'][key] for key in keys}})
        freeze(OUT/cohort, inputs/'rows.jsonl', inputs/'truth.json', model, None,
               variants=[VARIANT], transport='owned-stdio', generation_profile='intent-first')
        for name in ('rows.jsonl', 'truth.json'):
            shutil.copyfile(inputs/name, OUT/cohort/name)
        registrations[cohort] = sha(OUT/cohort/'registration.json')
        schedules[cohort] = [key+':'+VARIANT for key in keys]
        old_report = json.loads((old/'report.json').read_text())['variants']['source-query-relations-v3']
        comparisons[cohort] = {key: old_report['cases'][key]['completed_correct'] for key in keys}
    shutil.copyfile(OLD/'ordered-controls.json', OUT/'ordered-controls.json')
    modules = ROOT/'evals/longmemeval_v2'
    archives = {}
    for name in dict.fromkeys((*previous['archives'], 'navigation_operators.py', 'question_intent.py', 'intent_bound_reader.py')):
        shutil.copyfile(modules/name, OUT/(name+'.source'))
        archives[name] = sha(OUT/(name+'.source'))
    save(OUT/'previous-v3-case-status.json', comparisons)
    acceptance = {
        'schema': 'intent-first-development-pilot/v5',
        'generation_profile': 'intent-first', 'phase_profiles': phase_profiles(), 'case_timeout_seconds': 60,
        'request_schedule': {name: json.loads((OUT/name/'registration.json').read_text())['request_schedule'] for name in registrations},
        'qualification_scope': 'failure-enriched-exposed-development-pilot',
        'registrations': registrations, 'schedule': schedules, 'scheduled': 12,
        'all_strict_required': 12, 'ordered_required': 2,
        'ordered_controls_sha256': sha(OUT/'ordered-controls.json'),
        'archives': archives, 'model_bundle_sha256': previous['model_bundle_sha256'],
        'per_request_seconds': 60, 'max_completion_tokens': 256,
        'max_retries': 0, 'global_budget_seconds': 1800, 'outer_deadline_seconds': 600,
        'previous_reports': {}, 'previous_v3_status_sha256': sha(OUT/'previous-v3-case-status.json'),
        'full_history_activation': 'NEVER from this pilot; independent full68 strict/no-loss qualification still required',
        'pilot_gate': '12/12 strict and source/proof, zero faults, complete journal and runtime; else stop',
        'selection': '8 v3 failures covering envelope, target role, relation and traversal +4 prior successes (count, between, both ordered controls); not population accuracy',
        'scope': 'one offline Apple Silicon capture; same12 exposed questions/sources/gold/model; selector1024 thinking plus binder256 nonthinking; shared60s/case and600s outer; no retries, budget extension or selection of best output; not causal speed or independent quality estimate',
    }
    for field, name in (
        ('native_coordinator_sha256','native_reader_capture.py'), ('worker_sha256','mlx_reader_worker.py'),
        ('stdio_transport_sha256','stdio_completion.py'), ('watchdog_sha256','process_deadline.py'),
        ('acceptance_grader_sha256','reader_acceptance.py'), ('replay_sha256','reader_replay.py')):
        acceptance[field] = archives[name]
    save(OUT/'acceptance.json', acceptance)
    print(sha(OUT/'acceptance.json'))


if __name__ == '__main__':
    main()
