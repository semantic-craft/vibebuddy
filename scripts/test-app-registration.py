#!/usr/bin/env python3
"""Offline regression checks: no real LaunchServices, processes or user data."""
import importlib.util
from pathlib import Path
import plistlib
import shutil
import subprocess
import tempfile
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location("registration", Path(__file__).with_name("finish-app-registration.py"))
registration = importlib.util.module_from_spec(spec)
spec.loader.exec_module(registration)


class RegistrationTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.home = Path(self.temp.name).resolve()
        self.root = self.home / "checkout"
        self.standard = self.root / "dist/Sonori.app"
        self.development = self.root / "dist/development/Sonori.app"
        self.installed = self.home / "Applications/Sonori.app"
        for path in (self.standard, self.development, self.installed):
            self.bundle(path)
        for patcher in (patch.object(registration, "ROOT", self.root), patch.object(Path, "home", return_value=self.home)):
            patcher.start()
            self.addCleanup(patcher.stop)

    def bundle(self, path, identifier=registration.BUNDLE_ID):
        (path / "Contents").mkdir(parents=True, exist_ok=True)
        with (path / "Contents/Info.plist").open("wb") as target:
            plistlib.dump({"CFBundleIdentifier": identifier}, target)

    @patch.object(registration.subprocess, "run")
    @patch.object(registration.subprocess, "check_output", return_value="")
    def test_install_finish_only_targets_this_checkout(self, processes, run):
        self.assertEqual(registration.finish(installed=str(self.installed)), 0)
        self.assertEqual([call.args[0][1:] for call in run.call_args_list], [
            ["-f", str(self.installed)], ["-u", str(self.standard)], ["-u", str(self.development)]])
        self.assertTrue(self.standard.exists())

    @patch.object(registration.subprocess, "run")
    @patch.object(registration.subprocess, "check_output")
    def test_running_acceptance_is_preserved(self, processes, run):
        processes.return_value = str(self.standard / "Contents/MacOS/Sonori") + "\n"
        self.assertEqual(registration.finish(installed=str(self.installed)), 2)
        self.assertNotIn([registration.LSREGISTER, "-u", str(self.standard)], [call.args[0] for call in run.call_args_list])

    @patch.object(registration.subprocess, "run")
    @patch.object(registration.subprocess, "check_output")
    def test_running_build_output_is_kept_without_failing_build(self, processes, run):
        processes.return_value = str(self.standard / "Contents/MacOS/Sonori") + "\n"
        self.assertEqual(registration.finish(generated="standard"), 0)
        run.assert_not_called()

    @patch.object(registration.subprocess, "run")
    @patch.object(registration.subprocess, "check_output", return_value="")
    def test_symlinked_home_is_normalized(self, processes, run):
        alias = self.home / "home-alias"
        alias.symlink_to(self.home, target_is_directory=True)
        with patch.object(Path, "home", return_value=alias):
            self.assertEqual(registration.finish(installed=str(alias / "Applications/Sonori.app")), 0)
        self.assertEqual(run.call_args_list[0].args[0], [registration.LSREGISTER, "-f", str(self.installed)])

    @patch.object(registration.subprocess, "run")
    @patch.object(registration.subprocess, "check_output", side_effect=subprocess.CalledProcessError(1, "ps"))
    def test_denied_process_inspection_does_not_mutate(self, processes, run):
        with self.assertRaises(subprocess.CalledProcessError):
            registration.finish(installed=str(self.installed))
        run.assert_not_called()

    @patch.object(registration.subprocess, "run")
    @patch.object(registration.subprocess, "check_output", return_value="")
    def test_build_hook_does_not_register_or_touch_other_output(self, processes, run):
        registration.finish(generated="development")
        run.assert_called_once_with([registration.LSREGISTER, "-u", str(self.development)], check=True)

    @patch.object(registration.subprocess, "run")
    def test_foreign_bundle_and_retired_installed_path_rejected(self, run):
        self.bundle(self.standard, "com.example.other")
        with self.assertRaises(ValueError):
            registration.finish(installed=str(self.installed))
        with self.assertRaises(ValueError):
            registration.finish(installed=str(self.installed), retired=[str(self.installed)])
        run.assert_not_called()

    @patch.object(registration.subprocess, "run")
    def test_generated_symlink_to_installed_app_rejected(self, run):
        shutil.rmtree(self.standard)
        self.standard.symlink_to(self.installed, target_is_directory=True)
        with self.assertRaises(ValueError):
            registration.finish(generated="standard")
        run.assert_not_called()

    @patch.object(registration.subprocess, "run")
    @patch.object(registration.subprocess, "check_output", return_value="")
    def test_dry_run_and_explicit_backup(self, processes, run):
        backup = self.home / "Applications/.Sonori-backups/example/Sonori.app"
        self.bundle(backup)
        registration.finish(installed=str(self.installed), retired=[str(backup)], dry_run=True)
        run.assert_not_called()
        registration.finish(installed=str(self.installed), retired=[str(backup)])
        self.assertEqual(run.call_args.args[0], [registration.LSREGISTER, "-u", str(backup)])


if __name__ == "__main__":
    unittest.main()
