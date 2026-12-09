#!/usr/bin/env python3
"""Owned verification sessions, explicit stopped-app installation and clean daily starts."""
import argparse
from contextlib import contextmanager
import copy
import datetime
import fcntl
import hashlib
import importlib.util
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
import urllib.parse
import uuid

ROOT = Path(__file__).resolve().parent.parent
LS = '/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister'
IDENTITY = 'com.vibebuddy.mac'
LEGACY_IDENTITY = 'com.sonori.agentvoice'
OWNER = 'sonori-app-lifecycle-v1'
# Fixed so computer-use grants (bound to the bundle ID) survive QA restarts.
QA_IDENTITY = IDENTITY + '.qa'
SYSTEM_APP = Path('/Applications/VibeBuddy.app')
LEGACY_SYSTEM_APP = Path('/Applications/Sonori.app')
HOOK_PORT = 9876
ICLOUD_CONTAINER = 'iCloud.com.vibebuddy.app'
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


def is_legacy_sonori_dock_tile(tile):
    if not isinstance(tile, dict):
        return False
    tile_data = tile.get('tile-data')
    if not isinstance(tile_data, dict):
        return False
    if tile_data.get('bundle-identifier') == LEGACY_IDENTITY:
        return True
    file_data = tile_data.get('file-data')
    url = file_data.get('_CFURLString') if isinstance(file_data, dict) else ''
    return isinstance(url, str) and (url.endswith('/Sonori.app/') or url.endswith('/Sonori.app'))


def plan_dock_cleanup(dock_data, mode, daily_app):
    if mode not in ('remove', 'replace'):
        raise ValueError(f'Unsupported clean-dock mode: {mode}')
    updated = copy.deepcopy(dock_data) if isinstance(dock_data, dict) else {}
    apps = updated.get('persistent-apps')
    if not isinstance(apps, list):
        return updated, []
    matched = [copy.deepcopy(tile) for tile in apps if is_legacy_sonori_dock_tile(tile)]
    if not matched:
        return updated, []
    has_vibebuddy = any(
        isinstance(tile, dict)
        and isinstance(tile.get('tile-data'), dict)
        and tile['tile-data'].get('bundle-identifier') == IDENTITY
        and not is_legacy_sonori_dock_tile(tile)
        for tile in apps
    )
    daily_url = None
    if mode == 'replace' and not has_vibebuddy:
        if daily_app is None or not daily_app.exists():
            raise ValueError('replace mode requires an installed daily VibeBuddy.app')
        daily_url = f'file://{urllib.parse.quote(str(daily_app.resolve()), safe="/")}/'
    next_apps = []
    replaced_one = False
    for tile in apps:
        if not is_legacy_sonori_dock_tile(tile):
            next_apps.append(tile)
            continue
        if mode == 'replace' and not has_vibebuddy and not replaced_one:
            tile_data = tile.setdefault('tile-data', {})
            tile_data['file-label'] = 'VibeBuddy'
            tile_data['bundle-identifier'] = IDENTITY
            tile_data.pop('book', None)
            tile_data.pop('file-mod-date', None)
            tile_data.pop('parent-mod-date', None)
            file_data = tile_data.setdefault('file-data', {})
            file_data['_CFURLString'] = daily_url
            file_data.pop('_CFURLAliasData', None)
            next_apps.append(tile)
            replaced_one = True
    updated['persistent-apps'] = next_apps
    return updated, matched


def export_dock_plist():
    raw = subprocess.check_output(['/usr/bin/defaults', 'export', 'com.apple.dock', '-'])
    data = plistlib.loads(raw)
    if not isinstance(data, dict):
        raise ValueError('Unexpected com.apple.dock plist structure')
    return data


def _write_plist_atomically(destination, payload):
    fd, tmp_name = tempfile.mkstemp(prefix='.dock-', suffix='.plist', dir=destination.parent)
    tmp_path = Path(tmp_name)
    try:
        with os.fdopen(fd, 'wb') as handle:
            handle.write(plistlib.dumps(payload, fmt=plistlib.FMT_XML))
        os.replace(tmp_path, destination)
    finally:
        tmp_path.unlink(missing_ok=True)


def _unique_daily_app():
    installed = [app for app in daily_locations() if app.exists() or app.is_symlink()]
    return installed[0] if len(installed) == 1 else None


