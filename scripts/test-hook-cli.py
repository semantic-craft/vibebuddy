#!/usr/bin/env python3
"""Real installed CLIs -> hooks -> isolated App, using only local model fixtures.

No provider credentials, real CLI homes, dependency installs or production hooks.
Codex's one-invocation hook trust override applies only to the vetted temporary
hook below; model tool execution remains read-only. OpenCode uses bundled SDKs.
"""
import argparse
import http.client
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import secrets
import shlex
import shutil
import signal
import socket
import subprocess
import tempfile
import threading
import time

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--app', type=Path, required=True)
parser.add_argument('--codex', type=Path, required=True)
parser.add_argument('--opencode', type=Path)
parser.add_argument('--pipeline-fixture', action='store_true')
args = parser.parse_args()
repo = Path(__file__).resolve().parent.parent
root = Path(tempfile.mkdtemp(prefix='SonoriRealCLI-')).resolve()
os.chmod(root, 0o700)
home = root/'home'; home.mkdir()
workspace = root/'workspace'; workspace.mkdir()
appdata = root/'app'; appdata.mkdir()
codexhome = home/'.codex'; codexhome.mkdir()
tokenfile = appdata/'token'; token = secrets.token_hex(32)
tokenfile.write_text(token); tokenfile.chmod(0o600)
receipts = []
model_requests = []
owned_pid = None

def wait_until(check, seconds=15):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        if check(): return
        time.sleep(.1)
    raise AssertionError('acceptance timed out')

class FixtureServer(BaseHTTPRequestHandler):
    def log_message(self, *args): pass
    def do_POST(self):
        raw = self.rfile.read(int(self.headers.get('Content-Length', '0')))
        if self.path.startswith('/hook?agent='):
            payload = json.loads(raw)
            codes = []
            for _ in range(2):
                c = http.client.HTTPConnection('127.0.0.1',9876,timeout=5)
                c.request('POST',self.path,raw,{'Authorization':'Bearer '+token,'Content-Type':'application/json'})
                response = c.getresponse(); codes.append(response.status); response.read(); c.close()
            # Payload belongs to this isolated fixture session; no real history.
            source = self.path.split('=')[-1]
            (root/(source+'-hook.json')).write_bytes(raw)
            receipts.append({'source':source,'session':payload['session_id'],
                             'nativeID':payload.get('turn_id',payload.get('completion_id')),'codes':codes})
            self.send_response(200); self.send_header('Content-Length','2'); self.end_headers(); self.wfile.write(b'{}')
            return
        assert self.path in ['/v1/responses','/v1/chat/completions'], self.path
        model_requests.append(self.path)
        source = 'Codex' if self.path.endswith('/responses') else 'OpenCode'
        text = '★ Synthetic '+source+' completion from local response fixture'
        if source == 'Codex':
            item = {'id':'msg_fixture','type':'message','role':'assistant','status':'completed',
                    'content':[{'type':'output_text','text':text,'annotations':[]}]}
            response = {'id':'resp_fixture','object':'response','created_at':int(time.time()),'status':'completed',
                        'output':[item],'usage':{'input_tokens':1,'output_tokens':1,'total_tokens':2}}
            events = [{'type':'response.created','response':dict(response,status='in_progress',output=[])},
                      {'type':'response.output_item.added','output_index':0,'item':dict(item,status='in_progress',content=[])},
                      {'type':'response.content_part.added','item_id':'msg_fixture','output_index':0,'content_index':0,'part':{'type':'output_text','text':'','annotations':[]}},
                      {'type':'response.output_text.delta','item_id':'msg_fixture','output_index':0,'content_index':0,'delta':text},
                      {'type':'response.output_text.done','item_id':'msg_fixture','output_index':0,'content_index':0,'text':text},
                      {'type':'response.output_item.done','output_index':0,'item':item},
                      {'type':'response.completed','response':response}]
            body = ''.join('event: '+e['type']+'\ndata: '+json.dumps(e)+'\n\n' for e in events)
        else:
            common = {'id':'chat_fixture','object':'chat.completion.chunk','created':int(time.time()),'model':'fixture'}
            events = [dict(common,choices=[{'index':0,'delta':{'role':'assistant','content':text},'finish_reason':None}]),
                      dict(common,choices=[{'index':0,'delta':{},'finish_reason':'stop'}],usage={'prompt_tokens':1,'completion_tokens':1,'total_tokens':2})]
            body = ''.join('data: '+json.dumps(e)+'\n\n' for e in events)+'data: [DONE]\n\n'
        encoded = body.encode()
        self.send_response(200); self.send_header('Content-Type','text/event-stream')
        self.send_header('Content-Length',str(len(encoded))); self.end_headers(); self.wfile.write(encoded)

