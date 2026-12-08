#!/usr/bin/env python3
"""Owned verification sessions, explicit stopped-app installation and clean daily starts."""
import argparse
from contextlib import contextmanager
import fcntl
import json
import os
from pathlib import Path
import plistlib
import pwd
import re
import shutil
import signal
import subprocess
import sys
sys.dont_write_bytecode = True
import tempfile
import time
import uuid

ROOT = Path(__file__).resolve().parent.parent
LS = '/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister'
IDENTITY = 'com.vibebuddy.mac'
OWNER = 'sonori-app-lifecycle-v1'
# Fixed so computer-use grants (bound to the bundle ID) survive QA restarts.
QA_IDENTITY = IDENTITY + '.qa'
SYSTEM_APP = Path('/Applications/VibeBuddy.app')
LS_APPLICATION_NOT_FOUND_ERR = '-10814'
_CS_DARWIN_USER_TEMP_DIR = 65537


def command(*args, env=None):
    return subprocess.run([str(x) for x in args], check=True, env=env)


def info(app):
    if app.is_symlink() or not app.is_dir():
        raise ValueError('Expected a real App directory')
    value = plistlib.loads((app / 'Contents/Info.plist').read_bytes())
    if value.get('CFBundleIdentifier') != IDENTITY or value.get('CFBundleExecutable') != 'VibeBuddy':
        raise ValueError('Unexpected App identity/executable')
    return value


def processes(app):
    contents = (app / 'Contents').resolve()
    found = []
    for line in subprocess.check_output(['/bin/ps', '-axo', 'pid=,comm='], text=True).splitlines():
        pid, _, path = line.strip().partition(' ')
        path = path.strip()
        if pid.isdigit() and path.startswith('/') and contents in Path(path).resolve().parents:
            found.append(int(pid))
    return found


def stopped(app):
    if processes(app):
        raise ValueError(f'App is running; quit it yourself before installation: {app}')


def requirement(app):
    result = subprocess.run(['/usr/bin/codesign', '-d', '-r-', str(app)], capture_output=True, text=True, check=True)
    text = result.stdout + result.stderr
    # Ad hoc signatures print an implicit requirement: `# designated => cdhash H"…"`.
    lines = (line.removeprefix('# ') for line in text.splitlines())
    return next((line.split('=>', 1)[1].strip() for line in lines if line.startswith('designated =>')), '')


STABLE_BUILD = 'SONORI_SIGN_IDENTITY=auto bash scripts/build-app.sh'


def require_stable_signature(source, destination):
    candidate = requirement(source)
    if not candidate or candidate.startswith('cdhash'):
        raise ValueError(f'{source} is ad hoc signed; Keychain would ask for the login password after every install. Build it with {STABLE_BUILD}')
    if destination.exists():
        installed = requirement(destination)
        if installed and not installed.startswith('cdhash') and installed != candidate:
            raise ValueError(f'{source} is signed by a different identity than {destination}; Keychain grants would be lost. '
                             f'Sign with the installed identity: {installed}')


def unregister(app):
    result = subprocess.run([LS, '-u', str(app)], capture_output=True, text=True)
    if result.returncode and LS_APPLICATION_NOT_FOUND_ERR not in result.stdout + result.stderr:
        raise RuntimeError(f'Unregister failed for {app}: {result.returncode}')


def session_root():
    root = Path(tempfile.gettempdir()).resolve() / f'sonori-app-lifecycle-{os.getuid()}'
    if root.is_symlink():
        raise ValueError('Redirected session root')
    root.mkdir(mode=0o700, exist_ok=True)
    if root.stat().st_uid != os.getuid() or root.stat().st_mode & 0o077:
        raise ValueError('Session root must be private and owned by current user')
    return root


def recover(root):
    failure = None
    for directory in root.iterdir():
        if directory.is_symlink() or not directory.is_dir() or not re.fullmatch(r'[a-f0-9]{32}', directory.name):
            continue
        marker = directory / 'owner.json'
        if not marker.is_file() or marker.is_symlink():
            continue
        try:
            if json.loads(marker.read_text()) != {'owner': OWNER, 'id': directory.name}:
                continue
            with (directory / 'lease').open('a') as lease:
                try:
                    fcntl.flock(lease, fcntl.LOCK_EX | fcntl.LOCK_NB)
                except BlockingIOError:
                    continue
                app = directory / 'VibeBuddy QA.app'
                stopped(app)
                unregister(app)
                pid_file = directory / 'child.pid'
                if pid_file.is_file() and not pid_file.is_symlink():
                    pid_text = pid_file.read_text().strip()
                    if pid_text.isdigit():
                        (root.parent / f'sonori-smoke-{pid_text}.json').unlink(missing_ok=True)
                shutil.rmtree(directory)
        except (OSError, ValueError, RuntimeError, subprocess.CalledProcessError) as error:
            print(f'Recovery retained {directory}: {error}', flush=True)
            if failure is None:
                failure = error
    for smoke in root.parent.glob('sonori-smoke-*.json'):
        if smoke.is_symlink() or not smoke.is_file():
            continue
        pid_text = smoke.name.removeprefix('sonori-smoke-').removesuffix('.json')
        if not pid_text.isdigit():
            continue
        pid = int(pid_text)
        if pid <= 0:
            continue
        try:
            os.kill(pid, 0)
        except ProcessLookupError:
            smoke.unlink(missing_ok=True)
        except PermissionError:
            pass
    if failure is not None:
        raise failure