def clean_dock(mode='remove', apply=False):
    dock_data = export_dock_plist()
    daily_app = _unique_daily_app()
    updated, matched = plan_dock_cleanup(dock_data, mode, daily_app)
    if not matched:
        print('clean-dock: 0 legacy Sonori Dock tiles found (no-op)', flush=True)
        return 0
    for tile in matched:
        tile_data = tile.get('tile-data', {})
        url = tile_data.get('file-data', {}).get('_CFURLString', '')
        label = tile_data.get('file-label', '')
        bid = tile_data.get('bundle-identifier', '')
        print(f'Matched Dock tile: label={label!r} bundle_id={bid!r} url={url!r}', flush=True)
    if not apply:
        print(f'Preview only ({mode}): {len(matched)} legacy Sonori Dock tile(s). Re-run with --apply to modify Dock.', flush=True)
        return 0
    apps_dir = Path.home() / 'Applications'
    backups = apps_dir / '.VibeBuddy-backups'
    if apps_dir.is_symlink() or backups.is_symlink():
        raise ValueError('Redirected backup directory')
    backups.mkdir(parents=True, exist_ok=True)
    stamp = datetime.datetime.now(datetime.timezone.utc).strftime('%Y%m%d-%H%M%S')
    backup_path = backups / f'dock-pre-cleanup-{stamp}.plist'
    _write_plist_atomically(backup_path, dock_data)
    fd, tmp_name = tempfile.mkstemp(prefix='vibebuddy-dock-', suffix='.plist')
    tmp_path = Path(tmp_name)
    try:
        with os.fdopen(fd, 'wb') as handle:
            handle.write(plistlib.dumps(updated, fmt=plistlib.FMT_XML))
        command('/usr/bin/defaults', 'import', 'com.apple.dock', tmp_path)
    finally:
        tmp_path.unlink(missing_ok=True)
    command('/usr/bin/killall', 'Dock')
    after = export_dock_plist()
    _, remaining = plan_dock_cleanup(after, 'remove', None)
    if remaining:
        raise RuntimeError(f'{len(remaining)} legacy Sonori Dock tile(s) still present after cleanup')
    print(f'clean-dock: applied ({mode}) to {len(matched)} tile(s); backup saved at {backup_path}', flush=True)
    return 0


def _load_resolve_signing():
    spec = importlib.util.spec_from_file_location(
        'resolve_signing', Path(__file__).with_name('resolve-signing.py')
    )
    module = importlib.util.module_from_spec(spec)
    assert spec.loader is not None
    spec.loader.exec_module(module)
    return module


def signing_cert_sha1(app):
    with tempfile.TemporaryDirectory(prefix='vibebuddy-cert-') as tmp:
        prefix = Path(tmp) / 'cert'
        subprocess.run(
            ['/usr/bin/codesign', '-dv', f'--extract-certificates={prefix}', str(app)],
            capture_output=True,
            text=True,
            check=True,
        )
        leaf = Path(f'{prefix}0')
        if not leaf.is_file():
            raise ValueError('No leaf signing certificate extracted from app')
        return hashlib.sha1(leaf.read_bytes()).hexdigest().upper()


def embedded_profile(profile_path):
    resolver = _load_resolve_signing()
    profile = resolver.decode_profile_file(profile_path)
    if profile is None:
        raise ValueError(f'Unable to decode provisioning profile: {profile_path}')
    return profile


def entitlements_plist(app):
    result = subprocess.run(
        ['/usr/bin/codesign', '-d', '--entitlements', ':-', str(app)],
        capture_output=True,
        check=True,
    )
    raw = result.stdout
    xml_start = raw.find(b'<?xml')
    payload = raw[xml_start:] if xml_start != -1 else raw
    data = plistlib.loads(payload)
    if not isinstance(data, dict):
        raise ValueError('Entitlements output is not a plist dictionary')
    return data


def validate_entitlements_dict(ent, expected_container=ICLOUD_CONTAINER):
    errors = []
    if not isinstance(ent, dict):
        return ['entitlements is not a dictionary']
    containers = ent.get('com.apple.developer.icloud-container-identifiers')
    if not isinstance(containers, list) or expected_container not in containers:
        errors.append(f'com.apple.developer.icloud-container-identifiers missing {expected_container}')
    services = ent.get('com.apple.developer.icloud-services')
    if not isinstance(services, list) or 'CloudKit' not in services:
        errors.append('com.apple.developer.icloud-services missing CloudKit')
    if ent.get('com.apple.developer.icloud-container-environment') != 'Production':
        errors.append('com.apple.developer.icloud-container-environment must be Production')
    keychain = ent.get('keychain-access-groups')
    if not isinstance(keychain, list) or not any(isinstance(item, str) and item for item in keychain):
        errors.append('keychain-access-groups empty or missing')
    return errors


