"""Single registered raw reader capture; owned offline native runtime only."""
import asyncio, hashlib, importlib.metadata, json, os, platform, signal, socket, subprocess, sys, time, urllib.request
from datetime import datetime, timezone
from pathlib import Path
ROOT=Path('/Users/solovey/Documents/dev/memory_mcp'); sys.path.insert(0,str(ROOT))
OUT=ROOT/'evals/longmemeval_v2/results/2026-11-28-raw-item-qualification'
from evals.longmemeval_v2.reader_protocol import capture

def sha(p):
 h=hashlib.sha256()
 with Path(p).open('rb') as f:
  for block in iter(lambda:f.read(8*1024*1024),b''): h.update(block)
 return h.hexdigest()
def save(name,data):
 with (OUT/name).open('x') as f: json.dump(data,f,indent=2);f.write('\n')
def terminate(p):
 if p.poll() is None:
  os.killpg(p.pid,signal.SIGTERM)
  try:p.wait(timeout=10)
  except subprocess.TimeoutExpired:os.killpg(p.pid,signal.SIGKILL);p.wait(timeout=5)
async def main():
 started=time.monotonic();accept=json.loads((OUT/'acceptance.json').read_text()); deadline=started+accept['global_budget_seconds']
 assert platform.system()=='Darwin' and platform.machine()=='arm64'
 for c,d in accept['registrations'].items(): assert sha(OUT/c/'registration.json')==d
 review=json.loads((OUT/'pre-inference-source-review.json').read_text());assert review['acceptance_sha256']==sha(OUT/'acceptance.json')
 manifest=ROOT/'evals/results/local-inference-startup-2026-11-27/model-bundle.json';bundle=json.loads(manifest.read_text())
 for f in bundle['files']:
  p=Path(bundle['model'])/f['path'];assert p.stat().st_size==f['bytes'] and sha(p)==f['sha256']
 try:
  with socket.create_connection(('127.0.0.1',18767),timeout=1): pass
 except ConnectionRefusedError:pass
 else:raise RuntimeError('Occupied port; refuse to touch another runtime')
 command=[sys.executable,'-B','-m','mlx_lm','server','--model',bundle['model'],'--host','127.0.0.1','--port','18767','--max-tokens','384','--temp','0','--chat-template-args','{"enable_thinking":false}','--decode-concurrency','1','--prompt-concurrency','1']
 env={**os.environ,'HF_HUB_OFFLINE':'1','TRANSFORMERS_OFFLINE':'1','PYTHONDONTWRITEBYTECODE':'1'}
 opener=urllib.request.build_opener(urllib.request.ProxyHandler({}))
 outcome='not_started';runtime=None
 try:
  with (OUT/'runtime.log').open('x') as log:
   runtime=subprocess.Popen(command,cwd=ROOT,env=env,stdout=log,stderr=subprocess.STDOUT,start_new_session=True)
   for _ in range(90):
    if runtime.poll() is not None:raise RuntimeError('Runtime exited before health')
    try:
     with opener.open('http://127.0.0.1:18767/v1/models',timeout=1) as r:health=json.load(r)
     assert health['data'][0]['id']==bundle['model'];break
    except OSError:await asyncio.sleep(1)
   else:raise TimeoutError('Startup90s exceeded')
   save('execution-identity.json',{'at_utc':datetime.now(timezone.utc).isoformat(),'model_bundle_sha256':sha(manifest),'all_model_files_rehashed':len(bundle['files']),'architecture':platform.machine(),'python':sys.version,'packages':{p:importlib.metadata.version(p) for p in ['mlx','mlx-lm','openai','httpx']},'owned_server_pid':runtime.pid,'command':command,'global_budget_seconds':1800,'scheduled':56,'scope':'native offline Apple Silicon; loopback; no LM Studio service; no remote inference'})
   for cohort in ['shared40','fresh16']:
    await asyncio.wait_for(capture(OUT/cohort),timeout=max(0,deadline-time.monotonic()-15))
   outcome='completed'
 finally:
  if runtime is not None:terminate(runtime)
  save('capture-terminal.json',{'outcome':outcome,'elapsed_seconds':time.monotonic()-started,'scheduled':56,'owned_runtime_stopped':runtime is None or runtime.poll() is not None,'returncode':None if runtime is None else runtime.returncode,'missing_outputs':'fail in fixed denominator; no retry'})
if __name__=='__main__':asyncio.run(main())
