#!/usr/bin/env python3
"""Real installed ZCode CLI -> native hooks -> isolated Sonori, local model fixture only.

No provider credentials, no real ZCode home, no dependency installs and no production
hooks: the CLI runs under a temporary HOME (its hook file, personal provider config and
credential store all live under it) with an OpenAI-compatible stub on loopback, inside a
sandbox that denies every non-loopback connection. Evidence lands in the printed JSON.
"""
import argparse
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import http.client
import json
import os
from pathlib import Path
import secrets
import shlex
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import threading
import time

sys.path.insert(0, str(Path(__file__).parent))
import inbox_snapshot

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--app', type=Path, required=True)
parser.add_argument('--zcode', type=Path, required=True)
# ZCode is opt-in; only the pipeline fixture turns every platform on in the isolated store.
parser.add_argument('--pipeline-fixture', action='store_true', required=True)
args = parser.parse_args()
repo = Path(__file__).parent.parent
root = Path(tempfile.mkdtemp(prefix='SonoriRealZCode-')).resolve()
os.chmod(root, 0o700)
home = root/'home'; home.mkdir()
workspace = root/'workspace'; workspace.mkdir()
appdata = root/'app'; appdata.mkdir()
tokenfile = appdata/'token'; token = secrets.token_hex(32)
tokenfile.write_text(token); tokenfile.chmod(0o600)
receipts = []
model_requests = []
owned_pid = None

def wait_until(check, seconds=30):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        if check(): return
        time.sleep(.1)
    raise AssertionError('acceptance timed out; evidence: '+str(root))

def free_port():
    with socket.socket() as probe:
        probe.bind(('127.0.0.1', 0))
        return probe.getsockname()[1]

sonori_port = free_port()
PROMPT = 'Return the synthetic completion; use no tools.'
FIXTURE_TEXT = '★ Synthetic ZCode completion from the local response fixture'

class FixtureServer(BaseHTTPRequestHandler):
    def log_message(self, *args): pass
    def do_POST(self):
        raw = self.rfile.read(int(self.headers.get('Content-Length', '0')))
        if self.path.startswith('/hook?agent='):
            # Each delivery is forwarded twice: the second must be deduplicated (200).
            codes = []
            for _ in range(2):
                connection = http.client.HTTPConnection('127.0.0.1', sonori_port, timeout=5)
                connection.request('POST', self.path, raw, {'Authorization': 'Bearer '+token,
                                                            'Content-Type': 'application/json'})
                response = connection.getresponse(); codes.append(response.status)
                response.read(); connection.close()
            payload = json.loads(raw)
            (root/('zcode-'+payload['hook_event_name']+'-hook.json')).write_bytes(raw)
            receipts.append({'event': payload['hook_event_name'], 'source': 'zcode',
                             'session': payload['session_id'], 'turn': payload.get('turnId'), 'codes': codes})
            self.send_response(200); self.send_header('Content-Length', '2'); self.end_headers()
            self.wfile.write(b'{}')
            return
        assert self.path.endswith('/chat/completions'), self.path
        request = json.loads(raw)
        model_requests.append(request.get('model'))
        if request.get('stream'):
            def chunk(delta, finish=None):
                return {'id': 'chatcmpl-fixture', 'object': 'chat.completion.chunk', 'created': 1,
                        'model': 'fixture-model',
                        'choices': [{'index': 0, 'delta': delta, 'finish_reason': finish}]}
            events = [chunk({'role': 'assistant', 'content': ''}), chunk({'content': FIXTURE_TEXT}),
                      chunk({}, 'stop')]
            body = ''.join('data: '+json.dumps(event)+'\n\n' for event in events) + 'data: [DONE]\n\n'
            encoded = body.encode()
            self.send_response(200); self.send_header('Content-Type', 'text/event-stream')
            self.send_header('Content-Length', str(len(encoded))); self.end_headers()
            self.wfile.write(encoded)
            return
        message = {'role': 'assistant', 'content': FIXTURE_TEXT}
        body = json.dumps({'id': 'chatcmpl-fixture', 'object': 'chat.completion', 'created': int(time.time()),
                           'model': 'fixture-model',
                           'choices': [{'index': 0, 'message': message, 'finish_reason': 'stop'}],
                           'usage': {'prompt_tokens': 1, 'completion_tokens': 1, 'total_tokens': 2}}).encode()
        self.send_response(200); self.send_header('Content-Type', 'application/json')
        self.send_header('Content-Length', str(len(body))); self.end_headers(); self.wfile.write(body)

# Never stop an existing service to run acceptance.
server = ThreadingHTTPServer(('127.0.0.1', 0), FixtureServer)
threading.Thread(target=server.serve_forever, daemon=True).start()
relay_port = server.server_port

(home/'.zcode/v2').mkdir(parents=True)
(home/'.zcode/v2/provider_config.json').write_text(json.dumps({
    'schemaVersion': 1,
    'config': {'providerConfigRules': {'providerRules': [{
        'providerId': 'fixture', 'providerName': 'Local Fixture',
        'config': {'group': 'standard-personal',
                   'access': {'type': 'api-key', 'apiKey': 'fixture-key'},
                   'api': {'type': 'openai-chat-completions', 'baseUrl': 'http://127.0.0.1:%d/v1' % relay_port},
                   'personalModelIds': ['fixture-model']}}]},
        'modelConfigRules': {'providerModelRules': [], 'manualProviderModelRules': []},
        'defaultModelSelection': {'providerId': 'fixture', 'modelId': 'fixture-model'}}}))

# The hook file Sonori ships (the same one the in-app installer writes), under the isolated home.
install = subprocess.run([sys.executable, str(repo/'scripts/sonori-hooks.py'), 'install',
                          '--home', str(home), '--agents', 'zcode'], capture_output=True, text=True)