def lsregister_dump():
    return subprocess.check_output([LS, '-dump'], text=True, errors='replace')


def parse_lsregister_bundles(dump_text):
    entries = []
    for block in re.split(r'\n-{10,}\n', dump_text):
        path_val = None
        ident_val = ''
        for line in block.splitlines():
            path_match = re.match(r'^path:\s+(.+?)(?:\s+\(0x[0-9a-fA-F]+\))?\s*$', line)
            if path_match and path_val is None:
                path_val = path_match.group(1).strip()
                continue
            ident_match = re.match(r'^identifier:\s+(\S+)\s*$', line)
            if ident_match and not ident_val:
                ident_val = ident_match.group(1).strip()
        if path_val is not None:
            entries.append((ident_val, path_val))
    return entries


def hook_listener_pids(port=HOOK_PORT):
    proc = subprocess.run(
        ['/usr/sbin/lsof', '-nP', f'-iTCP:{port}', '-sTCP:LISTEN'],
        capture_output=True,
        text=True,
        check=False,
    )
    listeners = []
    if proc.returncode != 0:
        return listeners
    for line in proc.stdout.splitlines()[1:]:
        parts = line.split()
        if len(parts) >= 9 and parts[1].isdigit():
            listeners.append((int(parts[1]), ' '.join(parts[8:])))
    return listeners


def _check_result(name, ok, detail, fix=''):
    return {'name': name, 'ok': ok, 'detail': detail, 'fix': '' if ok else fix}


def _doctor_daily_bundle():
    home_app, system_app = daily_locations()
    legacy_paths = (Path.home() / 'Applications/Sonori.app', LEGACY_SYSTEM_APP)
    found_daily = [p for p in (home_app, system_app) if p.exists() or p.is_symlink()]
    found_legacy = [p for p in legacy_paths if p.exists() or p.is_symlink()]
    issues = []
    valid_app = None
    meta = None
    if len(found_daily) != 1:
        issues.append(f'expected 1 daily VibeBuddy.app, found {len(found_daily)}')
    else:
        candidate = found_daily[0]
        try:
            meta = info(candidate)
            valid_app = candidate
        except (OSError, ValueError, plistlib.InvalidFileException) as error:
            issues.append(f'invalid daily bundle {candidate}: {error}')
    if found_legacy:
        issues.append(f'legacy Sonori.app still present: {", ".join(str(p) for p in found_legacy)}')
    if not issues and valid_app is not None and meta is not None:
        detail = f'{valid_app} ({meta.get("CFBundleShortVersionString", "?")} build {meta.get("CFBundleVersion", "?")})'
        return _check_result('daily_bundle', True, detail), valid_app
    return (
        _check_result(
            'daily_bundle',
            False,
            '; '.join(issues),
            'Install one VibeBuddy.app via app-lifecycle.py install --apply and remove legacy Sonori.app',
        ),
        valid_app,
    )


def _doctor_signature_and_entitlements(app):
    fix = f'{STABLE_BUILD} && python3 scripts/app-lifecycle.py install --app "$PWD/dist/VibeBuddy.app" --apply'
    if app is None:
        return _check_result('signature_and_entitlements', False, 'no valid daily bundle to verify', fix)
    issues = []
    verify = subprocess.run(['/usr/bin/codesign', '--verify', '--strict', str(app)], capture_output=True, text=True)
    if verify.returncode != 0:
        issues.append('codesign --verify --strict failed')
    try:
        req = requirement(app)
        if not req or req.startswith('cdhash'):
            issues.append('ad-hoc or missing designated requirement')
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        issues.append(f'requirement check failed: {error}')

    embedded = app / 'Contents/embedded.provisionprofile'
    leaf_sha1 = None
    if not embedded.is_file() or embedded.is_symlink():
        issues.append('missing Contents/embedded.provisionprofile')
    else:
        try:
            leaf_sha1 = signing_cert_sha1(app)
            profile = embedded_profile(embedded)
            now_utc = datetime.datetime.now(datetime.timezone.utc)
            if profile.expiration_utc is None or profile.expiration_utc <= now_utc:
                issues.append('embedded provisioning profile expired')
            if not profile.team_id or profile.app_id != f'{profile.team_id}.{IDENTITY}':
                issues.append(f'embedded profile app_id {profile.app_id!r} does not match {IDENTITY}')
            if ICLOUD_CONTAINER not in profile.icloud_containers and '*' not in profile.icloud_containers:
                issues.append(f'embedded profile missing {ICLOUD_CONTAINER}')
            if leaf_sha1 not in {sha.upper() for sha in profile.cert_sha1s}:
                issues.append(f'signing cert {leaf_sha1[:8]} not in embedded provisioning profile')
        except (OSError, ValueError, subprocess.CalledProcessError) as error:
            issues.append(f'certificate/profile match failed: {error}')

    try:
        ent = entitlements_plist(app)
        ent_errors = validate_entitlements_dict(ent)
        if ent_errors:
            issues.append(f'invalid entitlements: {", ".join(ent_errors)}')
    except (OSError, ValueError, plistlib.InvalidFileException, subprocess.CalledProcessError) as error:
        issues.append(f'entitlements inspection failed: {error}')

    if not issues:
        tag = leaf_sha1[:8] if leaf_sha1 else 'verified'
        return _check_result(
            'signature_and_entitlements',
            True,
            f'strict codesign + cert {tag} matches embedded profile + CloudKit/Keychain entitlements',
        )
    return _check_result('signature_and_entitlements', False, '; '.join(issues), fix)