def exclusive_qa(root):
    # One QA bundle at a time: two copies sharing QA_IDENTITY would be ambiguous
    # to LaunchServices and to grants that target the bundle ID.
    lock = (root / 'qa.lock').open('a')
    try:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except BlockingIOError:
        lock.close()
        raise ValueError('Another VibeBuddy QA instance is running; quit it first') from None
    return lock


@contextmanager
def qa_bundle(app):
    info(app)
    root = session_root()
    exclusive = exclusive_qa(root)
    try:
        recover(root)
    except BaseException:
        exclusive.close()
        raise
    directory = root / uuid.uuid4().hex
    directory.mkdir(mode=0o700)
    lease = (directory / 'lease').open('w')
    fcntl.flock(lease, fcntl.LOCK_EX)
    (directory / 'owner.json').write_text(json.dumps({'owner': OWNER, 'id': directory.name}))
    target = directory / 'VibeBuddy QA.app'
    try:
        command('/usr/bin/ditto', app, target)
        metadata = info(target)
        metadata.update(CFBundleIdentifier=QA_IDENTITY,
                        CFBundleName='VibeBuddy QA', CFBundleDisplayName='VibeBuddy QA')
        (target / 'Contents/Info.plist').write_bytes(plistlib.dumps(metadata))
        (target / 'Contents/Resources/DevelopmentEnvironment.plist').unlink(missing_ok=True)
        (target / 'Contents/embedded.provisionprofile').unlink(missing_ok=True)
        command('/usr/bin/codesign', '--force', '--sign', '-', target)
        command('/usr/bin/codesign', '--verify', '--strict', target)
        yield target, (lease, exclusive), directory
    finally:
        try:
            unregister(target)
            shutil.rmtree(directory)
        finally:
            lease.close()
            exclusive.close()


SOURCE_INPUTS = ('crates', 'platforms/macos', 'Cargo.toml', 'Cargo.lock')


def stale_build(app, root=ROOT):
    if not app.resolve().is_relative_to((root / 'dist').resolve()):
        return None
    built = (app / 'Contents/MacOS/VibeBuddy').stat().st_mtime
    for name in SOURCE_INPUTS:
        base = root / name
        if base.is_file():
            paths = [base]
        elif base.is_dir():
            paths = [
                p
                for p in (
                    *base.rglob('*.rs'),
                    *base.rglob('Cargo.toml'),
                    *base.rglob('*.swift'),
                    *base.rglob('Package.swift'),
                )
                if '.build' not in p.parts
            ]
        else:
            paths = []
        for path in paths:
            if path.stat().st_mtime > built:
                return path
    return None


def hook_arguments(preview, data_directory, port, token_file, pipeline):
    if preview != 'hook':
        if port is not None or token_file is not None or pipeline:
            raise ValueError('hook options require --preview hook')
        return []
    temporary = Path(tempfile.gettempdir()).resolve()
    if data_directory is None or not data_directory.resolve().is_relative_to(temporary):
        raise ValueError('hook preview needs a temporary --data-directory')
    if token_file is None or not token_file.is_file() or token_file.is_symlink() or not token_file.resolve().is_relative_to(data_directory.resolve()):
        raise ValueError('hook token must be a regular file inside the temporary data directory')
    if port is None or not 1024 <= port <= 65535 or port == 9876:
        raise ValueError('hook preview needs a non-daily port between 1024 and 65535')
    return ['--hook-port', str(port), '--hook-token-file', str(token_file.resolve()), *(['--hook-pipeline-fixture'] if pipeline else [])]


