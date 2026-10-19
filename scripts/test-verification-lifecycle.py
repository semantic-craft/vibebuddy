#!/usr/bin/env python3
"""Exercise the built app's real, credential-free verification lifecycle."""
import argparse
import importlib.util
import json
import os
from pathlib import Path
import signal
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parent.parent
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--evidence', required=True, type=Path)
args = parser.parse_args()
evidence = args.evidence.resolve()
if evidence == ROOT or ROOT in evidence.parents:
    parser.error('evidence must be outside the checkout')
evidence.mkdir(parents=True, exist_ok=False)
temporary = Path(tempfile.gettempdir()).resolve()
spec = importlib.util.spec_from_file_location('lifecycle', ROOT / 'scripts/app-lifecycle.py')
lifecycle = importlib.util.module_from_spec(spec)
spec.loader.exec_module(lifecycle)
bundle = lifecycle.qa_bundle(ROOT / 'dist/Sonori.app')
qa_app, qa_locks, _ = bundle.__enter__()
processes = []
results = []
env = {key: os.environ[key] for key in ('PATH', 'HOME', 'TMPDIR', 'LANG') if key in os.environ}

def wait_for(probe, message):
    end = time.monotonic() + 45
    while time.monotonic() < end:
        value = probe()
        if value:
            return value
        time.sleep(.1)
    raise RuntimeError(message)

def launch(label, extra=()):
    log = (evidence / (label + '.log')).open('w')
    try:
        child = subprocess.Popen([str(qa_app / 'Contents/MacOS/Sonori'),
                                  '--ui-smoke-test', '--lineup-preview', *extra],
                                 env=env, stdout=log, stderr=log, pass_fds=tuple(lock.fileno() for lock in qa_locks))
    finally:
        log.close()
    processes.append(child)
    def owned():
        if child.poll() is not None:
            raise RuntimeError('verification app exited before readiness')
        for directory in temporary.glob('SonoriUISmoke-*'):
            marker = directory / 'verification-session.json'
            if marker.is_file():
                data = json.loads(marker.read_text())
                if data.get('pid') == str(child.pid):
                    return directory
    directory = wait_for(owned, 'missing owned verification session')
    report = temporary / ('sonori-m1-smoke-' + str(child.pid) + '.json')
    def current_report():
        if report.is_file():
            data = json.loads(report.read_text())
            if data.get('processID') == child.pid and data.get('verificationDomain') == directory.name:
                return data
    data = wait_for(current_report, 'native smoke did not report this verification session')
    assert data['checks']
    assert not (Path.home() / 'Library/Preferences' / (directory.name + '.plist')).exists(), 'verification wrote persistent preferences'
    (evidence / (label + '-smoke.json')).write_text(json.dumps(data, indent=2))
    results.append({'label': label, 'pid': child.pid, 'directory': str(directory),
                    'native_failed': [name for name, value in data['checks'].items() if value == 'failed'],
                    'native_skipped': [name for name, value in data['checks'].items() if value == 'skipped']})
    (evidence / "progress.json").write_text(json.dumps(results, indent=2))
    return child, directory

def finish(child, directory):
    child.terminate()
    assert child.wait(timeout=15) == 0
    assert not directory.exists(), 'verification scratch survived normal termination'
    preference = Path.home() / 'Library/Preferences' / (directory.name + '.plist')
    wait_for(lambda: not preference.exists(), 'verification preference file survived cleanup')

try:
    child, directory = launch('normal')
    finish(child, directory)
    crashed, abandoned = launch('hard-interruption')
    crashed.send_signal(signal.SIGKILL)
    assert crashed.wait(timeout=15) == -signal.SIGKILL and abandoned.exists()
    with tempfile.TemporaryDirectory(prefix='sonori-caller-data-') as caller:
        sentinel = Path(caller) / 'caller-owned.txt'
        sentinel.write_text('must survive verification')
        child, directory = launch('recovery-with-caller-data', ['--data-directory', caller])
        assert not abandoned.exists(), 'abandoned session was not recovered'
        finish(child, directory)
        assert sentinel.read_text() == 'must survive verification'
    assert all(not item['native_failed'] for item in results), results
    for item in results:
        assert not Path(item['directory']).exists()
        assert not (Path.home() / 'Library/Preferences' / (Path(item['directory']).name + '.plist')).exists(), 'preferences reappeared after exit'
    (evidence / 'PASS.json').write_text(json.dumps({'head': subprocess.check_output(
        ['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip(), 'runs': results,
        'normal_cleanup': True, 'crash_recovery': True, 'caller_data_preserved': True}, indent=2))
finally:
    for child in processes:
        if child.poll() is None:
            child.terminate()
            child.wait(timeout=15)
    bundle.__exit__(None, None, None)