# Never stop an existing service to run acceptance.
with socket.socket() as probe:
    probe.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
    probe.bind(('127.0.0.1',9876))
server = ThreadingHTTPServer(('127.0.0.1',0),FixtureServer)
threading.Thread(target=server.serve_forever,daemon=True).start()
base = 'http://127.0.0.1:'+str(server.server_port)+'/v1'
env = {'PATH':'/usr/bin:/bin:/opt/homebrew/bin','HOME':str(home),'CODEX_HOME':str(codexhome),
       'TMPDIR':tempfile.gettempdir(),'XDG_CONFIG_HOME':str(home/'.config'),'XDG_DATA_HOME':str(home/'.local/share'),
       'XDG_CACHE_HOME':str(home/'.cache'),'SONORI_HOOK_TOKEN_FILE':str(tokenfile),'SONORI_HOOK_PORT':str(server.server_port)}
for setting in ['AUTOUPDATE','MODELS_FETCH','DEFAULT_PLUGINS','EXTERNAL_SKILLS','LSP_DOWNLOAD','SHARE']:
    env['OPENCODE_DISABLE_'+setting] = '1'
# Confine both CLI subprocesses to loopback networking, so missing bundled
# dependencies fail instead of silently downloading or calling real providers.
policy = root/'local-only.sb'
policy.write_text('(version 1)\n(allow default)\n(deny network-outbound (remote ip "*:*"))\n(allow network-outbound (remote ip "localhost:*"))\n')
versions = {}
def run_cli(source, command):
    versions[source] = subprocess.check_output([command[0],'--version'],cwd=workspace,env=env,text=True).strip()
    process = subprocess.Popen(['/usr/bin/sandbox-exec','-f',str(policy),*command],cwd=workspace,env=env,
                               stdin=subprocess.DEVNULL,stdout=subprocess.PIPE,stderr=subprocess.PIPE,
                               text=True,start_new_session=True)
    try:
        stdout, stderr = process.communicate(timeout=45)
    except subprocess.TimeoutExpired as error:
        os.killpg(process.pid,signal.SIGTERM)
        try: process.communicate(timeout=3)
        except subprocess.TimeoutExpired:
            os.killpg(process.pid,signal.SIGKILL); process.communicate()
        (root/(source+'-timeout.json')).write_text(json.dumps({'state':'timeout','seconds':45,'externalNetwork':'denied','dependenciesInstalled':False}))
        raise RuntimeError(source+' startup timed out; evidence: '+str(root)) from error
    result = subprocess.CompletedProcess(command,process.returncode,stdout,stderr)
    (root/(source+'-stdout.jsonl')).write_text(result.stdout)
    (root/(source+'-stderr.txt')).write_text(result.stderr)
    assert result.returncode == 0, (source,result.returncode,result.stderr[-1500:])