def run(app, preview, minutes=30, open_windows=(), data_directory=None, hook_port=None, hook_token_file=None, pipeline_fixture=False):
    hook = hook_arguments(preview, data_directory, hook_port, hook_token_file, pipeline_fixture)
    newer = stale_build(app)
    if newer is not None:
        raise ValueError(f'{app} is older than {newer}; run bash scripts/build-app.sh first')
    with qa_bundle(app) as (target, locks, directory):
        environment = {key: os.environ[key] for key in ('PATH', 'HOME', 'TMPDIR', 'LANG') if key in os.environ}
        arguments = ['--ui-smoke-test', '--qa-lifetime-seconds', str(int(minutes * 60)), *hook]
        if preview != 'smoke':
            arguments.append('--' + preview + '-preview')
        arguments.extend('--open-' + name for name in open_windows)
        if data_directory is not None:
            arguments.extend(['--data-directory', str(data_directory)])
        # The child inherits both locks: killing only the wrapper cannot reclaim a live App
        # or let a second QA instance start beside it.
        child = subprocess.Popen([str(target / 'Contents/MacOS/VibeBuddy'), *arguments],
                                 env=environment, pass_fds=tuple(lock.fileno() for lock in locks))
        (directory / 'child.pid').write_text(str(child.pid))
        handlers = {}
        try:
            print(json.dumps({'pid': child.pid, 'app': str(target), 'session': directory.name}), flush=True)
            for sig in (signal.SIGTERM, signal.SIGINT):
                handlers[sig] = signal.signal(sig, lambda _sig, _frame: child.terminate())
            return child.wait()
        finally:
            for sig, handler in handlers.items():
                signal.signal(sig, handler)
            if child.poll() is None:
                child.terminate()
                child.wait()
            (Path(environment.get('TMPDIR') or tempfile.gettempdir()).resolve() / f'sonori-smoke-{child.pid}.json').unlink(missing_ok=True)


def finish_install(stage, source, remove_stage):
    failure = None
    stage_failed = False
    paths = [stage / 'VibeBuddy.app', stage / 'previous.bundle'] if remove_stage else []
    for app in [*paths, source]:
        try:
            stopped(app)
            unregister(app)
        except (OSError, ValueError, RuntimeError, subprocess.CalledProcessError) as error:
            print(f'Registration cleanup retained {app}: {error}', file=sys.stderr)
            if failure is None:
                failure = error
            stage_failed = stage_failed or app in paths
    if remove_stage and not stage_failed:
        try:
            shutil.rmtree(stage)
        except OSError as error:
            if failure is None:
                failure = error
    if failure is not None:
        raise failure


# launchd adds these to every App it starts, however it was opened.
LAUNCHD_NAMES = {'COMMAND_MODE', 'OSLogRateLimit', 'XPC_FLAGS', 'XPC_SERVICE_NAME', '__CFBundleIdentifier', '__CF_USER_TEXT_ENCODING'}


def login_environment():
    user = pwd.getpwuid(os.getuid())
    environment = {'HOME': user.pw_dir, 'USER': user.pw_name, 'LOGNAME': user.pw_name, 'SHELL': user.pw_shell,
                   'TMPDIR': os.confstr(_CS_DARWIN_USER_TEMP_DIR), 'PATH': '/usr/bin:/bin:/usr/sbin:/sbin'}
    agent = subprocess.run(['/bin/launchctl', 'getenv', 'SSH_AUTH_SOCK'], capture_output=True, text=True).stdout.strip()
    if agent:
        environment['SSH_AUTH_SOCK'] = agent
    return environment


def environment_names(pid):
    listing = subprocess.check_output(['/bin/ps', '-E', '-ww', '-o', 'command=', '-p', str(pid)], text=True, errors='replace')
    return set(re.findall(r'(?:^|\s)([A-Za-z_][A-Za-z0-9_]*)=', listing))


def launch(app):
    environment = login_environment()
    command('/usr/bin/open', app, env=environment)
    deadline = time.monotonic() + 10
    while not (pids := processes(app)):
        if time.monotonic() > deadline:
            raise RuntimeError(f'{app} is installed but did not start; start it from Finder')
        time.sleep(0.2)
    names = environment_names(pids[0])
    extra = names - set(environment) - LAUNCHD_NAMES
    if extra:
        raise RuntimeError(f'{app} is installed and running (pid {pids[0]}) with variables a login launch does not give it: '
                           f'{", ".join(sorted(extra))}; quit it and start it from Finder')
    print(f'Started {app} (pid {pids[0]}) with {", ".join(sorted(names))}', flush=True)
    return pids[0]


BACKUPS_KEPT = 3


def prune_backups(backups):
    zips = sorted((p for p in backups.glob('*.zip') if p.is_file() and not p.is_symlink()),
                  key=lambda p: p.stat().st_mtime, reverse=True)
    for old in zips[BACKUPS_KEPT:]:
        old.unlink()


def daily_locations():
    return Path.home() / 'Applications/VibeBuddy.app', SYSTEM_APP


