import sys
sys.dont_write_bytecode = True

import importlib.util
import json
from pathlib import Path
import tempfile
import unittest
import os
import subprocess

spec = importlib.util.spec_from_file_location("installer", Path(__file__).with_name("sonori-hooks.py"))
installer = importlib.util.module_from_spec(spec)
spec.loader.exec_module(installer)

class InstallerTests(unittest.TestCase):
    def test_grok_custom_home_is_used_without_touching_default(self):
        import shlex
        with tempfile.TemporaryDirectory() as root:
            home = Path(root).resolve(); custom = home / "custom-grok"
            with self.assertRaises(ValueError):
                installer.configure(home, "install", ["grok-build"], custom)
            path = custom / "hooks/sonori.json"
            path.parent.mkdir(parents=True, exist_ok=True)
            command = shlex.quote(str(home / "Library/Application Support/Sonori/bin/sonori-hook.sh")) + " grok-build"
            own = {"type": "command", "command": command}
            other = {"type": "command", "command": "other-hook"}
            path.write_text(json.dumps({"hooks": {"UserPromptSubmit": [{"hooks": [own]}], "Stop": [{"hooks": [own, other]}]}}))
            installer.configure(home, "uninstall", ["grok-build"], custom)
            self.assertFalse((home / ".grok").exists())
            self.assertNotIn("sonori-hook.sh", path.read_text())
            self.assertIn("other-hook", path.read_text())

    def test_all_agents_idempotent_and_uninstall_preserves_other_hooks(self):
        with tempfile.TemporaryDirectory() as root:
            home = Path(root)
            for agent, (relative, _) in installer.AGENTS.items():
                p = home / relative; p.parent.mkdir(parents=True, exist_ok=True)
                other = {"hooks": [{"type":"command", "command":"other-command"}]}
                p.write_text(json.dumps({"unrelated":{"setting":42},"hooks":{"Stop":[other],"Empty":[{"hooks":[]}]}}))
            legacy = home / ".config/opencode/plugins/vibebuddy.js"
            legacy.parent.mkdir(parents=True); legacy.write_text("// preserved legacy")
            agents = list(installer.AGENTS)
            result = installer.configure(home, "install", agents)
            for item in result:
                if item.get("backup"): self.assertEqual(os.stat(item["backup"]).st_mode & 0o777, 0o600)
            files = [home / spec[0] for spec in installer.AGENTS.values()]
            installed = [p.read_bytes() for p in files]
            backups = list(home.rglob("*.bak.*"))
            installer.configure(home, "install", agents)
            self.assertEqual(installed, [p.read_bytes() for p in files])
            self.assertEqual(len(backups), len(list(home.rglob("*.bak.*"))))
            # Concurrent unrelated edits after install must survive uninstall.
            for p in files:
                value = json.loads(p.read_text()); value["concurrent"] = "keep"; p.write_text(json.dumps(value))
            installer.configure(home, "uninstall", agents)
            for p in files:
                value = json.loads(p.read_text())
                self.assertEqual(value["unrelated"], {"setting":42})
                self.assertEqual(value["concurrent"], "keep")
                self.assertEqual(value["hooks"]["Empty"], [{"hooks":[]}])
                self.assertIn("other-command", p.read_text())
                self.assertNotIn("vibebuddy-hook.sh", p.read_text())
                self.assertNotIn("sonori-hook.sh", p.read_text())
            self.assertEqual(legacy.read_text(), "// preserved legacy")
            self.assertFalse((legacy.parent/"sonori.js").exists())

    def test_antigravity_owns_one_named_group_and_passes_the_event(self):
        with tempfile.TemporaryDirectory() as root:
            home = Path(root); p = home / ".gemini/config/hooks.json"; p.parent.mkdir(parents=True)
            other = {"reminder": {"PreInvocation": [{"type": "command", "command": "./reminder.sh"}]},
                     "gate": {"Stop": [{"type": "command", "command": "./gate.sh", "timeout": 5}]}}
            p.write_text(json.dumps(other))
            installer.configure(home, "install", ["antigravity"])
            value = json.loads(p.read_text())
            self.assertNotIn("hooks", value, "Antigravity's file maps hook names to events")
            self.assertEqual({k: v for k, v in value.items() if k != "vibebuddy"}, other)
            self.assertEqual(sorted(value["vibebuddy"]), ["Stop"])
            for event in ["Stop"]:
                [entry] = value["vibebuddy"][event]
                self.assertTrue(entry["command"].endswith(" antigravity " + event), entry)
                self.assertEqual(entry["timeout"], 10)
            installer.configure(home, "install", ["antigravity"])
            self.assertEqual(json.loads(p.read_text()), value)
            installer.configure(home, "uninstall", ["antigravity"])
            self.assertEqual(json.loads(p.read_text()), other)

    def test_retired_opencode_plugin_is_removed_only_when_unedited(self):
        with tempfile.TemporaryDirectory() as root:
            home = Path(root)
            plugin = home / ".config/opencode/plugins/sonori.js"
            plugin.parent.mkdir(parents=True)
            with self.assertRaises(ValueError): installer.configure(home, "install", ["opencode"])
            plugin.write_text("// custom edit")
            with self.assertRaises(ValueError): installer.configure(home, "uninstall", ["opencode"])
            self.assertEqual(plugin.read_text(), "// custom edit")

    def test_edited_owned_hook_is_not_removed(self):
        with tempfile.TemporaryDirectory() as root:
            home=Path(root); installer.configure(home,"install",["codex"])
            p=home/".codex/hooks.json"; d=json.loads(p.read_text()); d["hooks"]["Stop"][0]["hooks"][0]["timeout"]=77; p.write_text(json.dumps(d))
            installer.configure(home,"uninstall",["codex"])
            self.assertIn('77',p.read_text())

    def test_retired_target_rejected_before_any_write(self):
        for agent in ["claude", "claude-code", "zcode", "grok-build", "gemini", "cursor", "opencode"]:
            with self.subTest(agent=agent), tempfile.TemporaryDirectory() as root:
                result = subprocess.run([sys.executable, str(Path(__file__).with_name("sonori-hooks.py")),
                                         "install", "--home", root, "--agents", agent], capture_output=True)
                self.assertEqual(result.returncode, 2)
                self.assertEqual(list(Path(root).iterdir()), [])

    def test_retired_gemini_uninstall_cleans_only_owned_hook(self):
        import shlex
        for explicit in (True, False):
            with self.subTest(explicit=explicit), tempfile.TemporaryDirectory() as root:
                home = Path(root).resolve()
                path = home / ".gemini/settings.json"
                path.parent.mkdir()
                command = shlex.quote(str(home / "Library/Application Support/Sonori/bin/sonori-hook.sh")) + " gemini"
                own = {"type": "command", "command": command}
                other = {"type": "command", "command": "unrelated"}
                path.write_text(json.dumps({"theme": "keep", "hooks": {"AfterAgent": [{"hooks": [own, other]}]}}))
                args = [sys.executable, str(Path(__file__).with_name("sonori-hooks.py")), "uninstall", "--home", root]
                if explicit: args += ["--agents", "gemini"]
                result = subprocess.run(args, capture_output=True)
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(json.loads(path.read_text()), {"theme": "keep", "hooks": {"AfterAgent": [{"hooks": [other]}]}})

    def test_changed_file_and_symlink_refused(self):
        with tempfile.TemporaryDirectory() as root:
            p=Path(root)/"config.json"; p.write_bytes(b'new')
            with self.assertRaises(ValueError): installer.write_checked(p,b'old',b'overwrite')
            self.assertEqual(p.read_bytes(),b'new')
            link=Path(root)/"link"; link.symlink_to(p)
            with self.assertRaises(ValueError): installer.write_checked(link,b'new',b'overwrite')

    def test_install_upgrades_and_removes_legacy_sonori_hooks(self):
        import shlex
        with tempfile.TemporaryDirectory() as root:
            home = Path(root).resolve()
            codex_path = home / ".codex/hooks.json"
            codex_path.parent.mkdir(parents=True)
            legacy_cmd = shlex.quote(str(home / "Library/Application Support/Sonori/bin/sonori-hook.sh")) + " codex"
            codex_path.write_text(json.dumps({
                "hooks": {
                    "Stop": [
                        {"hooks": [{"type": "command", "command": legacy_cmd}]},
                        {"hooks": [{"type": "command", "command": "keep-other"}]},
                    ]
                }
            }))
            agy_path = home / ".gemini/config/hooks.json"
            agy_path.parent.mkdir(parents=True)
            legacy_agy_cmd = shlex.quote(str(home / "Library/Application Support/Sonori/bin/sonori-hook.sh")) + " antigravity Stop"
            agy_path.write_text(json.dumps({
                "sonori": {"Stop": [{"type": "command", "command": legacy_agy_cmd, "timeout": 10}]},
                "other": {"Stop": [{"type": "command", "command": "./keep.sh"}]},
            }))
            installer.configure(home, "install", ["codex", "antigravity"])
            codex_text = codex_path.read_text()
            self.assertNotIn("sonori-hook.sh", codex_text)
            self.assertIn("vibebuddy-hook.sh", codex_text)
            self.assertIn("keep-other", codex_text)
            agy_data = json.loads(agy_path.read_text())
            self.assertNotIn("sonori", agy_data)
            self.assertIn("vibebuddy", agy_data)
            self.assertIn("other", agy_data)

if __name__ == '__main__': unittest.main()
