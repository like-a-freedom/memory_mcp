"""Native MCP bridge to the existing bounded skill host for Codex CLI.

This participant does not attest the JSON runner's inference-token/turn limits.
It preserves frozen skills, fixtures, action arguments and observable grading.
"""
import argparse
import json
from pathlib import Path
import signal
import sys

from evals.paired.skill_workflow import trial_host


def descriptor(name, properties, required):
    return {'name':name,'description':'Evaluation host action: '+name,
            'inputSchema':{'type':'object','properties':properties,
                           'required':required,'additionalProperties':False}}


class NativeActions:
    def __init__(self, host, schemas, max_actions=9):
        self.host=host
        self.schemas=schemas
        self.remaining=max_actions

    def catalog(self):
        tools=[descriptor('read_reference',{'path':{'type':'string'}},['path'])]
        if self.schemas is not None:
            tools += [descriptor('describe_tool',{'name':{'type':'string'}},['name'])]
            tools += [{'name':name,'description':self.host.tool_descriptions.get(name, ''),
                       'inputSchema':schema} for name,schema in self.schemas.items()]
        else:
            tools += [descriptor('run',{'argv':{'type':'array','items':{'type':'string'}},
                                       'stdin':{'type':'string'}},['argv'])]
        return tools

    def call(self, name, arguments):
        allowed={tool['name'] for tool in self.catalog()}
        if name not in allowed:
            raise ValueError('unknown tool')
        if not isinstance(arguments,dict) or 'action' in arguments and name not in (self.schemas or {}):
            raise ValueError('invalid host action arguments')
        if self.remaining <= 0:
            raise ValueError('action budget exhausted')
        self.remaining-=1
        request=({'action':'call','name':name,'arguments':arguments}
                 if self.schemas is not None and name in self.schemas else
                 {'action':name,**arguments})
        return self.host.dispatch(request)


def serve(spec_path):
    spec=json.loads(Path(spec_path).read_text())
    directory=Path(spec['directory'])
    def terminate(signum, frame):
        raise KeyboardInterrupt
    signal.signal(signal.SIGTERM,terminate)
    with trial_host(spec['plan'],spec['case'],spec['arm'],directory,
                    Path(spec['work']),spec['deadline']) as (host,_,schemas):
        actions=NativeActions(host,schemas)
        try:
            for line in sys.stdin:
                request=json.loads(line)
                if 'id' not in request:
                    continue
                try:
                    match request['method']:
                        case 'initialize':
                            result={'protocolVersion':request['params']['protocolVersion'],
                                    'capabilities':{'tools':{}},
                                    'serverInfo':{'name':'frozen-skill-host','version':'1'}}
                        case 'tools/list': result={'tools':actions.catalog()}
                        case 'ping': result={}
                        case 'tools/call':
                            args=request['params']
                            observed=actions.call(args['name'],args.get('arguments',{}))
                            result={'content':[{'type':'text','text':json.dumps(observed)}]}
                        case _: raise ValueError('unsupported method')
                    response={'jsonrpc':'2.0','id':request['id'],'result':result}
                except (KeyError,ValueError,TypeError) as error:
                    response={'jsonrpc':'2.0','id':request['id'],
                              'error':{'code':-32602,'message':str(error)}}
                finally:
                    (directory/'trace.json').write_text(json.dumps(host.trace,indent=2)+'\n')
                print(json.dumps(response),flush=True)
        finally:
            (directory/'trace.json').write_text(json.dumps(host.trace,indent=2)+'\n')


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('spec')
    serve(parser.parse_args().spec)
