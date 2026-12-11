"""One registered reasoning-profile diagnostic, not a reader qualification."""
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
import types

ROOT = Path(__file__).resolve().parent
REPO = ROOT.parents[3]
sys.path.insert(0, str(REPO))
MODULES = REPO/'evals/longmemeval_v2'
OLD = ROOT.parent/'2026-11-28-atomic-operator-pilot-native'


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def require(condition, message):
    if not condition:
        raise ValueError(message)


def save(path, data):
    with path.open('x') as stream:
        json.dump(data, stream, indent=2)
        stream.write('\n')


def freeze():
    from evals.longmemeval_v2.question_intent import intent_messages
    from evals.longmemeval_v2.navigation_operators import OPERATORS
    tasks = []
    for cohort in ('shared','fresh','traversal'):
        rows = list(map(json.loads, (OLD/cohort/'rows.jsonl').read_text().splitlines()))
        truth = json.loads((OLD/cohort/'truth.json').read_text())['cases']
        for row in rows:
            pairs = []
            for query in truth[row['question_id']]['navigation_intent']['allowed_queries']:
                for operator, shape in OPERATORS.items():
                    if shape == (query['operation'],query['role'],query['relation']):
                        pair={'operator':operator,'traversal':query['traversal']}
                        if pair not in pairs:
                            pairs.append(pair)
            require(pairs, 'unexpressible original intent')
            tasks.append({'id':cohort+':'+row['question_id'], 'question':row['question_text'],
                          'messages':intent_messages(row['question_text']), 'allowed_operators': sorted({p['operator'] for p in pairs})})
    for task in tasks:
        if task['id'] == 'shared:clipped-terminal-unknown':
            task['allowed_operators'] = ['adjacent_node']
        elif task['id'] == 'shared:middle-positive':
            task['allowed_operators'] = ['between_nodes']
    require(len(tasks)==12 and len({t['id'] for t in tasks})==12, 'fixed12 required')
    require(tasks == json.loads((OLD.parent/'2026-11-28-question-operator-diagnostic/tasks.json').read_text()), 'original reviewed tasks or prompt changed')
    save(ROOT/'tasks.json', tasks)
    old=json.loads((OLD/'acceptance.json').read_text())
    archive_names=['exact_answer_quality.py','source_references.py','navigation_operators.py','question_intent.py',
                   'inference_attempts.py','stdio_completion.py','mlx_reader_worker.py','process_deadline.py',
                   'native_reader_capture.py','reader_protocol.py']
    archives={}
    for name in archive_names:
        data=(MODULES/name).read_bytes();(ROOT/(name+'.source')).write_bytes(data)
        archives[name]=sha(ROOT/(name+'.source'))
    save(ROOT/'registration.json', {'schema':'reasoning-operator-diagnostic/v1','enable_thinking':True,'reasoning_protocol':'prompt-opens-think; exactly-one-generated-close/v1','scheduled':12,
         'tasks_sha256':sha(ROOT/'tasks.json'),'archives':archives,'driver_sha256':sha(Path(__file__)),
         'model_bundle_sha256':old['model_bundle_sha256'],
         'versions':{'python':platform.python_version(),
                     'mlx':importlib.metadata.version('mlx'),
                     'mlx-lm':importlib.metadata.version('mlx-lm')},
         'temperature':0,'max_completion_tokens':1024,
         'per_request_seconds':60,'max_retries':0,'outer_deadline_seconds':600,'cleanup_grace_seconds':5,'required_correct':12,
         'source_capture_acceptance_sha256':sha(OLD/'acceptance.json'),
         'scope':'Exposed12 identical question/prompt/gold controls; reasoning-enabled1024-token profile versus historical nonreasoning256. No source/query binding/answer/proof/C1/C2 qualification, causal speed or population accuracy claim.'})
    print(sha(ROOT/'registration.json'))


