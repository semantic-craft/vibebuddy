#!/usr/bin/env python3
"""Owned verification sessions and explicit, stopped-app installation."""
import argparse
from contextlib import contextmanager
import fcntl
import json
import os
from pathlib import Path
import plistlib
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import uuid

ROOT = Path(__file__).resolve().parent.parent
LS = '/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister'
IDENTITY = 'com.sonori.agentvoice'
OWNER = 'sonori-app-lifecycle-v1'
# Fixed so computer-use grants (bound to the bundle ID) survive QA restarts.
# Data isolation does not depend on it: each process makes its own
# SonoriUISmoke-<UUID> defaults domain and inbox (VerificationSession).
QA_IDENTITY = IDENTITY + '.qa'
SYSTEM_APP = Path('/Applications/Sonori.app')


def command(*args):
    return subprocess.run([str(x) for x in args], check=True)


def info(app):
    if app.is_symlink() or not app.is_dir():
        raise ValueError('Expected a real App directory')
    value = plistlib.loads((app / 'Contents/Info.plist').read_bytes())
    if value.get('CFBundleIdentifier') != IDENTITY or value.get('CFBundleExecutable') != 'Sonori':
        raise ValueError('Unexpected App identity/executable')
    return value


def stopped(app):
    processes = subprocess.check_output(['/bin/ps', '-axo', 'comm='], text=True)
    contents = (app / 'Contents').resolve()
    if any(contents in Path(line.strip()).resolve().parents for line in processes.splitlines() if line.strip().startswith('/')):
        raise ValueError(f'App is running; quit it yourself before installation: {app}')


def requirement(app):
    """The designated requirement Keychain items and privacy grants trust."""
    result = subprocess.run(['/usr/bin/codesign', '-d', '-r-', str(app)], capture_output=True, text=True, check=True)
    text = result.stdout + result.stderr
    # Ad hoc signatures print an implicit requirement: `# designated => cdhash H"…"`.
    lines = (line.removeprefix('# ') for line in text.splitlines())
    return next((line.split('=>', 1)[1].strip() for line in lines if line.startswith('designated =>')), '')


STABLE_BUILD = 'SONORI_SIGN_IDENTITY=auto bash scripts/build-app.sh (or bash scripts/build-development-app.sh <project>)'


def require_stable_signature(source, destination):
    # Ad hoc requirements are the per-build cdhash: every install would ask for the
    # login keychain password again (#156, 2026-10-19).
    candidate = requirement(source)
    if not candidate or candidate.startswith('cdhash'):
        raise ValueError(f'{source} is ad hoc signed; Keychain would ask for the login password after every install. Build it with {STABLE_BUILD}')
    if destination.exists():
        installed = requirement(destination)
        if installed and not installed.startswith('cdhash') and installed != candidate:
            raise ValueError(f'{source} is signed by a different identity than {destination}; Keychain grants would be lost. '
                             f'Sign with the installed identity: {installed}')


def unregister(app):
    # Not-registered is already the desired state. Other errors keep recovery evidence.
    result = subprocess.run([LS, '-u', str(app)], capture_output=True, text=True)
    if result.returncode and '-10814' not in result.stdout + result.stderr:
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
                app = directory / 'Sonori QA.app'
                stopped(app)
                unregister(app)
                shutil.rmtree(directory)
        except (OSError, ValueError, RuntimeError, subprocess.CalledProcessError) as error:
            print(f'Recovery retained {directory}: {error}', flush=True)
            if failure is None:
                failure = error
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
        raise ValueError('Another Sonori QA instance is running; quit it first') from None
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
    target = directory / 'Sonori QA.app'
    try:
        command('/usr/bin/ditto', app, target)
        metadata = info(target)
        metadata.update(CFBundleIdentifier=QA_IDENTITY,
                        CFBundleName='Sonori QA', CFBundleDisplayName='Sonori QA')
        (target / 'Contents/Info.plist').write_bytes(plistlib.dumps(metadata))
        # QA never loads the development environment, even if its source was a dev bundle.
        (target / 'Contents/Resources/DevelopmentEnvironment.plist').unlink(missing_ok=True)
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


SOURCE_INPUTS = ('Sources', 'Package.swift', 'Package.resolved')


def stale_build(app, root=ROOT):
    """A source file newer than the built executable, or None. Only for this checkout's dist/."""
    if not app.resolve().is_relative_to((root / 'dist').resolve()):
        return None
    built = (app / 'Contents/MacOS/Sonori').stat().st_mtime
    for name in SOURCE_INPUTS:
        base = root / name
        for path in ([base] if base.is_file() else base.rglob('*.swift') if base.is_dir() else []):
            if path.stat().st_mtime > built:
                return path
    return None


