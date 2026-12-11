import json,pathlib,statistics,math,hashlib
p=pathlib.Path('evals/longmemeval_v2/results/2026-11-28-intent-first-source-pilot')
r=json.loads((p/'archived-replay.json').read_text()); costs=[];phase={};tokens={'prompt_tokens':0,'completion_tokens':0};fail=[];current={}
for name,report in r['cohorts'].items():
 truth=json.loads((p/name/'truth.json').read_text())['cases'];outputs=json.loads((p/name/'outputs.json').read_text())['source-query-intent-v5']
 for key,c in report['cases'].items():
  current[key]=c['completed_correct']
  if not c['completed_correct']:
   o=outputs[key];q=o['navigation_execution']['query'];allowed=truth[key]['navigation_intent']['allowed_queries'];other_equal=any({k:v for k,v in q.items() if k!='traversal'}=={k:v for k,v in a.items() if k!='traversal'} for a in allowed)
   fail.append({'case':key,'value_correct':c['value_correct'],'source_bound':c['source_bound'],'proof_covered':c['proof_covered'],'actual_query':q,'allowed_queries':allowed,'only_query_difference_is_traversal':other_equal,'selected_operator':o['intent_execution']['operator']})
 casecost={}
 for line in (p/name/'inference-attempts.jsonl').read_text().splitlines():
  a=json.loads(line); phase.setdefault(a['role'],[]).append(a['elapsed_seconds']);casecost[a['question_id']]=casecost.get(a['question_id'],0)+a['elapsed_seconds']
  for k in tokens:tokens[k]+=a['usage'][k]
 costs+=list(casecost.values())
def dist(xs):return {'n':len(xs),'median_seconds':statistics.median(xs),'nearest_rank_p95_seconds':sorted(xs)[math.ceil(.95*len(xs))-1],'max_seconds':max(xs)}
comparisons={}
for old,variant in [('2026-11-28-atomic-operator-pilot-native','source-query-operators-v4'),('2026-11-28-reasoning-source-operator-pilot','source-query-operators-v4')]:
 before={}
 for f in (p.parent/old).glob('*/report.json'):
  for k,v in json.loads(f.read_text())['variants'][variant]['cases'].items():before[k]=v['completed_correct']
 comparisons[old]={'matched_cases':len(set(before)&set(current)),'prior_strict':sum(before.values()),'gains':sorted(k for k in current if not before[k] and current[k]),'losses':sorted(k for k in current if before[k] and not current[k])}
result={'decision':r['decision'],'scheduled_cases':r['scheduled'],'strict_correct':r['historical_strict_correct'],'value_correct':sum(x['value_correct'] for x in r['cohorts'].values()),'source_bound':sum(x['source_bound'] for x in r['cohorts'].values()),'proof_covered':sum(x['proof_covered'] for x in r['cohorts'].values()),'ordered_correct':r['ordered_required']-len(r['ordered_failed']),'attempted_requests':sum(a['started'] for a in r['accounting'].values()),'request_faults':sum(len(a['failed'])+len(a['faults']) for a in r['accounting'].values()),'outer_seconds':json.loads((p/'process-terminal.json').read_text())['elapsed_seconds'],'case_request_sum':dist(costs),'phase_requests':{k:dist(v) for k,v in phase.items()},'tokens':tokens,'failures':fail,'descriptive_comparisons_only':comparisons,'full_history_activation':'NOT_ACTIVATED','independent_memory_benefit':None}
print(json.dumps(result,indent=2))

