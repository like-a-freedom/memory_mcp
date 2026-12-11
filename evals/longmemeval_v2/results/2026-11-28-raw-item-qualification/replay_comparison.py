"""Reproduce raw-item grades and reject candidate without model/server calls."""

def require(condition, message):
    if not condition:
        raise ValueError(message)
import hashlib, json, math, statistics, sys, types
from pathlib import Path
ROOT = Path(__file__).resolve().parents[4]
sys.path.insert(0, str(ROOT))
OUT = Path(__file__).resolve().parent
OLD = OUT.parent / '2026-11-27-source-item-qualification'
sha = lambda p: hashlib.sha256(p.read_bytes()).hexdigest()

def records(p):
    return [json.loads(l) for l in p.read_text().splitlines() if l]

def archived_protocol(plan):
    names = {'runner_sha256': 'reader_protocol.py', 'attempt_recorder_sha256': 'inference_attempts.py', 'source_reference_sha256': 'source_references.py', 'answer_matcher_sha256': 'exact_answer_quality.py'}
    for field, name in names.items():
        require(sha(OUT / (name + '.source')) == plan[field], 'archived replay integrity mismatch')
    package_name = '_frozen_raw_reader_' + plan['runner_sha256'][:16]
    package = types.ModuleType(package_name)
    package.__path__ = []
    sys.modules[package_name] = package
    transport = types.ModuleType(package_name + '.scored_coverage')

    def no_capture(*args, **kwargs):
        raise RuntimeError('capture is disabled during archived replay')
    transport.loopback_endpoint = no_capture
    sys.modules[transport.__name__] = transport
    for name in ['exact_answer_quality', 'inference_attempts', 'source_references', 'reader_protocol']:
        path = OUT / (name + '.py.source')
        module = types.ModuleType(package_name + '.' + name)
        module.__file__ = str(path)
        module.__package__ = package_name
        sys.modules[module.__name__] = module
        exec(compile(path.read_text(), str(path), 'exec'), module.__dict__)
    return sys.modules[package_name + '.reader_protocol']

def result():
    acceptance = json.loads((OUT / 'acceptance.json').read_text())
    comparisons = {}
    attempts = []
    prior_attempts = []
    for cohort, digest in acceptance['registrations'].items():
        root = OUT / cohort
        require(sha(root / 'registration.json') == digest, 'archived replay integrity mismatch')
        plan = json.loads((root / 'registration.json').read_text())
        variant = plan['variants'][0]
        for name, d in [('rows.jsonl', 'rows_sha256'), ('truth.json', 'truth_sha256')]:
            require(sha(root / name) == plan[d], 'archived replay integrity mismatch')
        modules = {'runner_sha256': 'reader_protocol.py', 'attempt_recorder_sha256': 'inference_attempts.py', 'source_reference_sha256': 'source_references.py', 'answer_matcher_sha256': 'exact_answer_quality.py'}
        for field, name in modules.items():
            require(sha(OUT / (name + '.source')) == plan[field], 'archived replay integrity mismatch')
        protocol = archived_protocol(plan)
        read_rows, protocol_messages, summarize = (protocol.read_rows, protocol.protocol_messages, protocol.summarize)
        rows = read_rows(root / 'rows.jsonl')
        truth = json.loads((root / 'truth.json').read_text())['cases']
        outputs = json.loads((root / 'outputs.json').read_text())[variant]
        require(json.loads((root / 'prompts.json').read_text()) == {r['question_id']: {variant: protocol_messages(r, variant)} for r in rows}, 'archived replay integrity mismatch')
        report = json.loads((root / 'report.json').read_text())['variants'][variant]
        require(report == summarize(rows, truth, outputs, variant), 'archived replay integrity mismatch')
        events = records(root / 'inference-events.jsonl')
        terminals = records(root / 'inference-attempts.jsonl')
        starts = [e['request_id'] for e in events if e['event'] == 'attempt_started']
        ends = [e['request_id'] for e in terminals]
        require(len(starts) == len(set(starts)) == len(rows), 'archived replay integrity mismatch')
        require(set(starts) == set(ends), 'archived replay integrity mismatch')
        require(len(ends) == len(set(ends)), 'archived replay integrity mismatch')
        scheduled = {r['question_id'] + ':' + variant for r in rows}
        require({r['question_id'] for r in terminals} == scheduled, 'archived replay integrity mismatch')
        require(all((r['role'] == 'reader' and r['attempt'] == 1 and (r['logical_id'] == 'reader:' + r['question_id'] + ':1') and (r['request_id'] == r['logical_id'] + ':1') for r in terminals)), 'archived replay integrity mismatch')
        attempts += terminals
        old_report = OLD / cohort / 'report.json'
        require(sha(old_report) == acceptance['previous_reports'][cohort], 'archived replay integrity mismatch')
        previous = json.loads(old_report.read_text())['variants']['source-item-final-first']
        require(set(previous['cases']) == set(report['cases']), 'archived replay integrity mismatch')
        prior_attempts += [e for e in records(OLD / cohort / 'inference-attempts.jsonl') if ':source-item-final-first:' in e['logical_id']]
        lost = [k for k, c in report['cases'].items() if previous['cases'][k]['completed_correct'] and (not c['completed_correct'])]
        gained = [k for k, c in report['cases'].items() if not previous['cases'][k]['completed_correct'] and c['completed_correct']]
        comparisons[cohort] = {'selected': report['selected'], 'previous_correct': previous['completed_correct'], 'raw_correct': report['completed_correct'], 'source_bound': report['source_bound'], 'proof_covered': report['proof_covered'], 'faults': report['errors'], 'lost': lost, 'gained': gained}

    def cost(rows):
        values = sorted((r['elapsed_seconds'] for r in rows))
        return {'requests': len(values), 'median_seconds': statistics.median(values), 'p95_seconds_nearest_rank': values[math.ceil(0.95 * len(values)) - 1], 'max_seconds': max(values)}
    total = sum((c['raw_correct'] for c in comparisons.values()))
    lost = sum((len(c['lost']) for c in comparisons.values()))
    passed = total == acceptance['all_strict_required'] and lost == 0
    return {'schema': 'raw-item-comparison/v1', 'cohorts': comparisons, 'strict_correct': total, 'scheduled': 56, 'started': len(attempts), 'terminal': len(attempts), 'retries': sum((r['attempt'] > 1 for r in attempts)), 'runtime_launches': 2, 'startup_failures': 1, 'startup_failure_receipt_sha256': sha(OUT / 'startup-sandbox-failure/capture-terminal.json'), 'cost': {'raw': cost(attempts), 'previous_whole_item': cost(prior_attempts), 'interpretation': 'descriptive nonconcurrent, native retrieval overlapped; different prompts/cache; no speed or causal claim'}, 'decision': 'PASS' if passed else 'FAIL', 'full_history_activation': 'NOT_ACTIVATED' if not passed else 'ELIGIBLE', 'full_history_new_calls': 0, 'general_memory_benefit_claim': None, 'known_scope_ambiguity': 'graph-opaque-repeat old UNKNOWN label and failure retained, not declared proven memory defect'}
if __name__ == '__main__':
    value = result()
    path = OUT / 'comparison.json'
    if path.exists():
        require(json.loads(path.read_text()) == value, 'archived replay integrity mismatch')
        print('raw reader grades,56 starts/terminals and comparison verified')
    else:
        path.write_text(json.dumps(value, indent=2) + '\n')
        print(json.dumps(value, indent=2))
