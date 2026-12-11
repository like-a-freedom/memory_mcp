"""Offline cross-check of scheduled trials, exact requests and delivered responses."""
from collections import Counter
import hashlib
import json
from pathlib import Path
from evals.paired.codex_events import classify_events
from evals.paired.memory_quality_diagnostic import project_tool_result
from evals.paired.skill_workflow import grade_observed, read_json
from .run import scheduled, trial_catalog

OUT = Path(__file__).resolve().parent
ROOT = OUT.parents[2]


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def require(value, message):
    if not value:
        raise ValueError(message)


def verify_calls(directory, trace, events):
    calls = [e['item'] for e in events if e['type']=='item.completed' and
             e['item']['type']=='mcp_tool_call' and e['item']['server']=='eval']
    raw_file = directory/'mcp.jsonl'
    raw = [json.loads(line) for line in raw_file.read_text().splitlines()] if raw_file.exists() else []
    # Fixture setup is journaled before participant calls. Consume matches in
    # order; one recorded product response cannot validate two actor requests.
    position = 0
    applied = []
    for c in calls:
        if c.get('error'):
            # Bridge rejection before dispatch cannot demonstrate a successful tool action.
            continue
        name, args = c['tool'], c['arguments']
        request = ({'action':'call','name':name,'arguments':args}
                   if name.startswith('mcp__memory__') else {'action':name, **args})
        response = json.loads(c['result']['content'][0]['text'])
        applied.append({'request':request,'response':response})
        if request['action'] != 'call':
            continue
        params = {'name':name.removeprefix('mcp__memory__'),'arguments':args}
        while position < len(raw):
            record = raw[position]
            position += 1
            if record['request']['method'] != 'tools/call' or record['request']['params'] != params:
                continue
            envelope = record['response']
            if 'error' in envelope:
                matched = response.get('mcp_response') == envelope
            else:
                value = project_tool_result(envelope['result'])
                matched = (response.get('status')=='error' and response.get('result')==value
                           if envelope['result'].get('isError') else response==value)
            if matched:
                break
        else:
            raise ValueError(f'{directory.name}: missing raw source for delivered {name}')
    require(applied == trace, f'{directory.name}: host trace and actor events differ')
    return len(calls), sum(bool(c.get('error')) for c in calls)


def main():
    reg = read_json(OUT/'registration.json')
    for file, digest in reg['source_hashes'].items():
        require(sha(ROOT/file)==digest, 'source hash differs: '+file)
    plans = {b:reg['plans'][b] for b in ('regression','fresh')}
    rows = read_json(OUT/'summary.json')['rows']
    schedule = list(scheduled(plans))
    require(len(schedule)==len(rows)==len(set(r['identity'] for r in rows))==24, 'incomplete schedule')
    audited = []
    for (block, plan, case, arm, ident), row in zip(schedule, rows, strict=True):
        directory = OUT/block/ident
        require(sha(Path(plan['binary']))==reg['binary_sha256']==plan['binary_sha256'], 'binary hash differs')
        require(read_json(OUT/'plans'/block/'frozen-plan.json')==plan, 'registered plan differs')
        require(read_json(directory/'trial.json')==row, 'trial and summary disagree: '+ident)
        require((row['block'],row['identity'],row['case_id'],row['skill'],row['arm'])==
                (block,ident,case['id'],case['skill'],arm), 'trial identity mismatch')
        req = read_json(directory/'request.json')
        require(hashlib.sha256(req['prompt'].encode()).hexdigest()==reg['prompt_sha256'][ident], 'prompt drift: '+ident)
        trace = read_json(directory/'trace.json') if (directory/'trace.json').is_file() else []
        events = [json.loads(s) for s in (directory/'events.jsonl').read_text().splitlines()]
        classified = classify_events(events, allowed_tools=trial_catalog(directory, case['skill']))
        require(all(row[k]==v for k,v in classified.items()), 'event classification differs: '+ident)
        n, refused = verify_calls(directory, trace, events)
        require(len(trace)<=reg['max_host_actions'], 'dispatched action budget exceeded: '+ident)
        expected = grade_observed(case, dict(terminal=row['terminal'],answer=row['answer']), trace)
        require(row['grade']==expected, 'operation grade differs: '+ident)
        require(row['within_word_budget']==(bool(row['answer']) and len(row['answer'].split())<=60), 'word count differs')
        require(row['usage']==[e.get('usage') for e in events if e['type']=='turn.completed'], 'usage differs')
        if row['terminal']=='answered':
            require(row['returncode']==0 and row['answer'], 'unsupported completion: '+ident)
            messages = [e['item']['text'] for e in events if e['type']=='item.completed'
                        and e['item']['type']=='agent_message']
            require(messages and row['answer'] in (messages[-1], messages[-1]+'\n'),
                    'final answer differs from recorded actor message: '+ident)
        elif row['terminal']=='case_deadline':
            require(row['elapsed_seconds']>=reg['case_seconds'], 'early deadline: '+ident)
        else:
            require(row['terminal']=='client_error', 'unrecognized terminal')
        audited.append(dict(identity=ident, terminal=row['terminal'], calls=n, bridge_errors=refused,
                            trial_sha256=sha(directory/'trial.json'), events_sha256=sha(directory/'events.jsonl'),
                            outside_host_actions=len(row['outside_host_events']),
                            client_diagnostics=len(row['client_diagnostics'])))
    report=dict(scheduled=24,observed=len(rows),terminals=dict(Counter(r['terminal'] for r in rows)),
                outside_host_actions=sum(r['outside_host_actions'] for r in audited),
                bridge_errors=sum(r['bridge_errors'] for r in audited),
                conditions_with_client_diagnostics=sum(bool(r['client_diagnostics']) for r in audited),
                invalid_build_samples=sum(bool(r['build_activity_after']['blocking']) for r in rows),
                rows=audited)
    (OUT/'receipt-audit.json').write_text(json.dumps(report,indent=2)+'\n')
    print({k:v for k,v in report.items() if k!='rows'})


if __name__ == '__main__':
    main()
