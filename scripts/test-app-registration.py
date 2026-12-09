#!/usr/bin/env python3
"""Offline regression checks: no real LaunchServices, processes or user data."""
import sys
sys.dont_write_bytecode = True

import datetime
import hashlib
import importlib.util
import os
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

resolve_spec = importlib.util.spec_from_file_location("resolve_signing", Path(__file__).with_name("resolve-signing.py"))
resolver = importlib.util.module_from_spec(resolve_spec)
resolve_spec.loader.exec_module(resolver)


class RegistrationTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.home = Path(self.temp.name).resolve()
        self.root = self.home / "checkout"
        self.standard = self.root / "dist/VibeBuddy.app"
        self.installed = self.home / "Applications/VibeBuddy.app"
        for path in (self.standard, self.installed):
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
            ["-f", str(self.installed)], ["-u", str(self.standard)]])
        self.assertTrue(self.standard.exists())

    @patch.object(registration.subprocess, "run")
    @patch.object(registration.subprocess, "check_output")
    def test_running_acceptance_is_preserved(self, processes, run):
        processes.return_value = str(self.standard / "Contents/MacOS/VibeBuddy") + "\n"
        self.assertEqual(registration.finish(installed=str(self.installed)), 2)
        self.assertNotIn([registration.LSREGISTER, "-u", str(self.standard)], [call.args[0] for call in run.call_args_list])

    @patch.object(registration.subprocess, "run")
    @patch.object(registration.subprocess, "check_output")
    def test_running_build_output_is_kept_without_failing_build(self, processes, run):
        processes.return_value = str(self.standard / "Contents/MacOS/VibeBuddy") + "\n"
        self.assertEqual(registration.finish(generated="standard"), 0)
        run.assert_not_called()

    @patch.object(registration.subprocess, "run")
    @patch.object(registration.subprocess, "check_output", return_value="")
    def test_symlinked_home_is_normalized(self, processes, run):
        alias = self.home / "home-alias"
        alias.symlink_to(self.home, target_is_directory=True)
        with patch.object(Path, "home", return_value=alias):
            self.assertEqual(registration.finish(installed=str(alias / "Applications/VibeBuddy.app")), 0)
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
        backup = self.home / "Applications/.VibeBuddy-backups/example/VibeBuddy.app"
        self.bundle(backup)
        first = subprocess.CalledProcessError(7, "first-unregister")
        with patch.object(registration.subprocess, "run", side_effect=[first, None]) as run:
            with self.assertRaises(subprocess.CalledProcessError) as caught:
                registration.finish(retired=[str(backup)])
        self.assertIs(caught.exception, first)
        self.assertEqual([call.args[0][1:] for call in run.call_args_list], [
            ["-u", str(self.standard)], ["-u", str(backup)]])

    @patch.object(registration.subprocess, "run")
    @patch.object(registration.subprocess, "check_output", return_value="")
    def test_build_hook_does_not_register_or_touch_other_output(self, processes, run):
        registration.finish(generated="standard")
        run.assert_called_once_with([registration.LSREGISTER, "-u", str(self.standard)], check=True)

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
        backup = self.home / "Applications/.VibeBuddy-backups/example/VibeBuddy.app"
        self.bundle(backup)
        registration.finish(installed=str(self.installed), retired=[str(backup)], dry_run=True)
        run.assert_not_called()
        registration.finish(installed=str(self.installed), retired=[str(backup)])
        self.assertEqual(run.call_args.args[0], [registration.LSREGISTER, "-u", str(backup)])