def install(source, destination, apply=False):
    source = source.absolute()
    destination = destination.absolute()
    allowed = daily_locations()
    if destination not in allowed or destination.parent.resolve() != destination.parent:
        raise ValueError('Install only to ~/Applications/VibeBuddy.app or /Applications/VibeBuddy.app')
    for other in allowed:
        if other != destination and (other.exists() or other.is_symlink()):
            raise ValueError(f'Found another daily App at {other}; use a separately reviewed migration')
    if source.resolve() == destination.resolve():
        raise ValueError('Source is already the daily installation')
    metadata = info(source)
    stopped(source)
    stopped(destination)
    command('/usr/bin/codesign', '--verify', '--strict', source)
    require_stable_signature(source, destination)
    print(f'{"Install and start" if apply else "Preview only"}: {source} -> {destination} ({metadata.get("CFBundleShortVersionString")})', flush=True)
    if not apply:
        return
    destination.parent.mkdir(parents=True, exist_ok=True)
    with (destination.parent / '.sonori-install.lock').open('a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        stopped(destination)
        stage = Path(tempfile.mkdtemp(prefix='.sonori-install-', dir=destination.parent))
        candidate = stage / 'VibeBuddy.app'
        previous = stage / 'previous.bundle'
        replaced = False
        committed = False
        try:
            command('/usr/bin/ditto', source, candidate)
            command('/usr/bin/codesign', '--verify', '--strict', candidate)
            info(candidate)
            if destination.exists():
                info(destination)
                backups = destination.parent / '.VibeBuddy-backups'
                if backups.is_symlink():
                    raise ValueError('Redirected backup directory')
                backups.mkdir(exist_ok=True)
                backup = backups / (uuid.uuid4().hex + '.zip')
                partial = backup.with_suffix('.partial')
                command('/usr/bin/ditto', '-c', '-k', '--sequesterRsrc', '--keepParent', destination, partial)
                command('/usr/bin/unzip', '-tq', partial)
                partial.rename(backup)
                prune_backups(backups)
            stopped(destination)
            if destination.exists():
                destination.rename(previous)
            candidate.rename(destination)
            replaced = True
            command(LS, '-f', destination)
            committed = True
        except BaseException:
            if replaced:
                shutil.rmtree(destination)
            if previous.exists():
                previous.rename(destination)
                command(LS, '-f', destination)
            raise
        finally:
            pending = sys.exc_info()[1]
            try:
                finish_install(stage, source, committed or not previous.exists())
            except (OSError, ValueError, RuntimeError, subprocess.CalledProcessError) as error:
                if pending is None:
                    raise
                print(f'Additional cleanup failure: {error}', file=sys.stderr)
    launch(destination)


def start():
    home, system = daily_locations()
    installed = [app for app in (home, system) if app.exists() or app.is_symlink()]
    if len(installed) != 1:
        raise ValueError(f'Expected exactly one daily App at {home} or {system}')
    app, = installed
    info(app)
    if running := processes(app):
        raise ValueError(f'{app} is already running (pid {running[0]}); quit it yourself, then start it again')
    return launch(app)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest='action', required=True)
    verify = sub.add_parser('run')
    verify.add_argument('--app', type=Path, default=ROOT / 'dist/VibeBuddy.app')
    verify.add_argument('--preview', choices=['smoke', 'lineup', 'onboarding', 'hook'], default='lineup')
    verify.add_argument('--minutes', type=float, default=30, help='the QA App quits itself after this long')
    verify.add_argument('--open', action='append', default=[], choices=['settings', 'menu-panel'], help='also open this window at launch (repeatable)')
    verify.add_argument('--data-directory', type=Path, help='keep the isolated state here so a second QA launch finds it (restart checks)')
    verify.add_argument('--hook-port', type=int)
    verify.add_argument('--hook-token-file', type=Path)
    verify.add_argument('--pipeline-fixture', action='store_true')
    sub.add_parser('recover')
    installer = sub.add_parser('install')
    installer.add_argument('--app', required=True, type=Path)
    installer.add_argument('--destination', type=Path, default=Path.home() / 'Applications/VibeBuddy.app')
    installer.add_argument('--apply', action='store_true')
    sub.add_parser('start')
    args = parser.parse_args()
    try:
        if args.action == 'run':
            return run(args.app.absolute(), args.preview, args.minutes, args.open, args.data_directory and args.data_directory.absolute(), args.hook_port, args.hook_token_file, args.pipeline_fixture)
        if args.action == 'recover':
            recover(session_root())
        elif args.action == 'start':
            start()
        else:
            install(args.app, args.destination, args.apply)
        return 0
    except (OSError, ValueError, RuntimeError, subprocess.CalledProcessError) as error:
        parser.exit(1, f'{error}\n')


if __name__ == '__main__':
    raise SystemExit(main())
