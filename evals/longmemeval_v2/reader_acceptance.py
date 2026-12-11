"""Additional prospective gates; historical per-case scoring remains immutable."""
from .exact_answer_quality import exact_phrase_sequence_match


def decide(reports, previous, ordered, *, scheduled):
    cases, lost, faults = {}, [], []
    strict = 0
    for cohort, report in reports.items():
        cohort_cases = report['cases']
        if set(cases).intersection(cohort_cases):
            faults.append('duplicate case across cohorts')
        cases.update(cohort_cases)
        strict += sum(case['completed_correct'] is True for case in cohort_cases.values())
        if (report['selected'] != len(cohort_cases)
                or report['completed_correct'] != sum(case['completed_correct'] is True for case in cohort_cases.values())
                or report['source_bound'] != len(cohort_cases)
                or report['proof_covered'] != len(cohort_cases)
                or report['errors'] != 0 or report['unobserved'] != 0):
            faults.append(cohort+': incomplete evidence or report accounting')
    for cohort, report in previous.items():
        current = reports.get(cohort, {}).get('cases', {})
        for case, prior in report['cases'].items():
            if prior['completed_correct'] and not current.get(case, {}).get('completed_correct', False):
                lost.append(cohort+':'+case)
    ordered_failed = sorted(case for case, answer in ordered.items()
                            if not exact_phrase_sequence_match(cases.get(case, {}).get('answer') or '', answer))
    if len(cases) != scheduled or scheduled <= 0:
        faults.append('fixed schedule denominator mismatch')
    passed = strict == scheduled and not (lost or faults or ordered_failed)
    return {'decision': 'PASS' if passed else 'FAIL', 'scheduled': scheduled,
            'historical_strict_correct': strict, 'ordered_required': len(ordered),
            'ordered_failed': ordered_failed, 'lost': sorted(lost), 'faults': faults,
            'full_history_activation': 'ELIGIBLE' if passed else 'NOT_ACTIVATED',
            'independent_memory_benefit': None}
