#!/usr/bin/env python3
"""Offline regression checks for scripts/check: its steps run on stub tools, never real keys."""
import sys
sys.dont_write_bytecode = True

import importlib.util
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

CHECK = Path(__file__).resolve().with_name("check")
CHECK_ARCH = Path(__file__).resolve().with_name("check-architecture.py")


def load_architecture_gate():
    spec = importlib.util.spec_from_file_location("check_architecture", CHECK_ARCH)
    module = importlib.util.module_from_spec(spec)
    assert spec.loader is not None
    spec.loader.exec_module(module)
    return module


class CheckTests(unittest.TestCase):
    def test_native_tests_run_without_inherited_development_credentials(self):
        with tempfile.TemporaryDirectory() as temp:
            stubs = Path(temp)
            names = stubs / "names"
            commands = stubs / "commands"
            for tool in ("cargo", "swift", "python3", "node"):
                stub = stubs / tool
                stub.write_text(
                    f"#!/bin/sh\nenv | sed 's/=.*//' >> '{names}'\n"
                    f"printf '%s\\n' \"{tool} $*\" >> '{commands}'\n"
                )
                stub.chmod(0o755)
            environment = dict(os.environ, PATH=f"{stubs}:{os.environ['PATH']}",
                               SONORI_DEVELOPMENT_CREDENTIALS="1", XAI_API_KEY="fixture", GEMINI_API_KEY="fixture")
            subprocess.run([str(CHECK)], env=environment, check=True, capture_output=True)
            seen = set(names.read_text().split())
            self.assertIn("PATH", seen)
            self.assertEqual({"SONORI_DEVELOPMENT_CREDENTIALS", "XAI_API_KEY", "GEMINI_API_KEY"} & seen, set())
            steps = commands.read_text().splitlines()
            self.assertIn("python3 -I -B scripts/check-architecture.py", steps)
            self.assertIn("swift test --package-path platforms/macos", steps)
            self.assertIn("cargo build --release -p sonori-host-api", steps)

    def test_swiftui_perf_check_invoked_when_present_and_ignored_when_missing(self):
        with tempfile.TemporaryDirectory() as temp:
            stubs = Path(temp)
            commands = stubs / "commands"
            for tool in ("cargo", "swift", "python3", "node"):
                stub = stubs / tool
                stub.write_text(f"#!/bin/sh\nprintf '%s\\n' \"{tool} $*\" >> '{commands}'\n")
                stub.chmod(0o755)

            perf_script = stubs / "check_swiftui_perf.py"
            perf_script.write_text("#!/usr/bin/env python3\n")
            perf_script.chmod(0o755)

            env_with_perf = dict(os.environ, PATH=f"{stubs}:{os.environ['PATH']}", SONORI_SWIFTUI_PERF_CHECK=str(perf_script))
            subprocess.run([str(CHECK)], env=env_with_perf, check=True, capture_output=True)
            steps_with = commands.read_text().splitlines()
            self.assertTrue(any(f"python3 -I -B {perf_script}" in s for s in steps_with))

            commands.unlink()
            missing_script = stubs / "nonexistent.py"
            env_without_perf = dict(os.environ, PATH=f"{stubs}:{os.environ['PATH']}", SONORI_SWIFTUI_PERF_CHECK=str(missing_script))
            subprocess.run([str(CHECK)], env=env_without_perf, check=True, capture_output=True)
            steps_without = commands.read_text().splitlines()
            self.assertFalse(any("nonexistent.py" in s for s in steps_without))

            commands.unlink()
            env_without_home = dict(os.environ, PATH=f"{stubs}:{os.environ['PATH']}")
            env_without_home.pop("HOME", None)
            env_without_home.pop("SONORI_SWIFTUI_PERF_CHECK", None)
            subprocess.run([str(CHECK)], env=env_without_home, check=True, capture_output=True)
            steps_without_home = commands.read_text().splitlines()
            self.assertFalse(any("check_swiftui_perf.py" in s for s in steps_without_home))

    def test_macos_overlay_panel_gate_blocks_raw_nspanel_and_hides_on_deactivate(self):
        gate = load_architecture_gate()
        with tempfile.TemporaryDirectory() as temp:
            sources = Path(temp) / "SonoriMacOS"
            sources.mkdir(parents=True)
            base_panel = sources / "ResidentOverlayPanel.swift"
            base_panel.write_text("open class ResidentOverlayPanel: NSPanel {}\n", encoding="utf-8")
            menu_panel = sources / "MenuBarPanel.swift"
            menu_panel.write_text("public final class MenuBarPanel: ResidentOverlayPanel {}\n", encoding="utf-8")
            gate.check_macos_overlay_panel_invariants(Path(temp))

            menu_panel.write_text("public final class MenuBarPanel: NSPanel {}\n", encoding="utf-8")
            with self.assertRaises(SystemExit) as raw_ctx:
                gate.check_macos_overlay_panel_invariants(Path(temp))
            self.assertIn("MenuBarPanel.swift", str(raw_ctx.exception))

            menu_panel.write_text(
                "public final class MenuBarPanel: ResidentOverlayPanel {\n"
                "    func bad() { hidesOnDeactivate = true }\n"
                "}\n",
                encoding="utf-8",
            )
            with self.assertRaises(SystemExit) as hide_ctx:
                gate.check_macos_overlay_panel_invariants(Path(temp))
            self.assertIn("hidesOnDeactivate = true", str(hide_ctx.exception))

    def test_repository_hygiene_passes_on_valid_structure(self):
        gate = load_architecture_gate()
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / "docs").mkdir()
            (root / "README.md").write_text("# Test\n[Guide](docs/GUIDE.md)\n", encoding="utf-8")
            (root / "docs" / "GUIDE.md").write_text("# Guide\n[Back](../README.md)\n", encoding="utf-8")
            gate.check_repository_hygiene(root)

    def test_repository_hygiene_fails_on_forbidden_path(self):
        gate = load_architecture_gate()
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / "LESSONS.md").write_text("# Forbidden\n", encoding="utf-8")
            with self.assertRaises(SystemExit) as ctx:
                gate.check_repository_hygiene(root)
            self.assertIn("LESSONS.md", str(ctx.exception))

        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / "Resources").mkdir()
            (root / "Resources" / "AppIcon.png").write_bytes(b"fake png")
            with self.assertRaises(SystemExit) as ctx:
                gate.check_repository_hygiene(root)
            self.assertIn("Resources/AppIcon.png", str(ctx.exception))

    def test_repository_hygiene_fails_on_broken_relative_link(self):
        gate = load_architecture_gate()
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / "README.md").write_text("[Missing](docs/NONEXISTENT.md)\n", encoding="utf-8")
            with self.assertRaises(SystemExit) as ctx:
                gate.check_repository_hygiene(root)
            self.assertIn("Broken markdown link", str(ctx.exception))

    def test_repository_hygiene_fails_when_docs_markdown_exceeds_200_lines(self):
        gate = load_architecture_gate()
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / "docs").mkdir()
            long_content = "\n".join(f"line {i}" for i in range(205)) + "\n"
            (root / "docs" / "LONG.md").write_text(long_content, encoding="utf-8")
            with self.assertRaises(SystemExit) as ctx:
                gate.check_repository_hygiene(root)
            self.assertIn("exceeds 200 lines", str(ctx.exception))

    def test_repository_hygiene_git_catches_forbidden_tracked_files_and_untracked_nested_long_markdown(self):
        gate = load_architecture_gate()
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            subprocess.run(["git", "init"], cwd=root, check=True, capture_output=True)
            subprocess.run(["git", "config", "user.name", "Test"], cwd=root, check=True)
            subprocess.run(["git", "config", "user.email", "test@example.com"], cwd=root, check=True)

            (root / "README.md").write_text("# Ok\n", encoding="utf-8")
            (root / ".env").write_text("SECRET=1\n", encoding="utf-8")
            subprocess.run(["git", "add", "-f", ".env"], cwd=root, check=True, capture_output=True)
            with self.assertRaises(SystemExit) as ctx:
                gate.check_repository_hygiene(root)
            self.assertIn(".env", str(ctx.exception))

            subprocess.run(["git", "rm", "-f", ".env"], cwd=root, check=True, capture_output=True)

            (root / ".envrc").write_text("use secrets XAI_API_KEY\n", encoding="utf-8")
            subprocess.run(["git", "add", "-f", ".envrc"], cwd=root, check=True, capture_output=True)
            with self.assertRaises(SystemExit) as ctx:
                gate.check_repository_hygiene(root)
            self.assertIn(".envrc", str(ctx.exception))

            subprocess.run(["git", "rm", "-f", ".envrc"], cwd=root, check=True, capture_output=True)

            (root / ".secrets").write_text("XAI_API_KEY\nOPENAI_API_KEY\n", encoding="utf-8")
            subprocess.run(["git", "add", "-f", ".secrets"], cwd=root, check=True, capture_output=True)
            gate.check_repository_hygiene(root)

            (root / ".secrets").write_text("XAI_API_KEY=secret\n", encoding="utf-8")
            with self.assertRaises(SystemExit) as ctx:
                gate.check_repository_hygiene(root)
            self.assertIn(".secrets", str(ctx.exception))

            subprocess.run(["git", "rm", "-f", ".secrets"], cwd=root, check=True, capture_output=True)

            (root / "bad.pyc").write_bytes(b"pyc")
            subprocess.run(["git", "add", "-f", "bad.pyc"], cwd=root, check=True, capture_output=True)
            with self.assertRaises(SystemExit) as ctx:
                gate.check_repository_hygiene(root)
            self.assertIn("bad.pyc", str(ctx.exception))

            subprocess.run(["git", "rm", "-f", "bad.pyc"], cwd=root, check=True, capture_output=True)

            (root / ".agents").mkdir()
            (root / ".agents" / "task.json").write_text("{}", encoding="utf-8")
            subprocess.run(["git", "add", "-f", ".agents/task.json"], cwd=root, check=True, capture_output=True)
            with self.assertRaises(SystemExit) as ctx:
                gate.check_repository_hygiene(root)
            self.assertIn(".agents/task.json", str(ctx.exception))

            subprocess.run(["git", "rm", "-f", ".agents/task.json"], cwd=root, check=True, capture_output=True)

            (root / "docs" / "sub").mkdir(parents=True)
            long_content = "\n".join(f"line {i}" for i in range(205)) + "\n"
            (root / "docs" / "sub" / "LONG.md").write_text(long_content, encoding="utf-8")
            with self.assertRaises(SystemExit) as ctx:
                gate.check_repository_hygiene(root)
            self.assertIn("exceeds 200 lines", str(ctx.exception))

    def test_repository_hygiene_markdown_links_with_parentheses_and_url_encoding(self):
        gate = load_architecture_gate()
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / "docs").mkdir()
            (root / "docs" / "spec_(v1).md").write_text("# Spec\n", encoding="utf-8")
            (root / "docs" / "my file.md").write_text("# File\n", encoding="utf-8")
            (root / "README.md").write_text(
                "# Test\n"
                "- [Spec](docs/spec_(v1).md)\n"
                "- [Encoded](docs/my%20file.md)\n"
                "- [Angle](<docs/my file.md>)\n"
                "<!-- [Ignored Comment](docs/nonexistent.md) -->\n"
                "`[Ignored Code](docs/nonexistent.md)`\n",
                encoding="utf-8",
            )
            gate.check_repository_hygiene(root)

    def test_repository_hygiene_fails_on_root_escaping_link(self):
        gate = load_architecture_gate()
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / "README.md").write_text("[Escapes](../outside.md)\n", encoding="utf-8")
            with self.assertRaises(SystemExit) as ctx:
                gate.check_repository_hygiene(root)
            self.assertIn("escapes repository root", str(ctx.exception))

    def test_build_and_enum_layout_gate_rejects_bad_release_profile_lints_and_missing_o2(self):
        gate = load_architecture_gate()
        valid_root_toml = (
            "[workspace]\n"
            'resolver = "2"\n\n'
            "[workspace.lints.clippy]\n"
            'large_enum_variant = "deny"\n\n'
            "[profile.release]\n"
            "opt-level = 3\n"
            'lto = "thin"\n'
            "codegen-units = 1\n"
            'panic = "unwind"\n'
        )
        valid_build_rs = 'fn compile() { Command::new("clang").args(["-O2", "-fobjc-arc"]); }\n'

        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / "Cargo.toml").write_text(valid_root_toml, encoding="utf-8")
            for crate in gate.WORKSPACE_CRATES:
                crate_dir = root / "crates" / crate
                crate_dir.mkdir(parents=True, exist_ok=True)
                (crate_dir / "Cargo.toml").write_text(
                    f'[package]\nname = "{crate}"\nversion = "0.1.0"\n\n[lints]\nworkspace = true\n',
                    encoding="utf-8",
                )
            build_rs = root / "crates" / "sonori-macos-sys" / "build.rs"
            build_rs.write_text(valid_build_rs, encoding="utf-8")

            gate.check_build_and_enum_layout(root)

            (root / "Cargo.toml").write_text(
                '[workspace]\nresolver = "2"\n[workspace.lints.clippy]\nlarge_enum_variant = "deny"\n',
                encoding="utf-8",
            )
            with self.assertRaises(SystemExit) as missing_rel:
                gate.check_build_and_enum_layout(root)
            self.assertIn("[profile.release]", str(missing_rel.exception))

            (root / "Cargo.toml").write_text(
                valid_root_toml.replace('panic = "unwind"', 'panic = "abort"'),
                encoding="utf-8",
            )
            with self.assertRaises(SystemExit) as bad_panic:
                gate.check_build_and_enum_layout(root)
            self.assertIn('panic = "unwind"', str(bad_panic.exception))

            (root / "Cargo.toml").write_text(valid_root_toml, encoding="utf-8")
            build_rs.write_text(
                'fn compile() { Command::new("clang").args(["-fobjc-arc"]); }\n',
                encoding="utf-8",
            )
            with self.assertRaises(SystemExit) as missing_o2:
                gate.check_build_and_enum_layout(root)
            self.assertIn('"-O2"', str(missing_o2.exception))

            build_rs.write_text(valid_build_rs, encoding="utf-8")
            (root / "crates" / "sonori-app" / "Cargo.toml").write_text(
                '[package]\nname = "sonori-app"\nversion = "0.1.0"\n',
                encoding="utf-8",
            )
            with self.assertRaises(SystemExit) as missing_lints:
                gate.check_build_and_enum_layout(root)
            self.assertIn("sonori-app/Cargo.toml", str(missing_lints.exception))

    def test_version_sync_gate(self):
        gate = load_architecture_gate()
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / "Cargo.toml").write_text(
                '[workspace.package]\nversion = "0.18.0"\n', encoding="utf-8"
            )
            update_dir = root / "crates" / "sonori-contract" / "src"
            update_dir.mkdir(parents=True)
            (update_dir / "update.rs").write_text(
                'pub const SONORI_BUILD_NUMBER: &str = "37";\n', encoding="utf-8"
            )
            scripts_dir = root / "scripts"
            scripts_dir.mkdir(parents=True)
            (scripts_dir / "build-app.sh").write_text(
                'version="${SONORI_VERSION:-0.18.0}"\nbuild="${SONORI_BUILD:-37}"\n',
                encoding="utf-8",
            )
            gate.check_version_sync(root)

            (root / "Cargo.toml").write_text(
                '[workspace.package]\nversion = "0.19.0"\n', encoding="utf-8"
            )
            with self.assertRaises(SystemExit) as ctx:
                gate.check_version_sync(root)
            self.assertIn("Version mismatch", str(ctx.exception))

            (root / "Cargo.toml").write_text(
                '[workspace.package]\nversion = "0.18.0"\n', encoding="utf-8"
            )
            (update_dir / "update.rs").write_text(
                'pub const SONORI_BUILD_NUMBER: &str = "38";\n', encoding="utf-8"
            )
            with self.assertRaises(SystemExit) as ctx:
                gate.check_version_sync(root)
            self.assertIn("Build number mismatch", str(ctx.exception))


if __name__ == "__main__":
    unittest.main()