class BuildHookTests(unittest.TestCase):
    """Run the real shell script against disposable compiler/signing stubs."""

    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name).resolve()
        (self.root / "scripts").mkdir()
        scripts = Path(__file__).resolve().parent
        shutil.copyfile(scripts / "build-app.sh", self.root / "scripts" / "build-app.sh")
        (self.root / "LICENSE").write_text("fixture")
        self.bin = self.root / "fake-tools"
        self.bin.mkdir()
        products = self.root / "products"
        products.mkdir()
        (products / "Sonori").write_text("fixture executable; never launched")
        (products / "SonoriMacOS_SonoriMacOS.bundle").mkdir()
        self.tool("cargo", '#!/bin/bash\nexit "${FIXTURE_BUILD_EXIT:-0}"\n')
        self.tool("codesign", '#!/bin/bash\nif [[ "$1" == --verify ]]; then exit "${FIXTURE_VERIFY_EXIT:-0}"; fi\nexit "${FIXTURE_SIGN_EXIT:-0}"\n')
        self.tool("ditto", '#!/bin/bash\nexec /bin/cp -R "$1" "$2"\n')
        self.tool("python3", "#!" + sys.executable + '''
import os, sys
clean_args = [a for a in sys.argv[1:] if not a.startswith('-')]
if clean_args[:1] == ['scripts/finish-app-registration.py']:
    with open(os.environ['FIXTURE_HOOK_LOG'], 'a') as out:
        out.write(sys.argv[-1] + '\\n')
    print('Registration cleanup incomplete: fixture failure', file=sys.stderr)
    sys.exit(int(os.environ.get('FIXTURE_CLEANUP_EXIT', '1')))
os.execv(sys.executable, [sys.executable, *sys.argv[1:]])
''')
        self.environment = dict(os.environ, PATH=str(self.bin) + ":" + os.environ["PATH"],
                                FIXTURE_PRODUCTS=str(products), FIXTURE_HOOK_LOG=str(self.root / "hooks"))
        self.environment.pop("SONORI_SIGN_IDENTITY", None)

    def tool(self, name, source):
        path = self.bin / name
        path.write_text(source)
        path.chmod(0o755)

    def build(self, **environment):
        command = ["/bin/bash", "scripts/build-app.sh"]
        return subprocess.run(command, cwd=self.root, env=dict(self.environment, **environment), capture_output=True, text=True)

    def test_cleanup_error_warns_but_build_succeeds(self):
        (self.root / "hooks").unlink(missing_ok=True)
        result = self.build()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("launch-entry cleanup incomplete", result.stderr)
        self.assertEqual((self.root / "hooks").read_text().splitlines(), ["standard"])
        self.assertTrue(result.stdout.rstrip().endswith("/VibeBuddy.app"))

    def test_real_build_sign_and_verify_failures_remain_fatal(self):
        for variable, status in (("FIXTURE_BUILD_EXIT", 42), ("FIXTURE_SIGN_EXIT", 43), ("FIXTURE_VERIFY_EXIT", 44)):
            with self.subTest(failure=variable):
                (self.root / "hooks").unlink(missing_ok=True)
                result = self.build(**{variable: str(status)})
                self.assertEqual(result.returncode, status, result.stderr)
                self.assertFalse((self.root / "hooks").exists())