def inputs(expected):
    require(sha(ROOT/'registration.json')==expected, 'registration changed')
    registration=json.loads((ROOT/'registration.json').read_text())
    require(sha(ROOT/'tasks.json')==registration['tasks_sha256'], 'tasks changed')
    require(sha(Path(__file__))==registration['driver_sha256'], 'driver changed')
    for name,digest in registration['archives'].items():
        require(sha(ROOT/(name+'.source'))==digest, 'archive changed: '+name)
    tasks=json.loads((ROOT/'tasks.json').read_text())
    require(len(tasks)==registration['scheduled']==12 and len({t['id'] for t in tasks})==12,'schedule changed')
    return registration,tasks


async def run(expected):
    from evals.longmemeval_v2.inference_attempts import AttemptRecorder, completion_body
    from evals.longmemeval_v2.stdio_completion import OwnedCompletionProcess
    from evals.longmemeval_v2.native_reader_capture import sha as file_sha
    registration,tasks=inputs(expected)
    require(registration['versions']=={'python':platform.python_version(),
        'mlx':importlib.metadata.version('mlx'), 'mlx-lm':importlib.metadata.version('mlx-lm')},
        'native inference runtime drift')
    for name,digest in registration['archives'].items():
        require(sha(MODULES/name)==digest, 'live module changed: '+name)
    require(platform.system()=='Darwin' and platform.machine()=='arm64','native Apple Silicon required')
    manifest=REPO/'evals/results/local-inference-startup-2026-11-27/model-bundle.json'
    require(sha(manifest)==registration['model_bundle_sha256'],'model bundle changed')
    bundle=json.loads(manifest.read_text());model=bundle['model']
    save(ROOT/'started.json', {'registration_sha256':expected,'scheduled':12})
    started=time.monotonic();runtime=None;outputs={};error=None;cleanup_started=None;shutdown_requested=False
    try:
        for item in bundle['files']:
            p=Path(model)/item['path']
            require(p.resolve().is_relative_to(Path(model).resolve()) and p.stat().st_size==item['bytes']
                    and file_sha(p)==item['sha256'],'model bytes changed')
        with (ROOT/'runtime.log').open('x') as log:
            runtime=OwnedCompletionProcess([sys.executable,'-B','-m','evals.longmemeval_v2.mlx_reader_worker',
                                            '--model',model,'--reasoning'],model=model,stderr=log)
            async with runtime:
                save(ROOT/'runtime-identity.json', {'model':model,'worker_pid':runtime.process.pid,
                     'worker_pgid':os.getpgid(runtime.process.pid),'coordinator_pgid':os.getpgrp(),
                     'architecture':platform.machine(),'python':sys.version,'source_input':False})
                recorder=AttemptRecorder(ROOT,max_retries=0,timeout_seconds=60)
                try:
                    for task in tasks:
                        try:
                            response=await recorder.call_async(task['id'],'reader',lambda:runtime.complete(
                                model=model,messages=task['messages'],temperature=0,max_completion_tokens=1024,
                                timeout=60,extra_body={'chat_template_kwargs':{'enable_thinking':True}}))
                            body=completion_body(response)
                            outputs[task['id']]={'response_raw':body['choices'][0]['message']['content'],
                                                'finish_reason':body['choices'][0].get('finish_reason'),
                                                'usage':body.get('usage')}
                        except Exception as failure:
                            outputs[task['id']]={'error':type(failure).__name__}
                        (ROOT/'outputs.json').write_text(json.dumps(outputs,indent=2)+'\n')
                finally:
                    shutdown_requested=runtime.returncode is None
                    cleanup_started=time.monotonic()
    except BaseException as failure:
        error=type(failure).__name__
        raise
    finally:
        if runtime is not None:
            await runtime.close()
        save(ROOT/'capture-terminal.json', {'elapsed_seconds':time.monotonic()-started,
             'error_type':error,'shutdown_requested':shutdown_requested,'owned_runtime_stopped':runtime is None or runtime.returncode is not None,
             'cleanup_error':runtime.cleanup_error if runtime else None,
             'returncode':runtime.returncode if runtime else None,
             'cleanup_seconds':None if cleanup_started is None else time.monotonic()-cleanup_started,
             'captured_outputs':len(outputs)})


