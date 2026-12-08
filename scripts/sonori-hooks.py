#!/usr/bin/env python3
"""Install/uninstall only Sonori-owned hooks. No daemon launch or source scanning."""
import argparse
import copy
import datetime
import fcntl
import hashlib
import json
import os
from pathlib import Path
import secrets
import shlex
import sys
sys.dont_write_bytecode = True
import tempfile

AGENTS = {"codex": (".codex/hooks.json", ["Stop"]),
          "antigravity": (".gemini/config/hooks.json", ["Stop"])}
LEGACY_OPENING_EVENTS = ("UserPromptSubmit", "PreInvocation")
# Antigravity's file maps hook names to events (no top-level "hooks"); VibeBuddy owns this one group.
# Its payload names no event, so the forwarder gets the event as a second argument.
ANTIGRAVITY_GROUP = "vibebuddy"
LEGACY_ANTIGRAVITY_GROUP = "sonori"

# Retired targets: uninstall only, so an old installation can be cleaned up.
LEGACY_AGENTS = {"claude-code": (".claude/settings.json", ["UserPromptSubmit", "Stop"]),
                 "grok-build": (".grok/hooks/sonori.json", ["UserPromptSubmit", "Stop"]),
                 "gemini": (".gemini/settings.json", ["AfterAgent"]),
                 "cursor": (".cursor/hooks.json", ["afterAgentResponse", "stop"])}
# SHA-256 of the two OpenCode plugin files Sonori used to install (v1 and v2), so uninstall
# recognises its own copies without shipping the retired plugin sources.
OPENCODE_PLUGIN_DIGESTS = {
    "0c5e94d7aef385bca924e2b98db2d581d21227ed886bac043b9f3345cb74afc6",
    "b3a4844c01ef40d82fd3b0e0defe63c1c2918550c15dc397005e24020676d752",
}