class SigningResolutionTests(unittest.TestCase):
    def setUp(self):
        self.now = datetime.datetime(2026, 12, 9, 12, 0, tzinfo=datetime.timezone.utc)
        self.future = datetime.datetime(2044, 9, 26, 9, 10, tzinfo=datetime.timezone.utc)
        self.past = datetime.datetime(2025, 1, 1, 0, 0, tzinfo=datetime.timezone.utc)
        self.dev_id_cert = b"fixture-developer-id-cert-der"
        self.dev_id_sha1 = hashlib.sha1(self.dev_id_cert).hexdigest().upper()
        self.apple_dev_cert = b"fixture-apple-dev-cert-der"
        self.apple_dev_sha1 = hashlib.sha1(self.apple_dev_cert).hexdigest().upper()
        self.other_dev_cert = b"fixture-other-machine-dev-cert-der"
        self.dist_cert = b"fixture-distribution-cert-der"
        self.dist_sha1 = hashlib.sha1(self.dist_cert).hexdigest().upper()
        self.local_udid = "00006050-001148601430C01C"

    def make_profile(
        self,
        filename,
        *,
        name="Mac Team Direct Provisioning Profile: com.vibebuddy.mac",
        app_id="LQAVR62TK2.com.vibebuddy.mac",
        team_id="LQAVR62TK2",
        all_devices=True,
        devices=None,
        certs=None,
        expiration=None,
        icloud_containers=("iCloud.com.vibebuddy.app",),
    ):
        data = {
            "Name": name,
            "Entitlements": {
                "com.apple.application-identifier": app_id,
                "com.apple.developer.team-identifier": team_id,
                "com.apple.developer.icloud-container-identifiers": list(icloud_containers),
            },
            "ProvisionsAllDevices": all_devices,
            "DeveloperCertificates": certs if certs is not None else [self.dev_id_cert],
            "ExpirationDate": expiration if expiration is not None else self.future,
        }
        if devices is not None:
            data["ProvisionedDevices"] = list(devices)
        return resolver.parse_profile_plist(Path("/profiles") / filename, data)

    def test_parse_identities_classifies_kinds_and_deduplicates(self):
        raw = (
            f'  1) {self.dev_id_sha1.lower()} "Developer ID Application: Fixture (LQAVR62TK2)"\n'
            f'  2) {self.apple_dev_sha1} "Apple Development: Fixture (B6NUMVUKU7)"\n'
            f'  3) {self.dist_sha1} "Apple Distribution: Fixture (LQAVR62TK2)"\n'
            f'  4) {self.dev_id_sha1} "Developer ID Application: Fixture (LQAVR62TK2)"\n'
            '  5) AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA "Custom Code Signer"\n'
            '     5 valid identities found\n'
        )
        parsed = resolver.parse_identities(raw)
        self.assertEqual(
            [(item.sha1, item.kind) for item in parsed],
            [
                (self.dev_id_sha1, "developer_id"),
                (self.apple_dev_sha1, "apple_development"),
                (self.dist_sha1, "distribution"),
                ("AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA", "other"),
            ],
        )

    def test_auto_rejects_dev_cert_sha1_mismatch_and_picks_matching_developer_id(self):
        identities = [
            resolver.SigningIdentity(self.apple_dev_sha1, "Apple Development: Fixture (B6NUMVUKU7)", "apple_development"),
            resolver.SigningIdentity(self.dev_id_sha1, "Developer ID Application: Fixture (LQAVR62TK2)", "developer_id"),
            resolver.SigningIdentity(self.dist_sha1, "Apple Distribution: Fixture (LQAVR62TK2)", "distribution"),
        ]
        mismatched_dev = self.make_profile(
            "dev-mismatch.provisionprofile",
            name="Mac Team Provisioning Profile: com.vibebuddy.mac",
            all_devices=False,
            devices=[self.local_udid],
            certs=[self.other_dev_cert],
        )
        matching_direct = self.make_profile("direct-match.provisionprofile")
        self.assertEqual(
            resolver.profile_rejection_reason(mismatched_dev, identities[0], self.local_udid, now=self.now),
            "cert_sha1_mismatch",
        )
        resolved = resolver.resolve_signing(
            identities, [mismatched_dev, matching_direct], "auto", self.local_udid, now=self.now
        )
        self.assertEqual(resolved.identity.sha1, self.dev_id_sha1)
        self.assertEqual(resolved.profile.path.name, "direct-match.provisionprofile")
        self.assertEqual(resolved.team_id, "LQAVR62TK2")
        self.assertEqual(resolved.reason, "")

    def test_udid_mismatch_and_expired_profiles_are_rejected(self):
        dev_identity = resolver.SigningIdentity(
            self.apple_dev_sha1, "Apple Development: Fixture (B6NUMVUKU7)", "apple_development"
        )
        wrong_udid = self.make_profile(
            "wrong-udid.provisionprofile",
            name="Mac Team Provisioning Profile: com.vibebuddy.mac",
            all_devices=False,
            devices=["00000000-OTHERDEVICE"],
            certs=[self.apple_dev_cert],
        )
        self.assertEqual(
            resolver.profile_rejection_reason(wrong_udid, dev_identity, self.local_udid, now=self.now),
            "udid_mismatch",
        )
        self.assertEqual(
            resolver.profile_rejection_reason(wrong_udid, dev_identity, None, now=self.now),
            "udid_mismatch",
        )
        expired_direct = self.make_profile("expired.provisionprofile", expiration=self.past)
        dev_id_identity = resolver.SigningIdentity(
            self.dev_id_sha1, "Developer ID Application: Fixture (LQAVR62TK2)", "developer_id"
        )
        self.assertEqual(
            resolver.profile_rejection_reason(expired_direct, dev_id_identity, self.local_udid, now=self.now),
            "expired",
        )

    def test_icloud_container_exact_app_id_and_provisions_all_devices_direct_rules(self):
        dev_id_identity = resolver.SigningIdentity(
            self.dev_id_sha1, "Developer ID Application: Fixture (LQAVR62TK2)", "developer_id"
        )
        wrong_container = self.make_profile(
            "wrong-icloud.provisionprofile", icloud_containers=("iCloud.com.other.app",)
        )
        self.assertEqual(
            resolver.profile_rejection_reason(wrong_container, dev_id_identity, self.local_udid, now=self.now),
            "icloud_container_mismatch",
        )
        wildcard_container = self.make_profile(
            "wildcard-icloud.provisionprofile", icloud_containers=("*",)
        )
        self.assertIsNone(
            resolver.profile_rejection_reason(wildcard_container, dev_id_identity, self.local_udid, now=self.now)
        )
        renamed_direct = self.make_profile(
            "all-devices-custom-name.provisionprofile",
            name="Custom Developer ID Profile",
            all_devices=True,
        )
        self.assertTrue(renamed_direct.is_direct)
        self.assertIsNone(
            resolver.profile_rejection_reason(renamed_direct, dev_id_identity, self.local_udid, now=self.now)
        )
        wrong_team_prefix = self.make_profile(
            "wrong-team-prefix.provisionprofile",
            app_id="OTHERTEAM1.com.vibebuddy.mac",
            team_id="LQAVR62TK2",
        )
        unrelated_app = self.make_profile(
            "other-app.provisionprofile",
            app_id="LQAVR62TK2.com.other.app",
            team_id="LQAVR62TK2",
        )
        self.assertEqual(
            resolver.profile_rejection_reason(wrong_team_prefix, dev_id_identity, self.local_udid, now=self.now),
            "bundle_id_mismatch",
        )
        with self.assertRaises(ValueError) as caught:
            resolver.resolve_signing(
                [dev_id_identity], [wrong_team_prefix, unrelated_app], "auto", self.local_udid, now=self.now
            )
        self.assertIn("wrong-team-prefix.provisionprofile:bundle_id_mismatch", str(caught.exception))
        self.assertNotIn("other-app.provisionprofile", str(caught.exception))
        missing_team = self.make_profile("no-team.provisionprofile", team_id="")
        self.assertEqual(
            resolver.profile_rejection_reason(missing_team, dev_id_identity, self.local_udid, now=self.now),
            "missing_team_id",
        )

    def test_auto_and_explicit_failures_emit_diagnostics_without_embedding_mismatch(self):
        dev_identity = resolver.SigningIdentity(
            self.apple_dev_sha1, "Apple Development: Fixture (B6NUMVUKU7)", "apple_development"
        )
        mismatched = self.make_profile(
            "bad-cert.provisionprofile",
            name="Mac Team Provisioning Profile: com.vibebuddy.mac",
            all_devices=False,
            devices=[self.local_udid],
            certs=[self.other_dev_cert],
        )
        with self.assertRaisesRegex(ValueError, "cert_sha1_mismatch"):
            resolver.resolve_signing([dev_identity], [mismatched], "auto", self.local_udid, now=self.now)
        with self.assertRaisesRegex(ValueError, "Developer ID Application"):
            resolver.resolve_signing([dev_identity], [mismatched], "auto-developer-id", self.local_udid, now=self.now)
        with self.assertRaisesRegex(ValueError, "cert_sha1_mismatch"):
            resolver.resolve_signing(
                [dev_identity], [mismatched], dev_identity.name, self.local_udid, now=self.now, require_profile=True
            )
        fallback = resolver.resolve_signing(
            [dev_identity], [mismatched], dev_identity.sha1, self.local_udid, now=self.now, require_profile=False
        )
        self.assertIsNone(fallback.profile)
        self.assertIsNone(fallback.team_id)
        self.assertIn("cert_sha1_mismatch", fallback.reason)

    def test_render_entitlements_plist_contains_required_keys(self):
        raw = resolver.render_entitlements_plist("LQAVR62TK2")
        parsed = plistlib.loads(raw)
        self.assertEqual(
            parsed,
            {
                "com.apple.application-identifier": "LQAVR62TK2.com.vibebuddy.mac",
                "com.apple.developer.team-identifier": "LQAVR62TK2",
                "com.apple.developer.icloud-container-identifiers": ["iCloud.com.vibebuddy.app"],
                "com.apple.developer.icloud-services": ["CloudKit"],
                "com.apple.developer.icloud-container-environment": "Production",
                "keychain-access-groups": ["LQAVR62TK2.com.vibebuddy.mac"],
            },
        )

    def test_notarize_release_embeds_direct_profile_signs_with_entitlements_and_verifies(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            (root / "scripts").mkdir()
            scripts = Path(__file__).resolve().parent
            for name in ("notarize-release.sh", "resolve-signing.py"):
                dst = root / "scripts" / name
                shutil.copyfile(scripts / name, dst)
                dst.chmod(0o755)
            pkg_log = root / "pkg.log"
            pkg_stub = root / "scripts" / "package-distribution.sh"
            pkg_stub.write_text(f"#!/bin/bash\nprintf '%s\\n' \"$*\" > '{pkg_log}'\n")
            pkg_stub.chmod(0o755)

            app = root / "dist" / "VibeBuddy.app"
            (app / "Contents" / "MacOS").mkdir(parents=True)
            (app / "Contents" / "MacOS" / "VibeBuddy").write_text("fixture")

            profiles_dir = root / "profiles"
            profiles_dir.mkdir()
            profile_file = profiles_dir / "direct-fixture.provisionprofile"
            profile_plist = plistlib.dumps(
                {
                    "Name": "Mac Team Direct Provisioning Profile: com.vibebuddy.mac",
                    "Entitlements": {
                        "com.apple.application-identifier": "LQAVR62TK2.com.vibebuddy.mac",
                        "com.apple.developer.team-identifier": "LQAVR62TK2",
                        "com.apple.developer.icloud-container-identifiers": ["iCloud.com.vibebuddy.app"],
                    },
                    "ProvisionsAllDevices": True,
                    "DeveloperCertificates": [self.dev_id_cert],
                    "ExpirationDate": self.future,
                },
                fmt=plistlib.FMT_XML,
            )
            profile_file.write_bytes(profile_plist)

            tools = root / "bin"
            tools.mkdir()
            codesign_log = root / "codesign.log"
            ent_dump = root / "ent-dump.xml"
            xcrun_log = root / "xcrun.log"

            def add_tool(name, body):
                p = tools / name
                p.write_text(body)
                p.chmod(0o755)

            add_tool(
                "security",
                "#!/bin/bash\n"
                "if [[ \"$1\" == find-identity ]]; then\n"
                f"  printf '  1) {self.dev_id_sha1} \"Developer ID Application: Fixture (LQAVR62TK2)\"\\n'\n"
                f"  printf '  2) {self.apple_dev_sha1} \"Apple Development: Fixture (B6NUMVUKU7)\"\\n'\n"
                "  exit 0\n"
                "fi\n"
                "if [[ \"$1\" == cms && \"$2\" == -D && \"$3\" == -i ]]; then\n"
                "  cat \"$4\"\n"
                "  exit 0\n"
                "fi\n"
                "exit 1\n",
            )
            add_tool(
                "codesign",
                "#!/bin/bash\n"
                f"printf '%s\\n' \"$*\" >> '{codesign_log}'\n"
                "if [[ \"$1\" == --verify ]]; then exit 0; fi\n"
                "if [[ \"$1\" == -d && \"$2\" == --entitlements ]]; then\n"
                "  if [[ -n \"${FIXTURE_BAD_ENTITLEMENTS:-}\" ]]; then\n"
                "    printf '%s\\n' \"$FIXTURE_BAD_ENTITLEMENTS\"\n"
                "    exit 0\n"
                "  fi\n"
                f"  cat '{ent_dump}'\n"
                "  exit 0\n"
                "fi\n"
                "prev=''\n"
                "for arg in \"$@\"; do\n"
                f"  if [[ \"$prev\" == --entitlements ]]; then cp \"$arg\" '{ent_dump}'; fi\n"
                "  prev=\"$arg\"\n"
                "done\n"
                "exit 0\n",
            )
            add_tool(
                "ditto",
                "#!/bin/bash\n"
                "if [[ \"$1\" == -c ]]; then touch \"${@: -1}\"; exit 0; fi\n"
                "exec /bin/cp -R \"$1\" \"$2\"\n",
            )
            add_tool(
                "xcrun",
                f"#!/bin/bash\nprintf '%s\\n' \"$*\" >> '{xcrun_log}'\nexit 0\n",
            )
            add_tool(
                "cleanup-app-registrations",
                "#!/bin/bash\nif [[ \"$1\" == --remove && -n \"${2:-}\" ]]; then rm -rf \"$2\"; fi\nexit 0\n",
            )

            env = dict(
                os.environ,
                PATH=f"{tools}:{os.environ['PATH']}",
                SONORI_PROVISIONING_PROFILES_DIR=str(profiles_dir),
                SONORI_LOCAL_UDID=self.local_udid,
                CLEANUP_APP_REGISTRATIONS=str(tools / "cleanup-app-registrations"),
            )
            proc = subprocess.run(
                ["/bin/bash", "scripts/notarize-release.sh"],
                cwd=root,
                env=env,
                capture_output=True,
                text=True,
            )
            self.assertEqual(proc.returncode, 0, proc.stderr)
            sign_calls = codesign_log.read_text().splitlines()
            self.assertTrue(
                any(
                    "--entitlements " in line
                    and "--options runtime --timestamp" in line
                    and f"--sign {self.dev_id_sha1}" in line
                    and "XXXXXX" not in line
                    for line in sign_calls
                ),
                sign_calls,
            )
            self.assertEqual(sum(1 for line in sign_calls if line.startswith("-d --entitlements :-")), 2)
            self.assertTrue((root / "dist/notarize/VibeBuddy.app/Contents/embedded.provisionprofile").is_file())
            self.assertIn("--keychain-profile xw-notary", xcrun_log.read_text())
            self.assertIn("--release --app " + str(root / "dist/notarize/VibeBuddy.app"), pkg_log.read_text())

            bad_env_plist = plistlib.dumps(
                {
                    "com.apple.developer.icloud-container-identifiers": ["iCloud.com.vibebuddy.app"],
                    "com.apple.developer.icloud-services": ["CloudKit"],
                    "com.apple.developer.icloud-container-environment": "Development",
                    "keychain-access-groups": ["LQAVR62TK2.com.vibebuddy.mac"],
                },
                fmt=plistlib.FMT_XML,
            ).decode("utf-8")
            fail_proc = subprocess.run(
                ["/bin/bash", "scripts/notarize-release.sh"],
                cwd=root,
                env=dict(env, FIXTURE_BAD_ENTITLEMENTS=bad_env_plist),
                capture_output=True,
                text=True,
            )
            self.assertNotEqual(fail_proc.returncode, 0)
            self.assertIn("Invalid entitlements", fail_proc.stderr)

            dev_profile = profiles_dir / "dev-match.provisionprofile"
            dev_profile.write_bytes(
                plistlib.dumps(
                    {
                        "Name": "Mac Team Provisioning Profile: com.vibebuddy.mac",
                        "Entitlements": {
                            "com.apple.application-identifier": "LQAVR62TK2.com.vibebuddy.mac",
                            "com.apple.developer.team-identifier": "LQAVR62TK2",
                            "com.apple.developer.icloud-container-identifiers": ["iCloud.com.vibebuddy.app"],
                        },
                        "ProvisionsAllDevices": False,
                        "ProvisionedDevices": [self.local_udid],
                        "DeveloperCertificates": [self.apple_dev_cert],
                        "ExpirationDate": self.future,
                    },
                    fmt=plistlib.FMT_XML,
                )
            )
            non_dev_id_proc = subprocess.run(
                ["/bin/bash", "scripts/notarize-release.sh"],
                cwd=root,
                env=dict(env, SONORI_NOTARY_SIGN_IDENTITY="Apple Development: Fixture (B6NUMVUKU7)"),
                capture_output=True,
                text=True,
            )
            self.assertEqual(non_dev_id_proc.returncode, 2)
            self.assertIn("Developer ID Application", non_dev_id_proc.stderr)

    def test_build_app_with_sign_identity_uses_resolve_signing_and_never_embeds_mismatch(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            (root / "scripts").mkdir()
            scripts = Path(__file__).resolve().parent
            for name in ("build-app.sh", "resolve-signing.py", "stable-sign-identity.sh"):
                dst = root / "scripts" / name
                shutil.copyfile(scripts / name, dst)
                dst.chmod(0o755)
            (root / "LICENSE").write_text("fixture")
            products = root / "products"
            products.mkdir()
            (products / "Sonori").write_text("fixture")
            (products / "SonoriMacOS_SonoriMacOS.bundle").mkdir()

            profiles_dir = root / "profiles"
            profiles_dir.mkdir()
            (profiles_dir / "direct.provisionprofile").write_bytes(
                plistlib.dumps(
                    {
                        "Name": "Mac Team Direct Provisioning Profile: com.vibebuddy.mac",
                        "Entitlements": {
                            "com.apple.application-identifier": "LQAVR62TK2.com.vibebuddy.mac",
                            "com.apple.developer.team-identifier": "LQAVR62TK2",
                            "com.apple.developer.icloud-container-identifiers": ["iCloud.com.vibebuddy.app"],
                        },
                        "ProvisionsAllDevices": True,
                        "DeveloperCertificates": [self.dev_id_cert],
                        "ExpirationDate": self.future,
                    },
                    fmt=plistlib.FMT_XML,
                )
            )
            (profiles_dir / "dev-mismatch.provisionprofile").write_bytes(
                plistlib.dumps(
                    {
                        "Name": "Mac Team Provisioning Profile: com.vibebuddy.mac",
                        "Entitlements": {
                            "com.apple.application-identifier": "LQAVR62TK2.com.vibebuddy.mac",
                            "com.apple.developer.team-identifier": "LQAVR62TK2",
                            "com.apple.developer.icloud-container-identifiers": ["iCloud.com.vibebuddy.app"],
                        },
                        "ProvisionsAllDevices": False,
                        "ProvisionedDevices": [self.local_udid],
                        "DeveloperCertificates": [self.other_dev_cert],
                        "ExpirationDate": self.future,
                    },
                    fmt=plistlib.FMT_XML,
                )
            )

            tools = root / "bin"
            tools.mkdir()
            codesign_log = root / "codesign.log"

            def add_tool(name, body):
                p = tools / name
                p.write_text(body)
                p.chmod(0o755)

            add_tool("cargo", "#!/bin/bash\nexit 0\n")
            add_tool(
                "security",
                "#!/bin/bash\n"
                "if [[ \"$1\" == find-identity ]]; then\n"
                f"  printf '  1) {self.apple_dev_sha1} \"Apple Development: Fixture (B6NUMVUKU7)\"\\n'\n"
                f"  printf '  2) {self.dev_id_sha1} \"Developer ID Application: Fixture (LQAVR62TK2)\"\\n'\n"
                "  exit 0\n"
                "fi\n"
                "if [[ \"$1\" == cms && \"$2\" == -D && \"$3\" == -i ]]; then cat \"$4\"; exit 0; fi\n"
                "exit 1\n",
            )
            add_tool(
                "codesign",
                f"#!/bin/bash\nprintf '%s\\n' \"$*\" >> '{codesign_log}'\nexit 0\n",
            )
            env = dict(
                os.environ,
                PATH=f"{tools}:{os.environ['PATH']}",
                FIXTURE_PRODUCTS=str(products),
                SONORI_PROVISIONING_PROFILES_DIR=str(profiles_dir),
                SONORI_LOCAL_UDID=self.local_udid,
                SONORI_APP_DIR=str(root / "out" / "VibeBuddy.app"),
            )

            auto_res = subprocess.run(
                ["/bin/bash", "scripts/build-app.sh"],
                cwd=root,
                env=dict(env, SONORI_SIGN_IDENTITY="auto"),
                capture_output=True,
                text=True,
            )
            self.assertEqual(auto_res.returncode, 0, auto_res.stderr)
            self.assertTrue((root / "out/VibeBuddy.app/Contents/embedded.provisionprofile").is_file())
            auto_lines = codesign_log.read_text().splitlines()
            self.assertTrue(
                any(
                    "--options runtime --timestamp --entitlements " in line
                    and f"--sign {self.dev_id_sha1}" in line
                    and "XXXXXX" not in line
                    for line in auto_lines
                ),
                auto_lines,
            )

            codesign_log.unlink()
            dev_res = subprocess.run(
                ["/bin/bash", "scripts/build-app.sh"],
                cwd=root,
                env=dict(env, SONORI_SIGN_IDENTITY="Apple Development: Fixture (B6NUMVUKU7)"),
                capture_output=True,
                text=True,
            )
            self.assertEqual(dev_res.returncode, 0, dev_res.stderr)
            self.assertIn("cert_sha1_mismatch", dev_res.stderr)
            self.assertFalse((root / "out/VibeBuddy.app/Contents/embedded.provisionprofile").exists())
            dev_lines = codesign_log.read_text().splitlines()
            self.assertFalse(any("--entitlements" in line for line in dev_lines), dev_lines)
            self.assertTrue(any(f"--sign {self.apple_dev_sha1}" in line for line in dev_lines), dev_lines)

            tsv_res = subprocess.run(
                [sys.executable, "-B", "scripts/resolve-signing.py", "--identity", "auto", "--format", "tsv"],
                cwd=root,
                env=env,
                capture_output=True,
                text=True,
            )
            self.assertEqual(tsv_res.returncode, 0, tsv_res.stderr)
            cols = tsv_res.stdout.rstrip("\n").split("\t")
            self.assertEqual(len(cols), 5)
            self.assertEqual(cols[0], "Developer ID Application: Fixture (LQAVR62TK2)")
            self.assertEqual(cols[1], self.dev_id_sha1)
            self.assertEqual(cols[3], "LQAVR62TK2")

            id_res = subprocess.run(
                ["/bin/bash", "scripts/stable-sign-identity.sh"],
                cwd=root,
                env=dict(env, SONORI_SIGN_IDENTITY="auto"),
                capture_output=True,
                text=True,
            )
            self.assertEqual(id_res.returncode, 0, id_res.stderr)
            self.assertEqual(id_res.stdout.strip(), "Developer ID Application: Fixture (LQAVR62TK2)")

            reject_adhoc = subprocess.run(
                ["/bin/bash", "scripts/stable-sign-identity.sh"],
                cwd=root,
                env=dict(env, SONORI_SIGN_IDENTITY="-"),
                capture_output=True,
                text=True,
            )
            self.assertEqual(reject_adhoc.returncode, 2)


if __name__ == "__main__":
    unittest.main()
