#!/usr/bin/env python3
"""Native Sonori QA: both adapters -> inbox -> fixture summary -> silent playback."""
import importlib.util
import hashlib
import json
import os
from pathlib import Path
import secrets
import socket
import sqlite3
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location('lifecycle', ROOT / 'scripts/app-lifecycle.py')
lifecycle = importlib.util.module_from_spec(spec); spec.loader.exec_module(lifecycle)

def wait_for(probe):
    end = time.monotonic() + 40
    while time.monotonic() < end:
        result = probe()
        if result: return result
        time.sleep(.1)
    raise RuntimeError('native fixture timed out')

with tempfile.TemporaryDirectory(prefix='sonori-new-sources-') as temp:
    directory = Path(temp).resolve()
    token = directory / 'token'; token.write_text(secrets.token_hex(32)); token.chmod(0o600)
    with socket.socket() as sock:
        sock.bind(('127.0.0.1',0)); port = sock.getsockname()[1]
    env = {key: os.environ[key] for key in ('PATH','HOME','TMPDIR','LANG') if key in os.environ}
    env.update(SONORI_HOOK_TOKEN_FILE=str(token), SONORI_HOOK_PORT=str(port))
    with lifecycle.qa_bundle(ROOT / 'dist/Sonori.app') as (app, lease, _):
        child = subprocess.Popen([str(app/'Contents/MacOS/Sonori'),'--ui-smoke-test','--hook-preview',
            '--hook-pipeline-fixture','--data-directory',str(directory),'--hook-token-file',str(token),
            '--hook-port',str(port),'--open-lineup','--open-settings'], env=env, pass_fds=(lease.fileno(),),
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        try:
            def ready():
                try: return '127.0.0.1:' in json.loads((directory/'hook-preview-status.json').read_text())['status']
                except (OSError, ValueError): return False
            wait_for(ready)
            payload = {'hook_event_name':'Stop','session_id':'fixture-zcode','turnId':'fixture-turn',
                       'last_assistant_message':'ZCode 合成验收：修复已完成，真实服务尚未验证。'}
            dbpath = directory / 'source-fixtures/.zcode/cli/db/db.sqlite'
            dbpath.parent.mkdir(parents=True)
            with sqlite3.connect(dbpath) as db:
                db.executescript('CREATE TABLE session(id TEXT, task_type TEXT); CREATE TABLE message(id TEXT, session_id TEXT, data TEXT); CREATE TABLE part(message_id TEXT, session_id TEXT, data TEXT, sequence INTEGER);')
                db.execute('INSERT INTO session VALUES (?,?)', ('fixture-zcode','interactive'))
                db.execute('INSERT INTO message VALUES (?,?,?)', ('m','fixture-zcode',json.dumps({'role':'assistant','time':{'completed':1},'anchor':{'turnId':'fixture-turn','boundaryMessageId':'m'}})))
                db.execute('INSERT INTO part VALUES (?,?,?,?)', ('m','fixture-zcode',json.dumps({'type':'text','text':payload['last_assistant_message']}),1))
            for _ in range(2):
                subprocess.run(['/bin/bash',str(ROOT/'scripts/hooks/sonori-hook.sh'),'zcode'],
                    input=json.dumps(payload).encode(),env=env,check=True,stdout=subprocess.PIPE)
            js = '''import {apply} from './scripts/hooks/deepseek-harness/index.js';
const listeners = new Map(); apply({on(n,f){listeners.set(n,f)}});
const session={id:'fixture-dsh',header:{}};
for(let retry=0;retry<2;retry++) {
for(const [type,data] of [['turn/start',{turn:1}],['assistant/message',{turn:1,message:{content:[{type:'text',text:'DeepSeek 合成验收：修复已完成，真实服务尚未验证。'}]}}],['turn/end',{turn:1,reason:{kind:'completed'}}]])
listeners.get('session/event')(session,{type,data,time:Date.now()});
await new Promise(r=>setTimeout(r,100));
}
await listeners.get('dispose')();'''
            subprocess.run(['node','--input-type=module','-e',js],cwd=ROOT,env=env,check=True)
            def played():
                try:
                    manifest = json.loads((directory/'inbox-v1.json').read_text())
                    state = manifest.get('snapshot', manifest)
                    reports = state.get('reports', [])
                    if len(reports)==2 and all(r.get('playback')=='played' and r.get('summary') for r in reports): return state
                except (OSError, ValueError): pass
            state = wait_for(played)
            assert {r['agent']['source'] for r in state['reports']} == {'zcode','deepseek-harness'}
            assert not state['queue']
            result = {'binarySHA256':hashlib.sha256((app/'Contents/MacOS/Sonori').read_bytes()).hexdigest(),'processID':child.pid,'sources':['zcode','deepseek-harness'],'reports':2,
                'retriesPerSource':2,'summary':'fixture HTTP response via production pipeline','playback':'silent fixture sink',
                'realProviders':False,'realAudio':False,'realUpstreamRuntime':False}
            (ROOT/'docs/qa/zcode-deepseek-20261015/native.json').write_text(json.dumps(result,indent=2)+'\n')
            print(json.dumps(result))
        finally:
            child.terminate(); child.wait(timeout=15)
