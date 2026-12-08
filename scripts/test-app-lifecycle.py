#!/usr/bin/env python3
"""Behavior regressions use temporary fake bundles; never install the real App."""
import sys
sys.dont_write_bytecode = True

import importlib.util
import json
import os
from pathlib import Path
import plistlib
import shutil
import subprocess
import tempfile
import unittest
from unittest.mock import patch
import fcntl

spec = importlib.util.spec_from_file_location('lifecycle', Path(__file__).with_name('app-lifecycle.py'))
life = importlib.util.module_from_spec(spec)
spec.loader.exec_module(life)
native_spec = importlib.util.spec_from_file_location('native', Path(__file__).with_name('test-app-lifecycle-native.py'))
native = importlib.util.module_from_spec(native_spec)
native_spec.loader.exec_module(native)


STABLE = 'identifier "com.vibebuddy.mac" and anchor apple generic and certificate leaf[subject.CN] = "Apple Development: Fixture"'


class LifecycleTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name).resolve()
        self.source = self.root / 'build/VibeBuddy.app'
        self.daily = self.root / 'Applications/VibeBuddy.app'
        for app, value in ((self.source, 'new'), (self.daily, 'old')):
            (app / 'Contents/MacOS').mkdir(parents=True)
            (app / 'Contents/MacOS/VibeBuddy').write_text(value)
            (app / 'Contents/Info.plist').write_bytes(plistlib.dumps({
                'CFBundleIdentifier': life.IDENTITY, 'CFBundleExecutable': 'VibeBuddy',
                'CFBundleShortVersionString': '2.0.0'}))
        p = patch.object(Path, 'home', return_value=self.root)
        p.start(); self.addCleanup(p.stop)
        self.requirements = {}
        signed = patch.object(life, 'requirement', create=True, side_effect=lambda app: self.requirements.get(app, STABLE))
        signed.start(); self.addCleanup(signed.stop)
        launcher = patch.object(life, 'launch', create=True, return_value=4242)
        self.launch = launcher.start(); self.addCleanup(launcher.stop)
        self.commands = []

    @patch.object(life, 'stopped')
    @patch.object(life, 'unregister')
    def test_ad_hoc_candidate_is_refused_before_mutation(self, unregister, stopped):
        self.requirements[self.source.absolute()] = 'cdhash H"0123456789abcdef0123456789abcdef01234567"'
        with patch.object(life, 'command', side_effect=self.command), self.assertRaisesRegex(ValueError, 'ad hoc.*SONORI_SIGN_IDENTITY=auto'):
            life.install(self.source, self.daily, True)
        self.assertEqual([a for a in self.commands if a[0] != '/usr/bin/codesign'], [])
        self.assertEqual((self.daily / 'Contents/MacOS/VibeBuddy').read_text(), 'old')

    @patch.object(life, 'stopped')
    @patch.object(life, 'unregister')
    def test_switching_away_from_installed_identity_is_refused(self, unregister, stopped):
        self.requirements[self.daily.absolute()] = STABLE.replace('Fixture', 'Someone Else')
        with patch.object(life, 'command', side_effect=self.command), self.assertRaisesRegex(ValueError, 'different identity'):
            life.install(self.source, self.daily, True)
        self.assertEqual((self.daily / 'Contents/MacOS/VibeBuddy').read_text(), 'old')

    def command(self, *args):
        self.commands.append(args)
        if args[0] == '/usr/bin/ditto':
            if '-c' in args:
                Path(args[-1]).write_bytes(b'archive fixture')
            else:
                shutil.copytree(args[1], args[2])

    @patch.object(life, 'stopped')
    @patch.object(life, 'unregister')
    def test_default_install_is_read_only(self, unregister, stopped):
        with patch.object(life, 'command', side_effect=self.command):
            life.install(self.source, self.daily)
        self.assertEqual((self.daily / 'Contents/MacOS/VibeBuddy').read_text(), 'old')
        self.assertEqual(len(self.commands), 1)
        self.assertFalse((self.daily.parent / '.VibeBuddy-backups').exists())
        unregister.assert_not_called()
        self.launch.assert_not_called()

    @patch.object(life, 'stopped', side_effect=ValueError('running'))
    @patch.object(life, 'command')
    def test_running_install_refuses_before_mutation(self, command, stopped):
        with self.assertRaisesRegex(ValueError, 'running'):
            life.install(self.source, self.daily, True)
        command.assert_not_called()

    @patch.object(life, 'stopped')
    @patch.object(life, 'unregister')
    def test_install_archives_old_bundle_and_registers_only_daily(self, unregister, stopped):
        with patch.object(life, 'command', side_effect=self.command):
            life.install(self.source, self.daily, True)
        self.assertEqual((self.daily / 'Contents/MacOS/VibeBuddy').read_text(), 'new')
        backups = list((self.daily.parent / '.VibeBuddy-backups').iterdir())
        self.assertEqual([p.suffix for p in backups], ['.zip'])
        self.assertEqual([a for a in self.commands if a[0] == life.LS], [(life.LS, '-f', self.daily)])
        self.assertFalse(list(self.daily.parent.glob('.sonori-install-*')))
        self.assertTrue(self.source.exists())
        self.launch.assert_called_once_with(self.daily)

    @patch.object(life, 'stopped')
    @patch.object(life, 'unregister')
    def test_install_keeps_only_newest_backups(self, unregister, stopped):
        backups = self.daily.parent / '.VibeBuddy-backups'; backups.mkdir()
        for index in range(5):
            old = backups / f'old-{index}.zip'; old.write_text('x')
            os.utime(old, (1_000_000 + index, 1_000_000 + index))
        with patch.object(life, 'command', side_effect=self.command):
            life.install(self.source, self.daily, True)
        kept = sorted(p.name for p in backups.glob('*.zip'))
        self.assertEqual(len(kept), life.BACKUPS_KEPT)
        self.assertIn('old-4.zip', kept, 'the newest older backups stay')
        self.assertNotIn('old-0.zip', kept)

    @patch.object(life, 'stopped')
    @patch.object(life, 'unregister')
    def test_registration_failure_restores_old_app(self, unregister, stopped):
        failed = False
        def execute(*args):
            nonlocal failed
            if args[0] == life.LS and not failed:
                failed = True
                raise OSError('registration failed')
            self.command(*args)
        with patch.object(life, 'command', side_effect=execute):
            with self.assertRaises(OSError):
                life.install(self.source, self.daily, True)
        self.assertEqual((self.daily / 'Contents/MacOS/VibeBuddy').read_text(), 'old')

    def test_start_launches_the_installed_daily_app(self):
        with patch.object(life, 'SYSTEM_APP', self.root / 'System/VibeBuddy.app'), patch.object(life, 'processes', return_value=[]):
            self.assertEqual(life.start(), 4242)
        self.launch.assert_called_once_with(self.daily)

    def test_start_refuses_a_running_daily_app(self):
        with patch.object(life, 'SYSTEM_APP', self.root / 'System/VibeBuddy.app'), patch.object(life, 'processes', return_value=[51058]):
            with self.assertRaisesRegex(ValueError, 'already running.*51058'):
                life.start()
        self.launch.assert_not_called()

    def owned(self):
        directory = self.root / ('a' * 32)
        directory.mkdir()
        (directory / 'owner.json').write_text(json.dumps({'owner': life.OWNER, 'id': directory.name}))
        (directory / 'VibeBuddy QA.app').mkdir()
        return directory

    @patch.object(life, 'stopped')
    @patch.object(life, 'unregister')
    def test_recovery_skips_live_lease_then_removes_abandoned_session(self, unregister, stopped):
        directory = self.owned()
        with (directory / 'lease').open('a') as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            life.recover(self.root)
            self.assertTrue(directory.exists())
            unregister.assert_not_called()
        life.recover(self.root)
        self.assertFalse(directory.exists())
        unregister.assert_called_once_with(directory / 'VibeBuddy QA.app')

    @patch.object(life, 'stopped')
    @patch.object(life, 'unregister')
    def test_recovery_unlinks_orphan_smoke_report(self, unregister, stopped):
        sessions = self.root / 'sessions'; sessions.mkdir()
        directory = sessions / ('c' * 32)
        directory.mkdir()
        (directory / 'owner.json').write_text(json.dumps({'owner': life.OWNER, 'id': directory.name}))
        (directory / 'VibeBuddy QA.app').mkdir()
        (directory / 'child.pid').write_text('999')
        smoke = self.root / 'sonori-smoke-999.json'
        smoke.write_text('{}')
        life.recover(sessions)
        self.assertFalse(directory.exists())
        self.assertFalse(smoke.exists())
        unregister.assert_called_once_with(directory / 'VibeBuddy QA.app')

    def test_recovery_sweeps_dead_smoke_report_without_session_directory(self):
        sessions = self.root / 'sessions'; sessions.mkdir()
        dead_smoke = self.root / 'sonori-smoke-999999.json'
        dead_smoke.write_text('{}')
        live_smoke = self.root / f'sonori-smoke-{os.getpid()}.json'
        live_smoke.write_text('{}')
        life.recover(sessions)
        self.assertFalse(dead_smoke.exists())
        self.assertTrue(live_smoke.exists())

    @patch.object(life, 'stopped')
    @patch.object(life, 'unregister', side_effect=RuntimeError('denied'))
    def test_failed_cleanup_retains_owned_record_for_retry(self, unregister, stopped):
        directory = self.owned()
        with self.assertRaises(RuntimeError):
            life.recover(self.root)
        self.assertTrue((directory / 'owner.json').exists())

    @patch.object(life, 'unregister')
    def test_recovery_does_not_touch_unowned_or_redirected_paths(self, unregister):
        directory = self.owned()
        (directory / 'owner.json').write_text('{}')
        (self.root / ('b' * 32)).symlink_to(directory, target_is_directory=True)
        life.recover(self.root)
        unregister.assert_not_called()
        self.assertTrue(directory.exists())

    @patch.object(life, 'command')
    def test_wrong_identity_and_symlink_install_are_rejected(self, command):
        (self.source / 'Contents/Info.plist').write_bytes(plistlib.dumps({'CFBundleIdentifier': 'qa'}))
        with self.assertRaises(ValueError):
            life.install(self.source, self.daily, True)
        command.assert_not_called()

    def test_run_refuses_a_dist_app_older_than_its_sources(self):
        root = self.root / 'checkout'
        app = root / 'dist/VibeBuddy.app'
        (app / 'Contents/MacOS').mkdir(parents=True)
        (app / 'Contents/MacOS/VibeBuddy').write_text('old build')
        (root / 'crates/sonori-ui/src').mkdir(parents=True)
        source = root / 'crates/sonori-ui/src/lib.rs'; source.write_text('new code')
        os.utime(app / 'Contents/MacOS/VibeBuddy', (1_000_000, 1_000_000))
        self.assertEqual(life.stale_build(app, root), source)
        os.utime(source, (999_000, 999_000))
        self.assertIsNone(life.stale_build(app, root), 'a build newer than every source runs')
        self.assertIsNone(life.stale_build(self.source, root), 'Apps outside dist/ are not checked')
        with patch.object(life, 'stale_build', return_value=source), patch.object(life, 'qa_bundle') as bundle:
            with self.assertRaisesRegex(ValueError, 'build-app.sh'):
                life.run(app, 'lineup')
            bundle.assert_not_called()

    @patch.object(life, 'session_root')
    @patch.object(life, 'command')
    def test_qa_arguments_identity_environment_and_cleanup(self, command, session_root):
        sessions = self.root / 'sessions'; sessions.mkdir()
        session_root.return_value = sessions
        captured = {}
        def spawn(argv, **kwargs):
            captured.update(argv=argv, **kwargs)
            target = Path(argv[0]).parents[2]
            metadata = plistlib.loads((target / 'Contents/Info.plist').read_bytes())
            self.assertEqual(metadata['CFBundleIdentifier'], 'com.vibebuddy.mac.qa')
            self.assertEqual(metadata['CFBundleDisplayName'], 'VibeBuddy QA')
            self.assertNotIn('XAI_API_KEY', kwargs['env'])
            self.assertEqual(len(kwargs['pass_fds']), 2)
            (self.root / 'sonori-smoke-123.json').write_text('{}')
            class Child:
                pid = 123
                def wait(self): return 0
                def poll(self): return 0
            return Child()
        command.side_effect = self.command
        with patch.dict(os.environ, {'TMPDIR': str(self.root)}), patch.object(life.subprocess, 'Popen', side_effect=spawn), patch.object(life, 'unregister') as unregister:
            self.assertEqual(life.run(self.source, 'lineup'), 0)
        self.assertFalse((self.root / 'sonori-smoke-123.json').exists())
        self.assertEqual(captured['argv'][1:], ['--ui-smoke-test', '--qa-lifetime-seconds', '1800', '--lineup-preview'])
        self.assertEqual([p.name for p in sessions.iterdir()], ['qa.lock'])
        unregister.assert_called_once()

    @patch.object(life, 'session_root')
    @patch.object(life, 'command')
    def test_second_qa_instance_is_refused_while_first_runs(self, command, session_root):
        sessions = self.root / 'sessions'; sessions.mkdir()
        session_root.return_value = sessions
        command.side_effect = self.command
        with patch.object(life, 'unregister'):
            with life.qa_bundle(self.source) as (first, _, _):
                with self.assertRaisesRegex(ValueError, 'Another VibeBuddy QA instance'):
                    with life.qa_bundle(self.source):
                        pass
                self.assertTrue(first.exists())
            with life.qa_bundle(self.source):
                pass


