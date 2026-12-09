#!/usr/bin/env python3
"""Replay native QA registration/cleanup without installing or launching the daily App."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
sys.dont_write_bytecode = True
import tempfile
import time

ROOT = Path(__file__).resolve().parent.parent
LS = '/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister'


def wait_for(probe, message, seconds=45):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        value = probe()
        if value:
            return value
        time.sleep(.1)
    raise RuntimeError(message)


def pids(executable):
    return [line.split(maxsplit=1)[0] for line in subprocess.check_output(
        ['ps', '-axo', 'pid=,comm='], text=True).splitlines() if line.strip().endswith(str(executable))]


def current_smoke(temporary, pid, previous_domains):
    report = temporary / f'sonori-smoke-{pid}.json'
    for directory in temporary.glob('SonoriUISmoke-*'):
        if directory.name in previous_domains:
            continue
        marker = directory / 'verification-session.json'
        try:
            if str(json.loads(marker.read_text()).get('pid')) != str(pid):
                continue
            data = json.loads(report.read_text())
        except (OSError, json.JSONDecodeError):
            continue
        if data.get('processID') != pid or data.get('verificationDomain') != directory.name:
            continue
        checks = data.get('checks', {})
        if not checks or any(value not in ('passed', 'skipped') for value in checks.values()):
            raise RuntimeError(f'Native smoke failed or missing checks: {checks}')
        return data
    return None


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--evidence', required=True, type=Path)
    args = parser.parse_args()
    evidence = args.evidence.resolve()
    evidence.mkdir(parents=True, exist_ok=False)
    daily = Path.home() / 'Applications/VibeBuddy.app/Contents/MacOS/VibeBuddy'
    original_hash = hashlib.sha256(daily.read_bytes()).hexdigest()
    original_pids = pids(daily)
    results = []
    command = ['python3', '-B', str(ROOT / 'scripts/app-lifecycle.py')]
    for mode in ('normal', 'killed-wrapper'):
        entry = None
        log = evidence / (mode + '.log')
        temporary = Path(tempfile.gettempdir())
        previous_domains = {p.name for p in temporary.glob('SonoriUISmoke-*')}
        with log.open('w') as output:
            wrapper = subprocess.Popen(command + ['run', '--preview', 'lineup'], stdout=output, stderr=subprocess.STDOUT)
            try:
                def launched():
                    for line in log.read_text().splitlines():
                        if line.startswith('{"pid":'):
                            return json.loads(line)
                    if wrapper.poll() is not None:
                        raise RuntimeError(log.read_text())
                entry = wait_for(launched, 'QA did not launch')
                child = entry['pid']
                app = Path(entry['app'])
                report = wait_for(lambda: current_smoke(temporary, child, previous_domains),
                                  'Native smoke missing for current verification session')
                (evidence / (mode + '-smoke.json')).write_text(json.dumps(report, indent=2))
                subprocess.run([LS, '-f', str(app)], check=True)
                assert str(app) in subprocess.check_output([LS, '-dump'], text=True)
                if mode == 'killed-wrapper':
                    wrapper.kill(); wrapper.wait(timeout=10)
                    subprocess.run(command + ['recover'], check=True)
                    assert app.exists(), 'Recovery deleted live QA'
                    os.kill(child, signal.SIGTERM)
                    def exited():
                        state = subprocess.run(['ps', '-p', str(child), '-o', 'stat='], capture_output=True, text=True)
                        return state.returncode or state.stdout.strip().startswith('Z')
                    wait_for(exited, 'QA did not exit')
                    subprocess.run(command + ['recover'], check=True)
                else:
                    wrapper.terminate()
                    assert wrapper.wait(timeout=20) == 0
                assert not app.exists()
                assert str(app) not in subprocess.check_output([LS, '-dump'], text=True)
                results.append({'mode': mode, 'pid': child, 'registered_then_removed': True})
            finally:
                if wrapper.poll() is None:
                    wrapper.terminate(); wrapper.wait(timeout=20)
                if entry and Path(entry['app']).exists():
                    try:
                        os.kill(entry['pid'], signal.SIGTERM)
                    except ProcessLookupError:
                        pass
    assert original_hash == hashlib.sha256(daily.read_bytes()).hexdigest()
    assert original_pids == pids(daily)
    (evidence / 'result.json').write_text(json.dumps({
        'results': results, 'daily_pids_before_and_after': original_pids,
        'daily_binary_unchanged': True}, indent=2))
    print(evidence)


if __name__ == '__main__':
    main()