def run(app, preview, minutes=30, open_windows=(), data_directory=None):
    # A failed build leaves the previous App in dist/; running it would test old code (2026-10-19).
    newer = stale_build(app)
    if newer is not None:
        raise ValueError(f'{app} is older than {newer}; run bash scripts/build-app.sh first')
    with qa_bundle(app) as (target, locks, directory):
        environment = {key: os.environ[key] for key in ('PATH', 'HOME', 'TMPDIR', 'LANG') if key in os.environ}
        # The App quits itself after this many seconds, so a forgotten QA copy never lingers.
        arguments = ['--ui-smoke-test', '--qa-lifetime-seconds', str(int(minutes * 60))]
        if preview != 'smoke':
            arguments.append('--' + preview + '-preview')
        # QA-only windows to open at launch (settings, a hosted copy of the menu bar panel).
        arguments.extend('--open-' + name for name in open_windows)
        # Restart-recovery checks (#264): keep the isolated state between two QA launches. The
        # directory is the caller's; the credentials and preferences stay in memory as always.
        if data_directory is not None:
            arguments.extend(['--data-directory', str(data_directory)])
        # The child inherits both locks: killing only the wrapper cannot reclaim a live App
        # or let a second QA instance start beside it.
        child = subprocess.Popen([str(target / 'Contents/MacOS/Sonori'), *arguments],
                                 env=environment, pass_fds=tuple(lock.fileno() for lock in locks))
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


def finish_install(stage, source, remove_stage):
    failure = None
    stage_failed = False
    paths = [stage / 'Sonori.app', stage / 'previous.bundle'] if remove_stage else []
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


BACKUPS_KEPT = 3


def prune_backups(backups):
    # Keep the newest few install backups; older ones only take space (33 had piled up).
    zips = sorted((p for p in backups.glob('*.zip') if p.is_file() and not p.is_symlink()),
                  key=lambda p: p.stat().st_mtime, reverse=True)
    for old in zips[BACKUPS_KEPT:]:
        old.unlink()


def install(source, destination, apply=False):
    source = source.absolute()
    destination = destination.absolute()
    allowed = (Path.home() / 'Applications/Sonori.app', SYSTEM_APP)
    if destination not in allowed or destination.parent.resolve() != destination.parent:
        raise ValueError('Install only to ~/Applications/Sonori.app or /Applications/Sonori.app')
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
    print(f'{"Install" if apply else "Preview only"}: {source} -> {destination} ({metadata.get("CFBundleShortVersionString")})', flush=True)
    if not apply:
        return
    destination.parent.mkdir(parents=True, exist_ok=True)
    # Serialize installers; never store locks or staging in application data.
    with (destination.parent / '.sonori-install.lock').open('a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        stopped(destination)
        stage = Path(tempfile.mkdtemp(prefix='.sonori-install-', dir=destination.parent))
        candidate = stage / 'Sonori.app'
        previous = stage / 'previous.bundle'
        replaced = False
        committed = False
        try:
            command('/usr/bin/ditto', source, candidate)
            command('/usr/bin/codesign', '--verify', '--strict', candidate)
            info(candidate)
            if destination.exists():
                info(destination)
                backups = destination.parent / '.Sonori-backups'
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
            # Preserve rollback failures and their retained previous installation.
            pending = sys.exc_info()[1]
            try:
                finish_install(stage, source, committed or not previous.exists())
            except (OSError, ValueError, RuntimeError, subprocess.CalledProcessError) as error:
                if pending is None:
                    raise
                print(f'Additional cleanup failure: {error}', file=sys.stderr)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest='action', required=True)
    verify = sub.add_parser('run')
    verify.add_argument('--app', type=Path, default=ROOT / 'dist/Sonori.app')
    verify.add_argument('--preview', choices=['smoke', 'lineup', 'onboarding'], default='lineup')
    verify.add_argument('--minutes', type=float, default=30, help='the QA App quits itself after this long')
    verify.add_argument('--open', action='append', default=[], choices=['settings', 'menu-panel'], help='also open this window at launch (repeatable)')
    verify.add_argument('--data-directory', type=Path, help='keep the isolated state here so a second QA launch finds it (restart checks)')
    sub.add_parser('recover')
    installer = sub.add_parser('install')
    installer.add_argument('--app', required=True, type=Path)
    installer.add_argument('--destination', type=Path, default=Path.home() / 'Applications/Sonori.app')
    installer.add_argument('--apply', action='store_true')
    args = parser.parse_args()
    try:
        if args.action == 'run':
            return run(args.app.absolute(), args.preview, args.minutes, args.open, args.data_directory and args.data_directory.absolute())
        if args.action == 'recover':
            recover(session_root())
        else:
            install(args.app, args.destination, args.apply)
        return 0
    except (OSError, ValueError, RuntimeError, subprocess.CalledProcessError) as error:
        parser.exit(1, f'{error}\n')


if __name__ == '__main__':
    raise SystemExit(main())