try:
    subprocess.run(['open','-n',str(args.app.resolve()),'--args','--ui-smoke-test','--hook-preview',
                    *(['--hook-pipeline-fixture'] if args.pipeline_fixture else ['--hook-summary-preview']),'--data-directory',str(appdata),'--hook-token-file',str(tokenfile)],check=True)
    statuspath = appdata/'hook-preview-status.json'
    wait_until(statuspath.exists)
    status = json.loads(statuspath.read_text()); owned_pid = status['processID']
    assert '127.0.0.1:9876' in status['status'], status
    # Capture/forward real stdin, emit the required valid Stop JSON response.
    wrapper = root/'codex-hook.sh'
    wrapper.write_text('#!/bin/bash\nexport SONORI_HOOK_TOKEN_FILE='+shlex.quote(str(tokenfile))+'\nexport SONORI_HOOK_PORT='+str(server.server_port)+'\n/bin/bash '+shlex.quote(str(repo/'scripts/hooks/sonori-hook.sh'))+' codex\n')
    wrapper.chmod(0o700)
    (codexhome/'hooks.json').write_text(json.dumps({'hooks':{'Stop':[{'hooks':[{'type':'command','command':shlex.quote(str(wrapper))}]}]}}))
    (codexhome/'config.toml').write_text('model="fixture"\nmodel_provider="fixture"\n[model_providers.fixture]\nname="Local fixture"\nbase_url='+json.dumps(base)+'\nwire_api="responses"\nrequires_openai_auth=false\n')
    run_cli('codex',[str(args.codex.resolve()),'exec','--skip-git-repo-check','--sandbox','read-only',
                    '--dangerously-bypass-hook-trust','--json','Return the synthetic completion; use no tools.'])
    wait_until(lambda: any(r['source']=='codex' for r in receipts))
    if args.opencode:
        config = home/'.config/opencode'; config.mkdir(parents=True)
        plugin = config/'plugins/sonori.js'; plugin.parent.mkdir(); shutil.copyfile(repo/'scripts/hooks/sonori-v2.js',plugin)
        (config/'opencode.json').write_text(json.dumps({'model':'fixture/synthetic','small_model':'fixture/synthetic',
            'share':'disabled','autoupdate':False,'permission':{'*':'deny'},'provider':{'fixture':{
                'npm':'@ai-sdk/openai-compatible','name':'Local fixture','options':{'baseURL':base},
                'models':{'synthetic':{'name':'Synthetic fixture','limit':{'context':32000,'output':512}}}}}}))
        run_cli('opencode',[str(args.opencode.resolve()),'run','--standalone','--print-logs','--format','json','Return the synthetic completion; use no tools.'])
        wait_until(lambda: any(r['source']=='opencode' for r in receipts))
    expected = 2 if args.opencode else 1
    def prepared():
        p = appdata/'inbox-v1.json'
        if not p.exists(): return False
        snap = json.loads(p.read_text())['snapshot']
        return len(snap['reports']) == expected and all((r['playback']=='played' and r.get('summary')) if args.pipeline_fixture else r.get('failure')=='摘要服务缺少 Sonori 专用凭据。' for r in snap['reports'])
    wait_until(prepared)
    manifest = json.loads((appdata/'inbox-v1.json').read_text()); snap = manifest['snapshot']
    assert len(receipts)==expected and all(r['codes']==[201,200] for r in receipts), receipts
    assert not snap['queue'] and all((r['playback']=='played' and r.get('summary')) if args.pipeline_fixture else (r['playback']=='failed' and not r.get('summary')) for r in snap['reports'])
    bodies = json.loads((appdata/manifest['bodies']).read_text())
    assert len(bodies)==expected and all('local response fixture' in r['text'] for r in bodies)
    evidence = {'root':str(root),'processID':owned_pid,'versions':versions,'receipts':receipts,
                'reports':len(snap['reports']),'summaryPreparation':('real PlaybackController persisted summary and completed silent playback sink' if args.pipeline_fixture else 'real PlaybackController reached missingKey for every report'), 'pipelineFixture':args.pipeline_fixture,
                'summaryModelSuccess':False,'modelResponses':'local synthetic SSE fixtures; no external model',
                'modelRequests':model_requests,'sourceMonitoring':False,'realConfigurationChanged':False,
                'providerCredentialsLoaded':False,'audioPlayed':False}
    (root/'acceptance.json').write_text(json.dumps(evidence,ensure_ascii=False,indent=2)+'\n')
    print(json.dumps(evidence,ensure_ascii=False,indent=2))
except Exception as error:
    failure = {'root':str(root),'processID':owned_pid,'versions':versions,'receipts':receipts,
               'state':'failed','errorType':type(error).__name__,'externalNetwork':'denied',
               'providerCredentialsLoaded':False,'realConfigurationChanged':False}
    (root/'failure.json').write_text(json.dumps(failure,indent=2)+'\n')
    print(json.dumps(failure,indent=2))
    raise

finally:
    if owned_pid:
        try: os.kill(owned_pid,signal.SIGTERM)
        except ProcessLookupError: pass
    server.shutdown()