def _doctor_launch_services(app):
    fix = 'python3 scripts/finish-app-registration.py --installed ~/Applications/VibeBuddy.app'
    try:
        bundles = parse_lsregister_bundles(lsregister_dump())
    except (OSError, subprocess.CalledProcessError) as error:
        return _check_result('launch_services', False, f'lsregister -dump failed: {error}', fix)
    issues = []
    expected_path = str(app.resolve()) if app is not None else None
    daily_registered = expected_path is not None and any(
        ident == IDENTITY and path == expected_path for ident, path in bundles
    )
    if not daily_registered:
        issues.append(f'daily {app or "VibeBuddy.app"} ({IDENTITY}) not registered in LaunchServices')
    legacy_entries = [path for ident, path in bundles if ident == LEGACY_IDENTITY]
    if legacy_entries:
        issues.append(f'{len(legacy_entries)} legacy {LEGACY_IDENTITY} registration(s)')
    dist_entries = [path for _, path in bundles if path.endswith('/dist/VibeBuddy.app')]
    if dist_entries:
        issues.append(f'{len(dist_entries)} checkout dist/VibeBuddy.app registration(s)')
    if not issues:
        return _check_result(
            'launch_services',
            True,
            f'registered {app}; 0 legacy {LEGACY_IDENTITY}; 0 checkout dist/VibeBuddy.app',
        )
    return _check_result('launch_services', False, '; '.join(issues), fix)


def _doctor_runtime_process(app):
    fix = 'Quit VibeBuddy and run: python3 scripts/app-lifecycle.py start'
    if app is None:
        return _check_result('runtime_process', False, 'no daily bundle installed', fix)
    try:
        pids = processes(app)
    except (OSError, subprocess.CalledProcessError) as error:
        return _check_result('runtime_process', False, f'process probe failed: {error}', fix)
    if not pids:
        return _check_result('runtime_process', False, f'{app} is not running', fix)
    issues = []
    if len(pids) > 1:
        issues.append(f'duplicate running daily instances (pids: {", ".join(str(p) for p in pids)})')
    allowed = set(login_environment()) | LAUNCHD_NAMES
    for pid in pids:
        try:
            extra = sorted(environment_names(pid) - allowed)
            if extra:
                issues.append(f'pid {pid} has non-login env vars: {", ".join(extra)}')
        except (OSError, subprocess.CalledProcessError) as error:
            issues.append(f'env probe failed for pid {pid}: {error}')
    listeners = hook_listener_pids(HOOK_PORT)
    bound = any(lpid in pids and f'127.0.0.1:{HOOK_PORT}' in endpoint for lpid, endpoint in listeners)
    if not bound:
        issues.append(f'pid {pids[0]} not listening on 127.0.0.1:{HOOK_PORT}')
    if not issues:
        return _check_result(
            'runtime_process',
            True,
            f'pid {pids[0]} running with clean login env and listening on 127.0.0.1:{HOOK_PORT}',
        )
    return _check_result('runtime_process', False, '; '.join(issues), fix)