def backup(path, raw):
    stamp = datetime.datetime.now().strftime("%Y%m%d-%H%M%S-%f")
    dest = Path(str(path) + ".bak." + stamp)
    fd = os.open(dest, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    with os.fdopen(fd, "wb") as handle:
        handle.write(raw)
    return str(dest)

def write_checked(path, old, data, mode=0o600):
    if path.is_symlink():
        raise ValueError("refusing symlink configuration")
    current = path.read_bytes() if path.exists() else None
    if current != old:
        raise ValueError("configuration changed concurrently; retry")
    if current == data:
        return None
    saved = backup(path, old) if old is not None else None
    fd, tmp = tempfile.mkstemp(prefix=".sonori-", dir=path.parent)
    try:
        with os.fdopen(fd, "wb") as handle:
            handle.write(data)
        os.chmod(tmp, mode)
        if (path.read_bytes() if path.exists() else None) != old:
            raise ValueError("configuration changed concurrently; retry")
        os.replace(tmp, path)
    finally:
        if os.path.exists(tmp):
            os.unlink(tmp)
    return saved

def configure(home, action, agents, grok_home=None):
    if action == "install" and any(agent in LEGACY_AGENTS or agent == "opencode" for agent in agents):
        raise ValueError("retired source is uninstall-only")
    home = Path(home).expanduser().resolve()
    support = home / "Library/Application Support/VibeBuddy"
    legacy_script = home / "Library/Application Support/Sonori/bin/sonori-hook.sh"
    support.mkdir(parents=True, exist_ok=True, mode=0o700)
    if support.resolve() != support:
        raise ValueError("refusing symlink support directory")
    result = []
    with (support / "hooks-install.lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        token = support / "hook-token"
        if action == "install" and not token.exists():
            write_checked(token, None, secrets.token_hex(32).encode())
        script = support / "bin/vibebuddy-hook.sh"
        if action == "install":
            script.parent.mkdir(exist_ok=True, mode=0o700)
            if script.parent.resolve() != script.parent: raise ValueError("refusing symlink script directory")
            raw = script.read_bytes() if script.exists() else None
            saved = write_checked(script, raw, (Path(__file__).parent / "hooks/sonori-hook.sh").read_bytes(), 0o700)
            if saved: result.append({"path": str(script), "backup": saved})
        for agent in agents:
            if agent == "opencode":
                # The OpenCode plugin is retired; only an unedited copy Sonori wrote is removed.
                path = home / ".config/opencode/plugins/sonori.js"
                if not path.exists(): continue
                owned = [digest for digest in OPENCODE_PLUGIN_DIGESTS]
                data = path.read_bytes()
                if path.is_symlink() or hashlib.sha256(data).hexdigest() not in owned:
                    raise ValueError("edited sonori.js retained")
                saved = backup(path, data)
                if path.read_bytes() != data: raise ValueError("plugin changed concurrently")
                path.unlink()
                result.append({"agent": agent, "path": str(path), "backup": saved, "status": "uninstalled"})
                continue
            relative, events = {**AGENTS, **LEGACY_AGENTS}[agent]
            path = Path(grok_home).expanduser().resolve() / "hooks/sonori.json" if agent == "grok-build" and grok_home else home / relative
            if action == "uninstall" and not path.exists(): continue
            path.parent.mkdir(parents=True, exist_ok=True)
            if path.parent.resolve() != path.parent or path.is_symlink(): raise ValueError("refusing symlink configuration")
            old = path.read_bytes() if path.exists() else None
            before = json.loads(old) if old is not None else {}
            after = copy.deepcopy(before)
            container = ANTIGRAVITY_GROUP if agent == "antigravity" else "hooks"
            command = shlex.quote(str(script)) + " " + agent
            legacy_command = shlex.quote(str(legacy_script)) + " " + agent
            own = {"command": command} if agent == "cursor" else {"type": "command", "command": command}
            legacy_own = {"command": legacy_command} if agent == "cursor" else {"type": "command", "command": legacy_command}
            if agent == "antigravity" and LEGACY_ANTIGRAVITY_GROUP in after:
                legacy_group = after.get(LEGACY_ANTIGRAVITY_GROUP)
                if isinstance(legacy_group, dict):
                    for ev_name in (*events, *LEGACY_OPENING_EVENTS):
                        if ev_name in legacy_group:
                            legacy_flat_cmd = legacy_command + " " + ev_name
                            legacy_group[ev_name] = [e for e in legacy_group.get(ev_name, []) if e.get("command") != legacy_flat_cmd]
                            if not legacy_group[ev_name]:
                                del legacy_group[ev_name]
                    if not legacy_group:
                        after.pop(LEGACY_ANTIGRAVITY_GROUP, None)
            if action == "uninstall" and container not in after:
                if after != before:
                    encoded = (json.dumps(after, ensure_ascii=False, indent=2) + "\n").encode()
                    assert json.loads(encoded) == after
                    saved = write_checked(path, old, encoded)
                    result.append({"agent": agent, "path": str(path), "backup": saved, "status": action})
                continue
            if agent == "cursor" and action == "install": after.setdefault("version", 1)
            hooks = after.setdefault(container, {})
            for legacy_ev in LEGACY_OPENING_EVENTS:
                if legacy_ev not in hooks:
                    continue
                entries = hooks.get(legacy_ev, [])
                if agent == "antigravity":
                    flat_cmds = {command + " " + legacy_ev, legacy_command + " " + legacy_ev}
                    hooks[legacy_ev] = [e for e in entries if e.get("command") not in flat_cmds]
                    if not hooks[legacy_ev]:
                        del hooks[legacy_ev]
                elif agent != "cursor":
                    kept = []
                    for entry in entries:
                        owned = [h for h in entry.get("hooks", []) if h not in (own, legacy_own)]
                        if len(owned) == len(entry.get("hooks", [])):
                            kept.append(entry)
                            continue
                        value = copy.deepcopy(entry)
                        value["hooks"] = owned
                        if value["hooks"] or set(value) - {"hooks", "matcher"}:
                            kept.append(value)
                    if kept:
                        hooks[legacy_ev] = kept
                    else:
                        del hooks[legacy_ev]
            for event in events:
                if action == "uninstall" and event not in hooks: continue
                entries = hooks.setdefault(event, [])
                if agent == "antigravity":
                    flat = {"type": "command", "command": command + " " + event, "timeout": 10}
                    if action == "install" and not any(e.get("command") == flat["command"] for e in entries): entries.append(flat)
                    if action == "uninstall":
                        hooks[event] = [e for e in entries if e.get("command") != flat["command"]]
                        if not hooks[event]: del hooks[event]
                elif agent == "cursor":
                    if action == "install":
                        entries[:] = [e for e in entries if e != legacy_own]
                        if not any(e.get("command") == command for e in entries): entries.append(own.copy())
                    if action == "uninstall": hooks[event] = [e for e in entries if e not in (own, legacy_own)]
                else:
                    if action == "install":
                        cleaned = []
                        for entry in entries:
                            kept_hooks = [h for h in entry.get("hooks", []) if h != legacy_own]
                            if len(kept_hooks) == len(entry.get("hooks", [])):
                                cleaned.append(entry)
                                continue
                            value = copy.deepcopy(entry)
                            value["hooks"] = kept_hooks
                            if value["hooks"] or set(value) - {"hooks", "matcher"}:
                                cleaned.append(value)
                        entries[:] = cleaned
                        if not any(h == own for e in entries for h in e.get("hooks", [])):
                            entries.append({"hooks": [own.copy()]})
                    if action == "uninstall":
                        kept = []
                        for entry in entries:
                            owned = [h for h in entry.get("hooks", []) if h not in (own, legacy_own)]
                            if len(owned) == len(entry.get("hooks", [])):
                                kept.append(entry)
                                continue
                            value = copy.deepcopy(entry)
                            value["hooks"] = owned
                            if value["hooks"] or set(value) - {"hooks", "matcher"}: kept.append(value)
                        hooks[event] = kept
            if agent == "antigravity" and action == "uninstall" and not after.get(container): after.pop(container, None)
            encoded = (json.dumps(after, ensure_ascii=False, indent=2) + "\n").encode()
            assert json.loads(encoded) == after
            saved = write_checked(path, old, encoded)
            result.append({"agent": agent, "path": str(path), "backup": saved, "status": action})
    return result

if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["install", "uninstall"])
    parser.add_argument("--home", type=Path, default=Path.home(), help="explicit test home for isolated validation")
    parser.add_argument("--grok-home", type=Path, help="Grok Build custom GROK_HOME (default: <home>/.grok)")
    parser.add_argument("--agents", nargs="+", choices=[*AGENTS, *LEGACY_AGENTS, "opencode"], default=None)
    args = parser.parse_args()
    if args.agents is None:
        args.agents = list(AGENTS) + (list(LEGACY_AGENTS) + ["opencode"] if args.action == "uninstall" else [])
    if args.action == "install" and any(agent in LEGACY_AGENTS or agent == "opencode" for agent in args.agents):
        parser.error("retired sources are available for uninstall only")
    try:
        print(json.dumps(configure(args.home, args.action, args.agents, args.grok_home), indent=2))
    except (ValueError, OSError, json.JSONDecodeError):
        parser.exit(1, "Hook configuration failed; existing edits retained. Check paths and configuration syntax.\n")
