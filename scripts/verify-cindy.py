#!/usr/bin/env python3
"""Verify Cindy's real worker against an isolated Sonori receiver, without installing either app."""
import argparse
from contextlib import contextmanager
import json
import os
from pathlib import Path
import select
import shutil
import socket
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parent.parent
WORKER = ROOT / 'plugins/cindy/node/delivery.cjs'
FIXTURE = ROOT / 'Tests/SonoriCoreTests/Fixtures/cindy/completions.json'


def wait_for(read, predicate, process, seconds=15):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        if process.poll() is not None:
            raise RuntimeError('QA exited before verification completed')
        try:
            value = read()
            if predicate(value):
                return value
        except (OSError, ValueError):
            pass
        time.sleep(0.1)
    raise RuntimeError('QA observation timed out')


@contextmanager
def receiver(app, directory, pipeline):
    directory.mkdir()
    token = directory / 'hook-token'
    token.write_text('synthetic-cindy-token-' * 3)
    token.chmod(0o600)
    with socket.socket() as probe:
        probe.bind(('127.0.0.1', 0))
        port = probe.getsockname()[1]
    env = {key: os.environ[key] for key in ('PATH', 'HOME', 'TMPDIR', 'LANG') if key in os.environ}
    command = [sys.executable, str(ROOT / 'scripts/app-lifecycle.py'), 'run', '--app', str(app),
               '--preview', 'hook', '--minutes', '1', '--data-directory', str(directory),
               '--hook-token-file', str(token), '--hook-port', str(port)]
    if pipeline:
        command.append('--pipeline-fixture')
    process = subprocess.Popen(command, env=env, stdout=subprocess.PIPE, text=True)
    try:
        if not select.select([process.stdout], [], [], 15)[0]:
            raise RuntimeError('QA lifecycle did not report its owned process')
        identity = json.loads(process.stdout.readline())
        pid = identity['pid']
        statusfile = directory / 'hook-preview-status.json'
        def snapshot():
            value = json.loads(statusfile.read_text())
            if value['processID'] != pid:
                raise RuntimeError('QA evidence belongs to a different process')
            return value
        wait_for(snapshot, lambda s: s['result'] == 'listener' and f'127.0.0.1:{port}' in s['status'], process)
        yield process, snapshot, {'tokenFile': str(token), 'port': port}, env
    finally:
        if process.poll() is None:
            process.terminate()
        try:
            process.wait(timeout=8)
        except subprocess.TimeoutExpired:
            process.kill(); process.wait()
            raise RuntimeError('QA lifecycle failed to terminate cleanly')
        process.stdout.close()
        with socket.socket() as probe:
            probe.settimeout(0.2)
            if probe.connect_ex(('127.0.0.1', port)) == 0:
                raise RuntimeError('QA listener survived cleanup')


def send(payload, config, env):
    node = shutil.which('node')
    if node is None:
        raise RuntimeError('node is required; nothing was installed')
    script = "const input=JSON.parse(require('node:fs').readFileSync(0,'utf8'));require(process.argv[1]).deliver(input.payload,input.config).then(r=>process.stdout.write(JSON.stringify(r)));"
    result = subprocess.run([node, '-e', script, str(WORKER)],
                            input=json.dumps({'payload': payload, 'config': config}),
                            capture_output=True, text=True, timeout=5, env=env, check=True)
    return json.loads(result.stdout)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--app', type=Path, default=ROOT / 'dist/Sonori.app')
    args = parser.parse_args()
    payload = json.loads(FIXTURE.read_text())['payload']
    with tempfile.TemporaryDirectory(prefix='sonori-cindy-qa-') as tmp:
        root = Path(tmp).resolve()
        with receiver(args.app.resolve(), root / 'disabled', False) as (process, snapshot, config, env):
            assert send(payload, config, env)['status'] == 403
            assert snapshot()['reports'] == 0
        with receiver(args.app.resolve(), root / 'enabled', True) as (process, snapshot, config, env):
            assert send(payload, config, env)['status'] == 201
            assert send(payload, config, env)['status'] == 200
            second = {**payload, 'delivery_id': 'synthetic-delivery-2'}
            assert send(second, config, env)['status'] == 201
            bad = {**config, 'tokenFile': str(root / 'missing-token')}
            assert send(payload, bad, env)['code'] == 'token_unavailable'
            result = wait_for(snapshot, lambda s: s['reports'] == 2 and not s['queue'] and
                              all(r['playback'] == 'played' for r in s['reportList']), process)
            assert all(r['source'] == 'cindy' and r['text'] == payload['text'] for r in result['reportList'])
            assert result['sourceMonitoring'] is False
    print(json.dumps({'result': 'passed', 'receiver': 'isolated Sonori HTTP', 'worker': 'real plugin worker',
                      'received': 2, 'duplicate': 1, 'disabled': 'rejected', 'cleanup': 'passed',
                      'pipeline': 'synthetic model and silent audio sink', 'cindyHost': 'unverified',
                      'realCredentials': False, 'realAudio': False}, ensure_ascii=False))


if __name__ == '__main__':
    main()