class ReviewRegressions(unittest.TestCase):
    setUp = LifecycleTests.setUp
    command = LifecycleTests.command
    owned = LifecycleTests.owned

    @patch.object(life, 'stopped')
    @patch.object(life, 'unregister')
    def test_other_daily_location_refuses_before_mutation(self, unregister, stopped):
        other = self.root / 'SystemApplications/VibeBuddy.app'
        other.mkdir(parents=True)
        with patch.object(life, 'SYSTEM_APP', other, create=True), patch.object(life, 'command') as command:
            with self.assertRaisesRegex(ValueError, 'another daily'):
                life.install(self.source, self.daily, True)
        command.assert_not_called()
        self.assertEqual((self.daily / 'Contents/MacOS/VibeBuddy').read_text(), 'old')

    def test_running_aliases_are_recognized_on_both_sides(self):
        alias = self.root / 'alias'
        alias.symlink_to(self.source.parent, target_is_directory=True)
        paths = [self.source, self.source.parent / '../build/VibeBuddy.app', alias / 'VibeBuddy.app']
        for requested in paths:
            for observed in paths:
                with self.subTest(requested=requested, observed=observed):
                    with patch.object(life.subprocess, 'check_output', return_value=f'  123 {observed}/Contents/MacOS/VibeBuddy'):
                        with self.assertRaisesRegex(ValueError, 'running'):
                            life.stopped(requested)

    @patch.object(life, 'stopped')
    def test_recovery_continues_after_first_error(self, stopped):
        first = self.owned()
        second = self.root / ('b' * 32)
        shutil.copytree(first, second)
        (second / 'owner.json').write_text(json.dumps({'owner': life.OWNER, 'id': second.name}))
        failure = RuntimeError('first failed')
        def unregister(app):
            if app.parent == first:
                raise failure
        with patch.object(life, 'unregister', side_effect=unregister):
            with self.assertRaises(RuntimeError) as caught:
                life.recover(self.root)
        self.assertIs(caught.exception, failure)
        self.assertTrue(first.exists())
        self.assertFalse(second.exists())

    @patch.object(life, 'stopped')
    def test_install_cleanup_attempts_all_paths_and_retains_stage(self, stopped):
        attempted = []
        failure = RuntimeError('candidate failed')
        def unregister(app):
            attempted.append(app)
            if app.name == 'VibeBuddy.app' and app.parent.name.startswith('.sonori-install-'):
                raise failure
        with patch.object(life, 'command', side_effect=self.command), patch.object(life, 'unregister', side_effect=unregister):
            with self.assertRaises(RuntimeError) as caught:
                life.install(self.source, self.daily, True)
        self.assertIs(caught.exception, failure)
        self.assertIn(self.source, attempted)
        self.assertTrue(any(p.name == 'previous.bundle' for p in attempted))
        self.assertTrue(list(self.daily.parent.glob('.sonori-install-*')))
        self.assertEqual((self.daily / 'Contents/MacOS/VibeBuddy').read_text(), 'new')

    def test_process_probe_error_does_not_skip_other_cleanup(self):
        first = self.owned()
        second = self.root / ('b' * 32)
        shutil.copytree(first, second)
        (second / 'owner.json').write_text(json.dumps({'owner': life.OWNER, 'id': second.name}))
        failure = subprocess.CalledProcessError(1, 'ps')
        def stopped(app):
            if app.parent == first:
                raise failure
        with patch.object(life, 'stopped', side_effect=stopped), patch.object(life, 'unregister') as unregister:
            with self.assertRaises(subprocess.CalledProcessError) as caught:
                life.recover(self.root)
        self.assertIs(caught.exception, failure)
        self.assertTrue(first.exists())
        self.assertFalse(second.exists())
        unregister.assert_called_once_with(second / 'VibeBuddy QA.app')

    def test_install_error_survives_process_probe_cleanup_error(self):
        primary = OSError('copy failed')
        def execute(*args):
            if args[0] == '/usr/bin/ditto':
                raise primary
        def stopped(app):
            if app.parent.name.startswith('.sonori-install-'):
                raise subprocess.CalledProcessError(1, 'ps')
        with patch.object(life, 'command', side_effect=execute), patch.object(life, 'stopped', side_effect=stopped), patch.object(life, 'unregister') as unregister:
            with self.assertRaises(OSError) as caught:
                life.install(self.source, self.daily, True)
        self.assertIs(caught.exception, primary)
        unregister.assert_called_once_with(self.source)
        self.assertEqual((self.daily / 'Contents/MacOS/VibeBuddy').read_text(), 'old')


