#!/usr/bin/env python3
"""Offline regression checks for scripts/check: its steps run on stub tools, never real keys."""
import importlib.util
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

CHECK = Path(__file__).resolve().with_name("check")
CHECK_MIGRATION = Path(__file__).resolve().with_name("check-rust-migration.py")


def load_migration_gate():
    spec = importlib.util.spec_from_file_location("check_rust_migration", CHECK_MIGRATION)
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
            self.assertIn("swift test --package-path platforms/macos", steps)
            self.assertIn("cargo build --release -p sonori-host-api", steps)

    def test_macos_overlay_panel_gate_blocks_raw_nspanel_and_hides_on_deactivate(self):
        gate = load_migration_gate()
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


if __name__ == "__main__":
    unittest.main()