def replay(expected):
    registration,tasks=inputs(expected)
    # Only frozen stdlib classifier dependencies; no model/runtime imports.
    package_name='_question_intent_replay';package=types.ModuleType(package_name);package.__path__=[]
    sys.modules[package_name]=package
    for name in ('exact_answer_quality.py','source_references.py','navigation_operators.py','question_intent.py'):
        module=types.ModuleType(package_name+'.'+name[:-3]);module.__package__=package_name
        sys.modules[module.__name__]=module
        exec(compile((ROOT/(name+'.source')).read_text(),name,'exec'),module.__dict__)
    classify=module.classify_reasoned_selection
    outputs=json.loads((ROOT/'outputs.json').read_text())
    require(set(outputs)<={t['id'] for t in tasks},'unexpected output identity')
    # Exact single-request journal, all three mirrors and actual retained reply hashes.
    logs={}
    for filename,event in (('inference-events.jsonl','attempt_started'),('inference-events.jsonl','attempt_finished'),
                            ('inference-attempts.jsonl',None)):
        rows=[r for r in map(json.loads,(ROOT/filename).read_text().splitlines())
              if event is None or r.get('event')==event]
        require(len(rows)==12 and len({r['request_id'] for r in rows})==12,'incomplete/duplicate journal')
        logs[event or 'terminal']={r['question_id']:r for r in rows}
        require(set(logs[event or 'terminal'])=={t['id'] for t in tasks},'foreign journal identity')
    for task in tasks:
        key=task['id'];terminal=logs['terminal'][key];finish=logs['attempt_finished'][key];start=logs['attempt_started'][key]
        require(all(r['request_id']=='reader:'+key+':1:1' and r['logical_id']=='reader:'+key+':1'
                    and r['role']=='reader' and r['attempt']==1 for r in (terminal,finish,start)), 'wrong journal request')
        require(module.attempt_qualified(registration,terminal,finish,outputs.get(key,{})), 'attempt resources/reply/mirrors disagree')
    cases={t['id']:classify(t['allowed_operators'],outputs.get(t['id'])) for t in tasks}
    terminal=json.loads((ROOT/'capture-terminal.json').read_text());process=json.loads((ROOT/'process-terminal.json').read_text())
    runtime_ok=module.runtime_qualified(registration,terminal,process)
    correct=sum(c['intent_correct'] for c in cases.values());faults=sum(r['outcome']!='success' for r in logs['terminal'].values())
    result={'schema':'reasoning-operator-result/v1','scheduled':12,'correct':correct,'cases':cases,
            'inference_faults':faults,'runtime_ok':runtime_ok,'outer_seconds':process['elapsed_seconds'],
            'request_seconds':[r['elapsed_seconds'] for r in logs['terminal'].values()],
            'usage':[r.get('usage') for r in logs['terminal'].values()],
            'decision':'REASONING_OPERATOR_DIAGNOSTIC_PASS' if correct==12 and not faults and runtime_ok else 'FAIL',
            'full_history_activation':'NOT_ACTIVATED','scope':registration['scope']}
    (ROOT/'result.json').write_text(json.dumps(result,indent=2)+'\n')
    print(json.dumps(result,indent=2))


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('command',choices=('freeze','run','replay'));parser.add_argument('--registration-sha256')
    args=parser.parse_args()
    if args.command=='freeze':
        freeze()
    else:
        require(args.registration_sha256,'registration SHA256 required')
        if args.command=='run':
            asyncio.run(run(args.registration_sha256))
        else:
            try:
                replay(args.registration_sha256)
            except Exception as failure:
                # Trust the schedule only after validating the registration.
                # Missing/corrupt captures are not fabricated per-case grades.
                registration,tasks=inputs(args.registration_sha256)
                path=ROOT/'unqualified-accounting.json'
                if not path.exists():
                    save(path, {'schema':'reasoning-diagnostic-unqualified/v1',
                        'registration_sha256':args.registration_sha256,
                        'scheduled':registration['scheduled'],
                        'unverified_case_ids':[task['id'] for task in tasks],
                        'decision':'UNQUALIFIED','error_type':type(failure).__name__,
                        'scope':'First failed qualification invocation; no verified case grades or model-fault counts inferred.'})
                raise
