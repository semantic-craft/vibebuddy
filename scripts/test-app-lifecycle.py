#!/usr/bin/env python3
"""Behavior regressions use temporary fake bundles; never install the real App."""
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


class LifecycleTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name).resolve()
        self.source = self.root / 'build/Sonori.app'
        self.daily = self.root / 'Applications/Sonori.app'
        for app, value in ((self.source, 'new'), (self.daily, 'old')):
            (app / 'Contents/MacOS').mkdir(parents=True)
            (app / 'Contents/MacOS/Sonori').write_text(value)
            (app / 'Contents/Info.plist').write_bytes(plistlib.dumps({
                'CFBundleIdentifier': life.IDENTITY, 'CFBundleExecutable': 'Sonori',
                'CFBundleShortVersionString': '0.4.0'}))
        p = patch.object(Path, 'home', return_value=self.root)
        p.start(); self.addCleanup(p.stop)
        self.commands = []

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
        self.assertEqual((self.daily / 'Contents/MacOS/Sonori').read_text(), 'old')
        self.assertEqual(len(self.commands), 1)
        self.assertFalse((self.daily.parent / '.Sonori-backups').exists())
        unregister.assert_not_called()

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
        self.assertEqual((self.daily / 'Contents/MacOS/Sonori').read_text(), 'new')
        backups = list((self.daily.parent / '.Sonori-backups').iterdir())
        self.assertEqual([p.suffix for p in backups], ['.zip'])
        self.assertEqual([a for a in self.commands if a[0] == life.LS], [(life.LS, '-f', self.daily)])
        self.assertFalse(list(self.daily.parent.glob('.sonori-install-*')))
        self.assertTrue(self.source.exists())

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
        self.assertEqual((self.daily / 'Contents/MacOS/Sonori').read_text(), 'old')

    def owned(self):
        directory = self.root / ('a' * 32)
        directory.mkdir()
        (directory / 'owner.json').write_text(json.dumps({'owner': life.OWNER, 'id': directory.name}))
        (directory / 'Sonori QA.app').mkdir()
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
        unregister.assert_called_once_with(directory / 'Sonori QA.app')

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
            self.assertTrue(metadata['CFBundleIdentifier'].startswith(life.IDENTITY + '.qa.'))
            self.assertEqual(metadata['CFBundleDisplayName'], 'Sonori QA')
            self.assertNotIn('XAI_API_KEY', kwargs['env'])
            self.assertTrue(kwargs['pass_fds'])
            class Child:
                pid = 123
                def wait(self): return 0
                def poll(self): return 0
            return Child()
        command.side_effect = self.command
        with patch.object(life.subprocess, 'Popen', side_effect=spawn), patch.object(life, 'unregister') as unregister:
            self.assertEqual(life.run(self.source, 'lineup'), 0)
        self.assertEqual(captured['argv'][1:], ['--ui-smoke-test', '--lineup-preview'])
        self.assertEqual(list(sessions.iterdir()), [])
        unregister.assert_called_once()


class EntryContractTests(unittest.TestCase):
    def test_public_entrypoints_use_owned_verification(self):
        root = Path(__file__).resolve().parent.parent
        for name in ('README.md', 'AGENTS.md', 'docs/HANDOFF.md'):
            text = (root / name).read_text()
            self.assertNotIn('open dist/Sonori.app', text, name)
            self.assertNotIn('open -n dist/Sonori.app', text, name)
            self.assertIn('app-lifecycle.py run', text, name)
        script = (root / 'scripts/run-development.sh').read_text()
        self.assertIn('app-lifecycle.py run', script)
        self.assertNotIn('direnv exec', script)
        verification = (root / 'scripts/test-verification-lifecycle.py').read_text()
        self.assertNotIn("ROOT / 'dist/Sonori.app/Contents/MacOS/Sonori'", verification)
        self.assertIn('lifecycle.qa_bundle', verification)


if __name__ == '__main__':
    unittest.main()