assert install.returncode == 0, install.stderr

policy = root/'local-only.sb'
policy.write_text('(version 1)\n(allow default)\n(deny network-outbound (remote ip "*:*"))\n'
                  '(allow network-outbound (remote ip "localhost:*"))\n')
env = {'PATH': '/usr/bin:/bin:/opt/homebrew/bin', 'HOME': str(home),
       'TMPDIR': tempfile.gettempdir(),
       'SONORI_HOOK_TOKEN_FILE': str(tokenfile), 'SONORI_HOOK_PORT': str(relay_port)}

try:
    version = subprocess.check_output([str(args.zcode.resolve()), '--version'], cwd=workspace, env=env, text=True).strip()
    subprocess.run(['open', '-n', str(args.app.resolve()), '--args', '--ui-smoke-test', '--hook-preview',
                    *(['--hook-pipeline-fixture'] if args.pipeline_fixture else ['--hook-summary-preview']),
                    '--data-directory', str(appdata), '--hook-token-file', str(tokenfile),
                    '--hook-port', str(sonori_port)], check=True)
    statuspath = appdata/'hook-preview-status.json'
    wait_until(statuspath.exists)
    status = json.loads(statuspath.read_text()); owned_pid = status['processID']
    wait_until(lambda: '127.0.0.1:%d' % sonori_port in json.loads(statuspath.read_text())['status'])

    run = subprocess.Popen(['/usr/bin/sandbox-exec', '-f', str(policy), str(args.zcode.resolve()),
                            '--prompt', PROMPT, '--cwd', str(workspace), '--output-format', 'json'],
                           cwd=workspace, env=env, stdin=subprocess.DEVNULL,
                           stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, start_new_session=True)
    try:
        stdout, stderr = run.communicate(timeout=90)
    except subprocess.TimeoutExpired as error:
        os.killpg(run.pid, signal.SIGKILL); run.communicate()
        (root/'zcode-timeout.json').write_text(json.dumps({'state': 'timeout', 'seconds': 90}))
        raise RuntimeError('zcode startup timed out; evidence: '+str(root)) from error
    (root/'zcode-stdout.json').write_text(stdout)
    (root/'zcode-stderr.txt').write_text(stderr[-4000:])
    assert run.returncode == 0, (run.returncode, stderr[-1500:])

    wait_until(lambda: {r['event'] for r in receipts} == {'UserPromptSubmit', 'Stop'})
    def settled():
        try: snap = inbox_snapshot.load(appdata)[0]
        except (OSError, ValueError, KeyError): return False
        if len(snap['reports']) != 2 or snap['queue']: return False
        # The start is a fixed opening line; only the completion asks for a summary.
        return all(r['playback'] in ('played', 'failed') for r in snap['reports']) and (
            (all(r['playback'] == 'played' for r in snap['reports'])
             and any(r.get('phase') != 'started' and r.get('summary') for r in snap['reports']))
            if args.pipeline_fixture else
            (any(r.get('phase') != 'started' and r.get('failure') == '摘要服务缺少 Sonori 专用凭据。'
                 and r['playback'] == 'failed' for r in snap['reports'])))
    wait_until(settled)
    snap, bodies = inbox_snapshot.load(appdata)
    stops = [r for r in snap['reports'] if r.get('phase') != 'started']
    starts = [r for r in snap['reports'] if r.get('phase') == 'started']
    assert len(receipts) == 2 and all(r['codes'] == [201, 200] for r in receipts), receipts
    assert len(starts) == 1 and len(stops) == 1, snap['reports']
    assert starts[0]['playback'] == 'played', starts
    assert stops[0]['source'] == 'zcode' and any('local response fixture' in b['text'] for b in bodies), bodies
    if args.pipeline_fixture:
        assert stops[0]['playback'] == 'played' and stops[0].get('summary'), stops
        spoken = json.loads(statuspath.read_text())['spokenList']
        assert len(spoken) == 2, spoken
    evidence = {'root': str(root), 'processID': owned_pid, 'zcodeVersion': version,
                'hookFile': str(home/'.zcode/cli/config.json'), 'receipts': receipts,
                'reports': len(snap['reports']), 'spoken': len(json.loads(statuspath.read_text())['spokenList']),
                'summaryPreparation': ('real PlaybackController prepared the summary in memory and completed '
                                       'silent playback' if args.pipeline_fixture else
                                       'real PlaybackController reached missingKey for every report'),
                'pipelineFixture': args.pipeline_fixture, 'summaryModelSuccess': False,
                'modelResponses': 'local synthetic fixtures; no external model',
                'modelRequests': model_requests, 'externalNetwork': 'denied',
                'providerCredentialsLoaded': False, 'realConfigurationChanged': False,
                'realZcodeHomeTouched': False}
    (root/'acceptance.json').write_text(json.dumps(evidence, ensure_ascii=False, indent=2)+'\n')
    print(json.dumps(evidence, ensure_ascii=False, indent=2))
except Exception as error:
    (root/'failure.json').write_text(json.dumps({'root': str(root), 'processID': owned_pid,
                                                 'state': 'failed', 'errorType': type(error).__name__,
                                                 'receipts': receipts, 'externalNetwork': 'denied',
                                                 'providerCredentialsLoaded': False}, indent=2))
    print(json.dumps({'root': str(root), 'state': 'failed', 'errorType': type(error).__name__}, indent=2))
    raise
finally:
    if owned_pid:
        try: os.kill(owned_pid, signal.SIGTERM)
        except ProcessLookupError: pass
    server.shutdown()
