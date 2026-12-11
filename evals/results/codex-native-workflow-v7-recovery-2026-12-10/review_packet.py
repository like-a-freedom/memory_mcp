"""Make blinded semantic-review packets without changing capture artifacts."""
import argparse
import hashlib
import json
from pathlib import Path
import secrets
import random


FIELDS = frozenset({
    'status', 'result', 'content', 'quote', 'source_quote', 'statement',
    'source_id', 'source_type', 'source_episode', 'episode_id', 'fact_id',
    'provenance', 'evidence_kind', 'episode_fallback', 'fact_evidence_omitted',
    'facts', 'entities', 'links', 'entity_id', 'canonical_name', 'type',
    'resolved_subjects', 'matched_name', 'aliases',
    'reconciliation', 'claims_projected', 'active_relations', 'reason_codes',
    'citation_context', 'citation_context_exact',
    'citation_context_covers_entire_source', 'citation_context_offset',
    'citation_context_returned_chars', 'citation_context_total_chars',
    'citation_context_next_offset', 'quote_verified', 'quote_supplied',
    'quote_contained_in_window', 'quote_anchored', 't_ref', 't_ingested',
    't_valid', 't_invalid', 'valid_at', 'known_at', 'known_revision',
    'context', 'snapshot', 'completeness', 'partial_reasons',
    'omitted_channels', 'candidate_scan_truncated',
})


def project(value):
    if isinstance(value, dict):
        return {key: project(item) for key, item in value.items() if key in FIELDS}
    if isinstance(value, list):
        return [project(item) for item in value]
    return value


def delivered_evidence(trace):
    evidence = []
    for event in trace:
        request = event['request']
        if request.get('action') in {'read_reference', 'describe_tool'}:
            continue
        response = event['response']
        if isinstance(response, dict) and 'stdout' in response:
            try:
                response = json.loads(response['stdout'])
            except (TypeError, ValueError):
                continue
        if not isinstance(response, dict) or 'result' not in response:
            continue
        observed = project(response)
        if observed:
            evidence.append(observed)
    return evidence


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('capture', type=Path)
    parser.add_argument('packet', type=Path)
    parser.add_argument('private_map', type=Path)
    args = parser.parse_args()
    registration = json.loads((args.capture / 'registration.json').read_text())
    grouped = {}
    scenario_inputs = {}
    identities = []
    rng = random.SystemRandom()
    for trial_path in sorted(args.capture.glob('*/*/trial.json')):
        trial = json.loads(trial_path.read_text())
        case = next(case for case in registration['plans'][trial['block']]['cases']
                    if case['id'] == trial['case_id'] and case['skill'] == trial['skill'])
        trace_path = trial_path.with_name('trace.json')
        trace = json.loads(trace_path.read_text()) if trace_path.is_file() else []
        opaque = secrets.token_hex(12)
        # Completion is the capture's registered delivery channel, not an
        # intermediate agent message observed in the event stream.
        answer = trial.get('answer') if trial['terminal'] == 'answered' else None
        if scenario_inputs.setdefault(case['prompt'], case['fixture']) != case['fixture']:
            raise ValueError('Scenario inputs differ for the same task prompt')
        grouped.setdefault(case['prompt'], []).append({
            'response_id': opaque,
            'answer': answer,
            'delivered_memory_evidence': delivered_evidence(trace),
        })
        identities.append({
            'response_id': opaque,
            'trial_path': str(trial_path.resolve()),
            'trial_sha256': hashlib.sha256(trial_path.read_bytes()).hexdigest(),
            'trace_sha256': hashlib.sha256(trace_path.read_bytes()).hexdigest()
                            if trace_path.is_file() else None,
        })
    groups = []
    for prompt, responses in grouped.items():
        rng.shuffle(responses)
        groups.append({'task': prompt, 'scenario_inputs': scenario_inputs[prompt], 'responses': responses})
    rng.shuffle(groups)
    packet = {'review_schema': 'memory-semantic-review/v1', 'tasks': groups}
    with args.packet.open('x') as file:
        json.dump(packet, file, indent=2, ensure_ascii=False)
        file.write('\n')
    private = {'packet_sha256': hashlib.sha256(args.packet.read_bytes()).hexdigest(),
               'capture': str(args.capture.resolve()), 'responses': identities}
    with args.private_map.open('x') as file:
        json.dump(private, file, indent=2)
        file.write('\n')
    args.private_map.chmod(0o600)
    print(f'Created {len(groups)} task groups, {len(identities)} anonymous responses')


if __name__ == '__main__':
    main()
