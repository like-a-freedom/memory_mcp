"""Deterministic source-backed recall grading, independent of NER inventories.

This is an evidence-availability check, not an autonomous reader-answer score.
"""
import argparse
import json
from pathlib import Path
import statistics


def grade(registration, rows):
    profiles = registration['source_types']
    sources = registration['sources'] + registration['distractors']
    queries = registration['queries']
    indices = registration.get('query_source_indices', list(range(len(queries))))
    if (not profiles or len(set(profiles)) != len(profiles) or not queries
            or len(indices) != len(queries)
            or any(type(i) is not int or not 0 <= i < len(registration['sources']) for i in indices)):
        raise ValueError('invalid independent outcome registration')
    if not rows or rows[0] != {'event': 'scheduled', 'registration': registration}:
        raise ValueError('missing or mismatched schedule')
    expected = {(p, i) for p in profiles for i in range(len(queries))}
    source_keys = {(p, i) for p in profiles for i in range(len(sources))}
    episodes, started, terminal = {}, set(), {}
    for row in rows[1:]:
        key = (row.get('source_type'), row.get('index'))
        event = row.get('event')
        if event == 'source':
            if key not in source_keys or key in episodes or not isinstance(row.get('episode'), str) or not row['episode']:
                raise ValueError('invalid/duplicate source observation')
            if any(p == key[0] and episode == row['episode'] for (p, _), episode in episodes.items()):
                raise ValueError('different sources share one episode')
            episodes[key] = row['episode']
        elif event == 'started':
            if key not in expected or key in started:
                raise ValueError('unknown/duplicate trial start')
            if (key[0], indices[key[1]]) not in episodes:
                raise ValueError('trial starts before its source is ingested')
            started.add(key)
        elif event == 'terminal':
            if key not in started or key in terminal:
                raise ValueError('unstarted/duplicate terminal')
            terminal[key] = row
        else:
            raise ValueError('unknown journal event')
    outcomes = []
    latencies = []
    for profile in profiles:
        source_by_episode = {episodes[(profile, i)]: source for i, source in enumerate(sources) if (profile, i) in episodes}
        fixture_complete = all((profile, i) in episodes for i in range(len(sources)))
        for i, query in enumerate(queries):
            row = terminal.get((profile, i))
            item = {'source_type': profile, 'query_index': i, 'query': query}
            if not fixture_complete or row is None or row.get('observed', {}).get('status') != 'completed':
                outcomes.append(dict(item, status='invalid', reason='missing or failed public call'))
                continue
            if row.get('expected_episode') != episodes[(profile, indices[i])]:
                raise ValueError('trial/source binding does not match ingestion')
            observed = row['observed'].get('items')
            if not isinstance(observed, list) or any(
                    not isinstance(v, dict) or not isinstance(v.get('source_episode'), str)
                    or not isinstance(v.get('quote'), str) for v in observed):
                outcomes.append(dict(item, status='invalid', reason='malformed public reply'))
                continue
            # Every delivered quote must actually occur in its own source.
            grounded = all(isinstance(v, dict) and isinstance(v.get('quote'), str)
                           and bool(v['quote'])
                           and v['source_episode'] in source_by_episode
                           and v['quote'] in source_by_episode[v['source_episode']]
                           for v in observed)
            expected_source = registration['sources'][indices[i]]
            supported = any(v.get('source_episode') == episodes[(profile, indices[i])]
                            and isinstance(v.get('quote'), str)
                            and expected_source in v['quote'] for v in observed if isinstance(v, dict))
            status = 'passed' if supported and grounded else 'quality_failed'
            outcomes.append(dict(item, status=status, required_evidence=supported,
                                 all_quotes_grounded=grounded, returned_items=len(observed)))
            elapsed = row.get('elapsed_ms')
            if isinstance(elapsed, (int, float)) and 0 <= elapsed < float('inf'):
                latencies.append(elapsed)
    return {'scheduled': len(expected), 'families': len(set(indices)),
            'passed': sum(r['status'] == 'passed' for r in outcomes),
            'quality_failed': sum(r['status'] == 'quality_failed' for r in outcomes),
            'invalid': sum(r['status'] == 'invalid' for r in outcomes),
            'recall_ms_median': statistics.median(latencies) if latencies else None,
            'recall_ms_max': max(latencies) if latencies else None,
            'outcomes': outcomes}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('registration', type=Path)
    parser.add_argument('journal', type=Path)
    args = parser.parse_args()
    registration = json.loads(args.registration.read_text())
    rows = [json.loads(line) for line in args.journal.read_text().splitlines()]
    result = grade(registration, rows)
    print(json.dumps(result, ensure_ascii=False, indent=2, allow_nan=False))
    return int(result['passed'] != result['scheduled'])


if __name__ == '__main__':
    raise SystemExit(main())