def _doctor_state_migration():
    state_path = Path.home() / 'Library/Application Support/VibeBuddy/state.json'
    fix = 'Launch VibeBuddy once to initialize or migrate ~/Library/Application Support/VibeBuddy/state.json'
    if not state_path.is_file():
        return _check_result('state_migration', False, f'missing {state_path}', fix)
    try:
        data = json.loads(state_path.read_text(encoding='utf-8'))
    except (OSError, json.JSONDecodeError) as error:
        return _check_result('state_migration', False, f'invalid JSON in {state_path}: {error}', fix)
    if not isinstance(data, dict):
        return _check_result('state_migration', False, f'{state_path} is not a JSON object', fix)
    return _check_result('state_migration', True, f'{state_path} valid JSON dict')


def _doctor_dock_clean():
    fix = 'python3 scripts/app-lifecycle.py clean-dock --mode remove --apply'
    try:
        dock_data = export_dock_plist()
    except (OSError, ValueError, subprocess.CalledProcessError, plistlib.InvalidFileException) as error:
        return _check_result('dock_clean', False, f'unable to inspect Dock: {error}', fix)
    _, matched = plan_dock_cleanup(dock_data, 'remove', None)
    if not matched:
        return _check_result('dock_clean', True, '0 legacy Sonori Dock tiles')
    return _check_result('dock_clean', False, f'{len(matched)} legacy Sonori Dock tile(s) present', fix)


def _doctor_rollback_ready():
    legacy_dir = Path.home() / 'Library/Application Support/Sonori'
    if not legacy_dir.exists():
        return _check_result('rollback_ready', True, 'no legacy Sonori directory (clean install)')
    legacy_state = legacy_dir / 'state.json'
    fix = 'Restore ~/Library/Application Support/Sonori/state.json from backup before rollback'
    if not legacy_state.is_file():
        return _check_result('rollback_ready', False, f'{legacy_dir} exists without state.json', fix)
    try:
        data = json.loads(legacy_state.read_text(encoding='utf-8'))
    except (OSError, json.JSONDecodeError) as error:
        return _check_result('rollback_ready', False, f'invalid legacy {legacy_state}: {error}', fix)
    if not isinstance(data, dict):
        return _check_result('rollback_ready', False, f'legacy {legacy_state} is not a JSON object', fix)
    return _check_result('rollback_ready', True, f'legacy {legacy_state} intact')


def collect_doctor_checks():
    bundle_check, daily_app = _doctor_daily_bundle()
    return [
        bundle_check,
        _doctor_signature_and_entitlements(daily_app),
        _doctor_launch_services(daily_app),
        _doctor_runtime_process(daily_app),
        _doctor_state_migration(),
        _doctor_dock_clean(),
        _doctor_rollback_ready(),
    ]


def doctor(as_json=False):
    checks = collect_doctor_checks()
    passed = sum(1 for item in checks if item['ok'])
    total = len(checks)
    all_ok = passed == total
    if as_json:
        print(
            json.dumps(
                {'ok': all_ok, 'passed': passed, 'total': total, 'checks': checks},
                ensure_ascii=False,
                indent=2,
            ),
            flush=True,
        )
    else:
        for item in checks:
            tag = 'PASS' if item['ok'] else 'FAIL'
            suffix = f" (fix: {item['fix']})" if not item['ok'] and item['fix'] else ''
            print(f"[{tag}] {item['name']}: {item['detail']}{suffix}", flush=True)
        status = 'GREEN' if all_ok else 'FAILED'
        print(f'doctor: {passed}/{total} {status}', flush=True)
    return 0 if all_ok else 1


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
    doc_cmd = sub.add_parser('doctor')
    doc_cmd.add_argument('--json', action='store_true')
    dock_cmd = sub.add_parser('clean-dock')
    dock_cmd.add_argument('--mode', choices=['remove', 'replace'], default='remove')
    dock_cmd.add_argument('--apply', action='store_true')
    args = parser.parse_args()
    try:
        if args.action == 'run':
            return run(args.app.absolute(), args.preview, args.minutes, args.open, args.data_directory and args.data_directory.absolute(), args.hook_port, args.hook_token_file, args.pipeline_fixture)
        if args.action == 'recover':
            recover(session_root())
        elif args.action == 'start':
            start()
        elif args.action == 'doctor':
            return doctor(as_json=args.json)
        elif args.action == 'clean-dock':
            return clean_dock(mode=args.mode, apply=args.apply)
        else:
            install(args.app, args.destination, args.apply)
        return 0
    except (OSError, ValueError, RuntimeError, subprocess.CalledProcessError) as error:
        parser.exit(1, f'{error}\n')


if __name__ == '__main__':
    raise SystemExit(main())