class LaunchTests(unittest.TestCase):
    def setUp(self):
        self.daily = Path('/fixture/Applications/VibeBuddy.app')
        self.opened = []
        inherited = patch.dict(os.environ, {'XAI_API_KEY': 'fixture-secret', 'SONORI_DEVELOPMENT_CREDENTIALS': '1', 'PNPM_HOME': '/fixture'})
        inherited.start(); self.addCleanup(inherited.stop)
        opener = patch.object(life, 'command', side_effect=lambda *args, env=None: self.opened.append((args, env)))
        opener.start(); self.addCleanup(opener.stop)
        found = patch.object(life, 'processes', create=True, return_value=[4242])
        found.start(); self.addCleanup(found.stop)

    def test_daily_app_gets_only_the_login_variables(self):
        started = {'COMMAND_MODE', 'HOME', 'LOGNAME', 'PATH', 'SHELL', 'TMPDIR', 'USER', 'XPC_FLAGS', '__CFBundleIdentifier'}
        with patch.object(life, 'environment_names', create=True, return_value=started):
            self.assertEqual(life.launch(self.daily), 4242)
        (args, env), = self.opened
        self.assertEqual(args, ('/usr/bin/open', self.daily))
        self.assertTrue({'HOME', 'PATH', 'TMPDIR'} <= set(env) <= {'HOME', 'USER', 'LOGNAME', 'SHELL', 'TMPDIR', 'SSH_AUTH_SOCK', 'PATH'})

    def test_other_variables_in_the_started_app_are_named_without_values(self):
        listing = f'{self.daily}/Contents/MacOS/VibeBuddy HOME=/Users/fixture PATH=/usr/bin XPC_FLAGS=0x0 XAI_API_KEY=fixture-secret\n'
        with patch.object(life.subprocess, 'check_output', return_value=listing):
            with self.assertRaisesRegex(RuntimeError, 'XAI_API_KEY') as caught:
                life.launch(self.daily)
        self.assertNotIn('fixture-secret', str(caught.exception))


class SmokeEvidenceTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.domain = self.root / 'SonoriUISmoke-current'
        self.domain.mkdir()
        (self.domain / 'verification-session.json').write_text(json.dumps({'pid': '123'}))
        self.report = self.root / 'sonori-smoke-123.json'

    def report_with(self, domain, checks):
        self.report.write_text(json.dumps({'processID': 123, 'verificationDomain': domain, 'checks': checks}))

    def test_old_domain_report_is_not_ready(self):
        self.report_with('SonoriUISmoke-old', {'example': 'passed'})
        self.assertIsNone(native.current_smoke(self.root, 123, set()))

    def test_preexisting_domain_with_reused_pid_is_not_ready(self):
        self.report_with(self.domain.name, {'example': 'passed'})
        self.assertIsNone(native.current_smoke(self.root, 123, {self.domain.name}))

    def test_failed_or_empty_checks_reject_success(self):
        for checks in ({}, {'example': 'failed'}):
            self.report_with(self.domain.name, checks)
            with self.assertRaises(RuntimeError):
                native.current_smoke(self.root, 123, set())

    def test_current_report_retains_skips(self):
        self.report_with(self.domain.name, {'example': 'passed', 'focus': 'skipped'})
        self.assertEqual(native.current_smoke(self.root, 123, set())['checks']['focus'], 'skipped')


