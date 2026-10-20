#!/usr/bin/env python3
"""Isolated native App acceptance. Repository forwarder; synthetic inputs only."""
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
import inbox_snapshot

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--app', type=Path, required=True)
parser.add_argument('--keep-open', action='store_true', help='leave only the primary isolated App for GUI inspection')
args = parser.parse_args()
# Refuse to occupy a live service, never stop anything discovered on this port.
with socket.socket() as probe:
    probe.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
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
    samples = {
        'codex': {'hook_event_name':'Stop','session_id':'fixture-codex','turn_id':'fixture-turn','last_assistant_message':'Synthetic Codex completion','cwd':'/fixture/project'},
        'claude-code': {'hook_event_name':'Stop','session_id':'fixture-claude','prompt_id':'fixture-prompt','last_assistant_message':'Synthetic Claude Code completion','cwd':'/fixture/project'},
        'deepseek-harness': {'hook_event_name':'Stop','session_id':'fixture-dsh','completion_id':'turn:1','last_assistant_message':'Synthetic DeepSeek Harness completion'},
    }
    codes = {}
    for agent, body in samples.items():
        codes[agent] = [post(agent, body), post(agent, body)]
        env = {'PATH':'/usr/bin:/bin', 'HOME':str(fixture_home), 'SONORI_HOOK_TOKEN_FILE':str(root/'token')}
        subprocess.run(['/bin/bash', str(Path(__file__).parent/'hooks/sonori-hook.sh'), agent], input=json.dumps(body).encode(), env=env, check=True, timeout=5, stdout=subprocess.PIPE)
        assert codes[agent] == [201,200], (agent, codes[agent], json.loads((root/'hook-preview-status.json').read_text()))
    assert post('claude', samples['codex']) == 422
    assert post('gemini', samples['codex']) == 422
    assert post('', samples['codex']) == 422
    assert post('codex', samples['codex'], authorization='invalid-fixture') == 401
    assert post('codex', samples['codex'], origin=True) == 403
    changed = dict(samples['codex'], last_assistant_message='Conflicting synthetic completion')
    assert post('codex', changed) == 409
    assert post('codex', {'hook_event_name':'SessionStart','session_id':'fixture-codex'}) == 202
    assert post('cursor', samples['codex']) == 422
    conflict = root/'conflict'; conflict.mkdir(mode=0o700)
    (conflict/'token').write_text(token); os.chmod(conflict/'token',0o600)
    failed = launch(conflict)
    assert '不可用' in failed['status'], failed
    os.kill(failed['processID'], signal.SIGTERM); owned.remove(failed['processID'])
    assert post('codex', samples['codex']) == 200
    status = json.loads((root/'hook-preview-status.json').read_text())
    assert status['reports'] == len(samples) and status['queue'] == 0 and not status['sourceMonitoring'] and not status['automaticPlayback'], status
    # Reports are memory only; the isolated instance mirrors them into the status file.
    bodies = [item['text'] for item in inbox_snapshot.load(root)[1]]
    for source in ['Codex','Claude Code','DeepSeek Harness']:
        assert any('Synthetic '+source+' completion' in body for body in bodies), source
    evidence = {'root':str(root),'processID':status['processID'],'reports':len(samples),'queue':0,'codes':codes,
        'repositoryForwarder':'all three sources retried; no extra persisted completion', 'rejections':[401,403,409,422],
        'portConflict':'second isolated App failed; first kept serving','sourceMonitoring':False,'automaticPlayback':False}
    (root/'acceptance.json').write_text(json.dumps(evidence,indent=2))
    print(json.dumps(evidence,indent=2))
    if args.keep_open: owned.remove(status['processID'])
finally:
    for pid in owned:
        try: os.kill(pid,signal.SIGTERM)
        except ProcessLookupError: pass
