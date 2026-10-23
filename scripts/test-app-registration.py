#!/usr/bin/env python3
"""Offline regression checks: no real LaunchServices, processes or user data."""
import importlib.util
import os
from pathlib import Path
import plistlib
import shutil
import subprocess
import sys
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
    @patch.object(registration.subprocess, "check_output", side_effect=subprocess.CalledProcessError(1, "ps"))
    def test_cli_reports_denied_inspection_and_does_not_mutate(self, processes, run):
        with patch.object(sys, "argv", ["cleanup", "--generated", "standard"]):
            self.assertEqual(registration.main(), 1)
        run.assert_not_called()

    @patch.object(registration.subprocess, "run", side_effect=subprocess.CalledProcessError(1, "lsregister"))
    @patch.object(registration.subprocess, "check_output", return_value="")
    def test_cli_reports_registration_failure(self, processes, run):
        with patch.object(sys, "argv", ["cleanup", "--generated", "standard"]):
            self.assertEqual(registration.main(), 1)
        run.assert_called_once()

    @patch.object(registration.subprocess, "check_output", return_value="")
    def test_first_unregister_failure_still_attempts_next_and_retains_first_error(self, processes):
        first = subprocess.CalledProcessError(7, "first-unregister")
        with patch.object(registration.subprocess, "run", side_effect=[first, None]) as run:
            with self.assertRaises(subprocess.CalledProcessError) as caught:
                registration.finish()
        self.assertIs(caught.exception, first)
        self.assertEqual([call.args[0][1:] for call in run.call_args_list], [
            ["-u", str(self.standard)], ["-u", str(self.development)]])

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


class BuildHookTests(unittest.TestCase):
    """Run the real shell scripts against disposable compiler/signing stubs."""

    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name).resolve()
        (self.root / "scripts").mkdir()
        scripts = Path(__file__).resolve().parent
        for name in ("build-app.sh", "build-development-app.sh"):
            shutil.copyfile(scripts / name, self.root / "scripts" / name)
        (self.root / "LICENSE").write_text("fixture")
        (self.root / ".envrc").write_text("# fixture; never executed\n")
        self.bin = self.root / "fake-tools"
        self.bin.mkdir()
        products = self.root / "products"
        products.mkdir()
        (products / "Sonori_SonoriApp.bundle").mkdir()
        (products / "Sonori_SonoriCore.bundle").mkdir()
        (products / "Sonori").write_text("fixture executable; never launched")
        self.tool("swift", '#!/bin/bash\ncase "$*" in *--show-bin-path*) echo "$FIXTURE_PRODUCTS";; *) exit "${FIXTURE_BUILD_EXIT:-0}";; esac\n')
        self.tool("codesign", '#!/bin/bash\nif [[ "$1" == --verify ]]; then exit "${FIXTURE_VERIFY_EXIT:-0}"; fi\nexit "${FIXTURE_SIGN_EXIT:-0}"\n')
        self.tool("direnv", "#!/bin/bash\nexit 0\n")
        self.tool("ditto", '#!/bin/bash\nexec /bin/cp -R "$1" "$2"\n')
        self.tool("python3", "#!" + sys.executable + '''
import os, sys
if sys.argv[1:2] == ['scripts/cleanup_app_registrations.py']:
    import shutil
    if '--remove' in sys.argv and os.path.isdir(sys.argv[-1]):
        shutil.rmtree(sys.argv[-1])
    sys.exit(0)
if sys.argv[1:2] == ['scripts/finish-app-registration.py']:
    with open(os.environ['FIXTURE_HOOK_LOG'], 'a') as out:
        out.write(sys.argv[-1] + '\\n')
    print('Registration cleanup incomplete: fixture failure', file=sys.stderr)
    sys.exit(int(os.environ.get('FIXTURE_CLEANUP_EXIT', '1')))
os.execv(sys.executable, [sys.executable, *sys.argv[1:]])
''')
        self.environment = dict(os.environ, PATH=str(self.bin) + ":" + os.environ["PATH"],
                                FIXTURE_PRODUCTS=str(products), FIXTURE_HOOK_LOG=str(self.root / "hooks"),
                                SONORI_DEV_SIGN_IDENTITY="fixture-identity")

    def tool(self, name, source):
        path = self.bin / name
        path.write_text(source)
        path.chmod(0o755)

    def build(self, development=False, **environment):
        command = ["/bin/bash", "scripts/build-development-app.sh", str(self.root)] if development else ["/bin/bash", "scripts/build-app.sh"]
        return subprocess.run(command, cwd=self.root, env=dict(self.environment, **environment), capture_output=True, text=True)

    def test_cleanup_error_warns_but_both_builds_succeed(self):
        for development in (False, True):
            with self.subTest(development=development):
                (self.root / "hooks").unlink(missing_ok=True)
                result = self.build(development)
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertIn("launch-entry cleanup incomplete", result.stderr)
                # The development bundle is staged on its own and never rebuilds dist/Sonori.app.
                expected = ["development"] if development else ["standard"]
                self.assertEqual((self.root / "hooks").read_text().splitlines(), expected)
                self.assertTrue(result.stdout.rstrip().endswith("/Sonori.app"))
                if development:
                    self.assertTrue((self.root / "dist/development/Sonori.app/Contents/Resources/DevelopmentEnvironment.plist").exists())
                    self.assertFalse((self.root / "dist/Sonori.app/Contents/Resources/DevelopmentEnvironment.plist").exists())

    def test_real_build_sign_and_verify_failures_remain_fatal(self):
        for development in (False, True):
            for variable, status in (("FIXTURE_BUILD_EXIT", 42), ("FIXTURE_SIGN_EXIT", 43), ("FIXTURE_VERIFY_EXIT", 44)):
                with self.subTest(development=development, failure=variable):
                    (self.root / "hooks").unlink(missing_ok=True)
                    result = self.build(development, **{variable: str(status)})
                    self.assertEqual(result.returncode, status, result.stderr)
                    self.assertFalse((self.root / "hooks").exists())


if __name__ == "__main__":
    unittest.main()
