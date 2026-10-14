#!/usr/bin/env python3
"""Isolated native App acceptance. Explicit legacy forwarder; synthetic inputs only."""
import argparse
import http.client
import json
import os
from pathlib import Path
import secrets
import signal
import socket
import subprocess
import tempfile
import time
import uuid

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--app', type=Path, required=True)
parser.add_argument('--legacy-forwarder', type=Path, required=True)
parser.add_argument('--keep-open', action='store_true', help='leave only the primary isolated App for GUI inspection')
args = parser.parse_args()
# Refuse to occupy a live service, never stop anything discovered on this port.
with socket.socket() as probe:
    probe.bind(('127.0.0.1', 9876))
root = Path(tempfile.mkdtemp(prefix='SonoriHookApp-')).resolve()
os.chmod(root, 0o700)
token = secrets.token_hex(32)
(root/'token').write_text(token); os.chmod(root/'token', 0o600)
owned = []
def launch(directory):
    subprocess.run(['open', '-n', str(args.app.resolve()), '--args', '--ui-smoke-test', '--hook-preview',
        '--data-directory', str(directory), '--hook-token-file', str(directory/'token'),
        '--hook-port', '9876', '--open-lineup', '--open-settings'], check=True)
    path = directory/'hook-preview-status.json'
    for _ in range(100):
        if path.exists():
            value = json.loads(path.read_text())
            owned.append(value['processID'])
            return value
        time.sleep(.1)
    raise RuntimeError('isolated listener did not publish status')
def post(agent, body, authorization=token, origin=False):
    conn = http.client.HTTPConnection('127.0.0.1', 9876, timeout=3)
    headers = {'Authorization':'Bearer '+authorization, 'Content-Type':'application/json'}
    if origin: headers['Origin'] = 'https://invalid.example'
    conn.request('POST', '/hook?agent='+agent, json.dumps(body).encode(), headers)
    response = conn.getresponse(); status = response.status; response.read(); conn.close(); return status
try:
    status = launch(root)
    assert '127.0.0.1:9876' in status['status'], status
    fixture_home = root/'source-fixtures'
    claude = fixture_home/'.claude/projects/fixture/fixture-claude.jsonl'
    claude.parent.mkdir(parents=True)
    claude.write_text(json.dumps({'type':'assistant','sessionId':'fixture-claude','uuid':'fixture-message',
        'timestamp':'2026-10-14T00:00:00Z','message':{'content':[{'type':'text','text':'Synthetic Claude script completion'}]}})+'\n')
    payload = {'hook_event_name':'Stop','session_id':'fixture-claude','transcript_path':str(claude)}
    env = {'PATH':'/usr/bin:/bin', 'HOME':str(fixture_home), 'VIBEBUDDY_TOKEN_FILE':str(root/'token'), 'VIBEBUDDY_PORT':'9876'}
    for _ in range(2):
        subprocess.run(['/bin/bash', str(args.legacy_forwarder.resolve()), 'claude'], input=json.dumps(payload).encode(), env=env, check=True, timeout=5)
    # Fail-open script exit is insufficient; require persisted receiver evidence.
    status = json.loads((root/'hook-preview-status.json').read_text())
    assert status['reports'] == 1 and status['result'] == 'duplicate', status
    cursor_id = str(uuid.uuid4())
    cursor = fixture_home/f'.cursor/projects/fixture/agent-transcripts/{cursor_id}/{cursor_id}.jsonl'
    cursor.parent.mkdir(parents=True)
    cursor.write_text(json.dumps({'role':'assistant','message':{'content':[{'type':'text','text':'Synthetic Cursor completion'}]}})+'\n')
    samples = {
        'codex': {'hook_event_name':'Stop','session_id':'fixture-codex','turn_id':'fixture-turn','last_assistant_message':'Synthetic Codex completion'},
        'cursor': {'hook_event_name':'afterAgentResponse','conversation_id':cursor_id,'generation_id':'fixture-generation','text':'Synthetic Cursor completion','transcript_path':str(cursor)},
        'opencode': {'hook_event_name':'Stop','session_id':'fixture-opencode','completion_id':'fixture-message','last_assistant_message':'Synthetic OpenCode completion'},
        'gemini': {'hook_event_name':'AfterAgent','session_id':'fixture-gemini','timestamp':'2026-10-14T00:00:00Z','prompt':'Synthetic requirement','prompt_response':'Synthetic Gemini completion'}
    }
    codes = {}
    for agent, body in samples.items():
        codes[agent] = [post(agent, body), post(agent, body)]
        assert codes[agent] == [201,200], (agent, codes[agent], json.loads((root/'hook-preview-status.json').read_text()))
    assert post('codex', samples['codex'], authorization='invalid-fixture') == 401
    assert post('codex', samples['codex'], origin=True) == 403
    changed = dict(samples['codex'], last_assistant_message='Conflicting synthetic completion')
    assert post('codex', changed) == 409
    assert post('opencode', {'hook_event_name':'Stop','session_id':'legacy-idle'}) == 202
    assert post('cursor', dict(samples['cursor'], transcript_path='/etc/passwd')) == 422
    conflict = root/'conflict'; conflict.mkdir(mode=0o700)
    (conflict/'token').write_text(token); os.chmod(conflict/'token',0o600)
    failed = launch(conflict)
    assert '不可用' in failed['status'], failed
    os.kill(failed['processID'], signal.SIGTERM); owned.remove(failed['processID'])
    assert post('codex', samples['codex']) == 200
    status = json.loads((root/'hook-preview-status.json').read_text())
    assert status['reports'] == 5 and status['queue'] == 0 and not status['sourceMonitoring'] and not status['automaticPlayback'], status
    # The v4 store writes final bodies separately; require all five actual bodies on disk.
    manifest = json.loads((root/'inbox-v1.json').read_text())
    bodies = [item['text'] for item in json.loads((root/manifest['bodies']).read_text())]
    for source in ['Claude script','Codex','Cursor','OpenCode','Gemini']:
        assert any('Synthetic '+source+' completion' in body for body in bodies), source
    evidence = {'root':str(root),'processID':status['processID'],'reports':5,'queue':0,'codes':codes,
        'legacyClaudeScript':'two invocations; one persisted completion', 'rejections':[401,403,409,422],
        'portConflict':'second isolated App failed; first kept serving','sourceMonitoring':False,'automaticPlayback':False}
    (root/'acceptance.json').write_text(json.dumps(evidence,indent=2))
    print(json.dumps(evidence,indent=2))
    if args.keep_open: owned.remove(status['processID'])
finally:
    for pid in owned:
        try: os.kill(pid,signal.SIGTERM)
        except ProcessLookupError: pass
