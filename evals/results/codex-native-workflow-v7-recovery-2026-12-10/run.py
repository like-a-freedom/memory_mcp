"""One prospective native diagnostic on the repaired product; no trial retries."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import tempfile
import time

from evals.paired.build_admission import sample_build_activity
from evals.paired.codex_events import classify_events
from evals.paired.skill_workflow import freeze, grade_observed, read_json, verify_plan, write_json

OUT = Path(__file__).resolve().parent
ROOT = OUT.parents[2]
PREVIOUS = OUT.parent / 'codex-native-workflow-v6-2026-12-10'
MODEL = 'gpt-6-luna'
CASE_SECONDS = 60


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def ident(case, arm):
    return f"{case['skill']}-{case['id']}-{arm}"


def scheduled(plans):
    for block, plan in plans.items():
        for case in plan['cases']:
            arms = ('previous', 'current') if case['id'] % 2 else ('current', 'previous')
            for arm in arms:
                yield block, plan, case, arm, ident(case, arm)


def command(cli, directory, work):
    return [cli, '--ask-for-approval', 'never', 'exec', '--ignore-user-config', '--ephemeral',
            '--skip-git-repo-check', '--sandbox', 'read-only', '--model', MODEL,
            '--disable', 'apps', '--disable', 'plugins', '--disable', 'shell_tool',
            '-c', 'web_search="disabled"', '-c', 'model_reasoning_effort="low"',
            '-c', 'mcp_servers.eval.command=' + json.dumps(sys.executable),
            '-c', 'mcp_servers.eval.args=' + json.dumps(['-B', '-m', 'evals.paired.codex_workflow', str(directory/'host-spec.json')]),
            '-c', 'mcp_servers.eval.cwd=' + json.dumps(str(ROOT)), '-c', 'mcp_servers.eval.required=true',
            '-c', 'mcp_servers.eval.startup_readiness="connection"',
            '-c', 'mcp_servers.eval.default_tools_approval_mode="approve"', '--json',
            '--output-last-message', str(work/'answer.txt'), '-']


def trial_catalog(directory, skill):
    if skill == 'memory-cli':
        return {'read_reference', 'run'}
    names = {'read_reference', 'describe_tool'}
    journal = directory/'mcp.jsonl'
    if journal.exists():
        for line in journal.read_text().splitlines():
            row = json.loads(line)
            if row['request']['method'] == 'tools/list':
                names.update('mcp__memory__'+tool['name'] for tool in row['response']['result']['tools'])
    return names


def run_trial(cli, block, plan, case, arm, identity, prompt):
    directory = OUT/block/identity
    directory.mkdir(parents=True)
    with tempfile.TemporaryDirectory(prefix='memory-eval-native-') as tmp:
        work = Path(tmp)
        started = time.monotonic()
        deadline = started + CASE_SECONDS
        write_json(directory/'host-spec.json', dict(plan=plan, case=case, arm=arm,
                   directory=str(directory), work=tmp, deadline=deadline))
        cmd = command(cli, directory, work)
        write_json(directory/'request.json', dict(command=cmd, prompt=prompt))
        terminal = 'client_error'
        with (directory/'events.jsonl').open('x') as out, (directory/'stderr.log').open('x') as err:
            child = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=out, stderr=err,
                                     text=True, cwd=work, start_new_session=True)
            try:
                child.communicate(prompt, timeout=max(0.001, deadline-time.monotonic()))
                if child.returncode == 0 and (work/'answer.txt').is_file():
                    terminal = 'answered'
            except subprocess.TimeoutExpired:
                terminal = 'case_deadline'
            finally:
                try:
                    os.killpg(child.pid, signal.SIGTERM)
                except ProcessLookupError:
                    pass
                try:
                    child.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    os.killpg(child.pid, signal.SIGKILL)
                    child.wait(timeout=5)
        answer = (work/'answer.txt').read_text() if (work/'answer.txt').is_file() else None
        elapsed = time.monotonic() - started
    trace_file = directory/'trace.json'
    trace = read_json(trace_file) if trace_file.is_file() else []
    events = [json.loads(line) for line in (directory/'events.jsonl').read_text().splitlines() if line.strip()]
    row = dict(block=block, identity=identity, case_id=case['id'], skill=case['skill'], arm=arm,
               terminal=terminal, answer=answer, returncode=child.returncode, elapsed_seconds=elapsed,
               grade=grade_observed(case, dict(terminal=terminal, answer=answer), trace),
               within_word_budget=bool(answer) and len(answer.split()) <= 60,
               usage=[e.get('usage') for e in events if e['type']=='turn.completed'],
               build_activity_after=sample_build_activity(),
               **classify_events(events, allowed_tools=trial_catalog(directory, case['skill'])))
    if row['build_activity_after']['blocking']:
        row['execution_validity'] = 'INVALID compiler boundary activity'
    write_json(directory/'trial.json', row)
    return row


def main():
    cli = shutil.which('codex')
    binary = ROOT/'target/debug/memory_mcp'
    sha = digest(binary)
    archive = ROOT/'target/eval-binaries'/sha
    archive.parent.mkdir(parents=True, exist_ok=True)
    if not archive.exists():
        os.link(binary, archive)
    if digest(archive) != sha:
        raise RuntimeError('binary archive hash mismatch')
    plans = {}
    prompts = {}
    for block in ('regression','fresh'):
        old = read_json(PREVIOUS/'plans'/block/'frozen-plan.json')
        plans[block] = freeze(OUT/'plans'/block, archive, old['endpoint'], MODEL, profile=old['profile'],
                              workflow_protocol=old['workflow_protocol'], case_cohort=old['case_cohort'],
                              completion_transport=old['completion_transport'])
        for skill, versions in old['skills'].items():
            for arm, files in versions.items():
                expected_files = dict(files)
                if (skill, arm) == ('memory-cli', 'current'):
                    expected_files['SKILL.md'] = (ROOT/'skills'/skill/'SKILL.md').read_text()
                if expected_files != plans[block]['skills'][skill][arm]:
                    raise ValueError(f'{block} unexpected change to {skill}/{arm}')
        for key in ('cases','budget','rubric','operation_protocol','action_protocol','product_env'):
            if old[key] != plans[block][key]:
                raise ValueError(f'{block} frozen {key} mismatch')
        verify_plan(plans[block])
        for _, _, case, arm, identity in scheduled({block: plans[block]}):
            old_prompt = read_json(PREVIOUS/block/identity/'request.json')['prompt']
            preamble, separator, task = old_prompt.partition('\n\nSkill:\n')
            old_skill = old['skills'][case['skill']][arm]['SKILL.md']
            task_header = '\n\nTask:\n' + case['prompt'] + '\nAvailable scenario inputs:\n'
            registered = old_skill + task_header
            if not separator or not task.startswith(registered) or json.loads(task[len(registered):]) != case['fixture']:
                raise ValueError(f'{identity} archived prompt differs from registered case or skill')
            new_skill = plans[block]['skills'][case['skill']][arm]['SKILL.md']
            prompts[identity] = preamble + separator + new_skill + task[len(old_skill):]
    scripts = [Path(__file__), ROOT/'evals/paired/codex_events.py', ROOT/'evals/paired/codex_workflow.py',
               ROOT/'evals/paired/skill_workflow.py', ROOT/'evals/paired/skill_source_actions.py',
               ROOT/'evals/paired/memory_quality_diagnostic.py', ROOT/'evals/paired/build_admission.py']
    registration = dict(scheduled=24, protocol='codex-native-skill-host/v2', participant=MODEL,
                        codex_version=subprocess.check_output([cli, '--version'], text=True).strip(),
                        binary_sha256=sha, codex_executable_sha256=digest(Path(cli)), plans=plans, case_seconds=CASE_SECONDS, max_host_actions=9,
                        source_hashes={str(p.relative_to(ROOT)):digest(p) for p in scripts},
                        prompt_sha256={k:hashlib.sha256(v.encode()).hexdigest() for k,v in prompts.items()},
                        codex_features_disabled=['apps','plugins','shell_tool','web_search'],
                        criteria='Current 6/6 in each block, zero matched previous passes lost. All operations, semantics, word count, terminal and isolation checks required.',
                        limits='Codex CLI native diagnostic. The nested loopback endpoint belongs to the source plans and is unused. Model-side retries, per-call deadlines, temperature and token ceiling are unknown.')
    write_json(OUT/'registration.json', registration)
    quiet = start = time.monotonic()
    with (OUT/'admission.jsonl').open('x') as log:
        while time.monotonic()-quiet < 180:
            activity = sample_build_activity()
            log.write(json.dumps(activity)+'\n')
            log.flush()
            if activity['blocking']:
                quiet = time.monotonic()
            if time.monotonic()-start > 600:
                raise TimeoutError('no build-free admission window')
            time.sleep(1)
    rows = []
    for block, plan, case, arm, identity in scheduled(plans):
        print(block, identity, flush=True)
        row = run_trial(cli, block, plan, case, arm, identity, prompts[identity])
        rows.append(row)
        print(row['terminal'], row['grade']['operation_and_exact_arguments'], flush=True)
    write_json(OUT/'summary.json', {'scheduled':24, 'rows':rows})


if __name__ == '__main__':
    main()