class EntryContractTests(unittest.TestCase):
    def test_public_entrypoints_use_owned_verification(self):
        root = Path(__file__).resolve().parent.parent
        for name in ('README.md', 'AGENTS.md', 'docs/INSTALL.md'):
            text = (root / name).read_text()
            self.assertNotIn('open dist/Sonori.app', text, name)
            self.assertNotIn('open -n dist/Sonori.app', text, name)
            self.assertIn('app-lifecycle.py run', text, name)


class HookPreviewTests(unittest.TestCase):
    def test_requires_isolated_directory_token_and_port(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            token = root / 'hook-token'; token.write_text('x' * 64)
            args = life.hook_arguments('hook', root, 19876, token, True)
            self.assertIn('--hook-pipeline-fixture', args)
            self.assertIn(str(token), args)
            for preview, directory, port, file in [('lineup', root, 19876, token), ('hook', root, 9876, token), ('hook', Path('/Applications'), 19876, token), ('hook', root, 19876, root / 'missing')]:
                with self.assertRaises(ValueError):
                    life.hook_arguments(preview, directory, port, file, True)
            link = root / 'link'; link.symlink_to(token)
            with self.assertRaises(ValueError):
                life.hook_arguments('hook', root, 19876, link, False)


if __name__ == '__main__':
    unittest.main()
