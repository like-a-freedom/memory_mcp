"""Grader-only source equivalence diagnostics; no grade or output rewriting."""
from .source_navigation import navigate


def audit_query(delivered_items, registered, executed):
    """Assess only immediate-successor target-role alternatives on observed data.

    Same operation, scope, traversal, anchor and relation identify the same
    immediate nodes independent of target role. Every observation must agree;
    collapsed UNKNOWN equality never establishes equivalent evidence.
    """
    reference = navigate(delivered_items, registered, include_observations=True)
    actual = navigate(delivered_items, executed, include_observations=True)
    differing = sorted(key for key in registered if registered[key] != executed[key])
    result = {'differing_fields': differing,
              'registered_observations': reference['observations'],
              'executed_observations': actual['observations']}
    if not differing:
        status = 'exact'
    elif (differing != ['role'] or registered['operation'] != 'successor'
          or registered['relation'] != 'immediate'):
        status = 'different_intent'
    elif (reference['observations'] != actual['observations']
          or reference['source_item_indices'] != actual['source_item_indices']):
        status = 'different_evidence'
    elif (not reference['observations']
          or any(o['state'] == 'unknown' for o in reference['observations'])):
        status = 'indeterminate'
    else:
        status = 'source_equivalent'
    return {'status': status, **result}


def audit_capture(root):
    """Verify the frozen capture first, then emit separate diagnostic findings."""
    import collections
    import json
    from pathlib import Path
    from .reader_replay import replay, sha

    verified = replay(root)
    if (not verified['runtime_ok']
            or not all(item['complete'] for item in verified['accounting'].values())):
        raise ValueError('capture runtime or request/reply accounting is incomplete')
    acceptance = json.loads((root / 'acceptance.json').read_text())
    cases = []
    for cohort in acceptance['registrations']:
        directory = root / cohort
        variant, = json.loads((directory / 'registration.json').read_text())['variants']
        outputs = json.loads((directory / 'outputs.json').read_text())[variant]
        truth = json.loads((directory / 'truth.json').read_text())['cases']
        rows = [json.loads(line) for line in (directory / 'rows.jsonl').read_text().splitlines()]
        for row in rows:
            key = row['question_id']
            grade = verified['cohorts'][cohort]['cases'][key]
            execution = outputs.get(key, {}).get('navigation_execution', {})
            findings = []
            if not grade.get('navigation_executed'):
                status = 'not_executed'
            elif execution.get('route') == 'direct':
                status = 'direct_route'
            else:
                findings = [audit_query(row['memory_context'], query, execution['query'])
                            for query in truth[key]['navigation_intent']['allowed_queries']]
                ranking = ['exact', 'source_equivalent', 'indeterminate',
                           'different_evidence', 'different_intent']
                status = min((f['status'] for f in findings), key=ranking.index)
            cases.append({'cohort': cohort, 'question_id': key, 'status': status,
                          'original_completed_correct': grade['completed_correct'],
                          'comparisons': findings})
    return {'schema': 'navigation-intent-diagnostic/v1', 'model_calls': 0,
            'acceptance_sha256': sha(root / 'acceptance.json'),
            'auditor_sha256': sha(Path(__file__)),
            'navigator_sha256': sha(Path(__file__).with_name('source_navigation.py')),
            'original_decision': verified['decision'],
            'original_strict': sum(v['completed_correct'] for v in verified['cohorts'].values()),
            'scheduled': len(cases), 'status_counts': dict(collections.Counter(c['status'] for c in cases)),
            'promotion': False, 'cases': cases}


def main():
    import argparse
    import json
    from pathlib import Path
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--capture', required=True, type=Path)
    args = parser.parse_args()
    print(json.dumps(audit_capture(args.capture), indent=2))


if __name__ == '__main__':
    main()
