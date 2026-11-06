import importlib.util
import json
from pathlib import Path
import tempfile
import unittest
import os
import subprocess
import sys

spec = importlib.util.spec_from_file_location("installer", Path(__file__).with_name("sonori-hooks.py"))
installer = importlib.util.module_from_spec(spec)
spec.loader.exec_module(installer)

class InstallerTests(unittest.TestCase):
    def test_grok_custom_home_is_used_without_touching_default(self):
        with tempfile.TemporaryDirectory() as root:
            home = Path(root); custom = home / "custom-grok"
            installer.configure(home, "install", ["grok-build"], custom)
            path = custom / "hooks/sonori.json"
            hooks = json.loads(path.read_text())["hooks"]
            self.assertEqual(set(hooks), {"UserPromptSubmit", "Stop"})
            self.assertFalse((home / ".grok").exists())
            installer.configure(home, "uninstall", ["grok-build"], custom)
            self.assertNotIn("sonori-hook.sh", path.read_text())

    def test_zcode_installs_under_events_and_turns_on_the_switch(self):
        with tempfile.TemporaryDirectory() as root:
            home = Path(root).resolve()
            installer.configure(home, "install", ["zcode"])
            path = home / ".zcode/cli/config.json"
            value = json.loads(path.read_text())
            self.assertTrue(value["hooks"]["enabled"])
            self.assertEqual(sorted(value["hooks"][installer.ZCODE_EVENTS_KEY]), ["Stop", "UserPromptSubmit"])
            script = str(home / "Library/Application Support/Sonori/bin/sonori-hook.sh")
            for event in ["UserPromptSubmit", "Stop"]:
                [entry] = value["hooks"][installer.ZCODE_EVENTS_KEY][event]
                self.assertEqual(entry["hooks"], [{"type": "process", "command": script, "args": ["zcode"], "timeoutMs": 10000}])
            installer.configure(home, "install", ["zcode"])
            self.assertEqual(json.loads(path.read_text()), value)

    def test_zcode_switched_off_hooks_stop_the_install_and_leave_the_file(self):
        with tempfile.TemporaryDirectory() as root:
            home = Path(root).resolve()
            path = home / ".zcode/cli/config.json"
            path.parent.mkdir(parents=True)
            path.write_text(json.dumps({"mcp": {"keep": True}, "hooks": {"enabled": False, "timeoutMs": 700}}))
            raw = path.read_bytes()
            with self.assertRaises(ValueError): installer.configure(home, "install", ["zcode"])
            self.assertEqual(path.read_bytes(), raw)
            # An explicit `enabled: true` installs without touching it.
            path.write_text(json.dumps({"mcp": {"keep": True}, "hooks": {"enabled": True, "timeoutMs": 700}}))
            installer.configure(home, "install", ["zcode"])
            value = json.loads(path.read_text())
            self.assertEqual(value["mcp"], {"keep": True})
            self.assertTrue(value["hooks"]["enabled"])
            self.assertEqual(value["hooks"]["timeoutMs"], 700)

    def test_zcode_legacy_shell_entry_migrates_and_uninstall_cleans_both_forms(self):
        with tempfile.TemporaryDirectory() as root:
            home = Path(root).resolve()
            path = home / ".zcode/cli/config.json"
            path.parent.mkdir(parents=True)
            script = str(home / "Library/Application Support/Sonori/bin/sonori-hook.sh")
            command = f"'{script}' zcode"
            legacy = {"type": "command", "command": command}
            own = {"type": "process", "command": script, "args": ["zcode"], "timeoutMs": 10000}
            other = {"type": "command", "command": "other"}
            path.write_text(json.dumps({"hooks": {"timeoutMs": 700, "events": {"Stop": [{"hooks": [other]}, {"hooks": [legacy]}]}}}))
            installer.configure(home, "install", ["zcode"])
            value = json.loads(path.read_text())
            self.assertTrue(value["hooks"]["enabled"])
            self.assertEqual(value["hooks"]["events"]["Stop"], [{"hooks": [other]}, {"hooks": [own]}])
            installer.configure(home, "uninstall", ["zcode"])
            self.assertEqual(json.loads(path.read_text()),
                             {"hooks": {"enabled": True, "timeoutMs": 700, "events": {"Stop": [{"hooks": [other]}]}}})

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
            self.assertEqual({k: v for k, v in value.items() if k != "sonori"}, other)
            self.assertEqual(sorted(value["sonori"]), ["PreInvocation", "Stop"])
            for event in ["PreInvocation", "Stop"]:
                [entry] = value["sonori"][event]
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
        for agent in ["claude", "gemini", "cursor", "opencode"]:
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

if __name__ == '__main__': unittest.main()
