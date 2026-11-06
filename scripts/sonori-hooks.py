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
import tempfile

AGENTS = {"codex": (".codex/hooks.json", ["UserPromptSubmit", "Stop"]),
          "claude-code": (".claude/settings.json", ["UserPromptSubmit", "Stop"]),
          "antigravity": (".gemini/config/hooks.json", ["PreInvocation", "Stop"]),
          "grok-build": (".grok/hooks/sonori.json", ["UserPromptSubmit", "Stop"]),
          "zcode": (".zcode/cli/config.json", ["UserPromptSubmit", "Stop"])}
# Antigravity's file maps hook names to events (no top-level "hooks"); Sonori owns this one group.
# Its payload names no event, so the forwarder gets the event as a second argument.
ANTIGRAVITY_GROUP = "sonori"
# ZCode nests its events one level deeper (hooks.events) behind an `enabled` switch the
# installer turns on unless the user switched it off explicitly.
ZCODE_EVENTS_KEY = "events"

# Retired targets: uninstall only, so an old installation can be cleaned up.
LEGACY_AGENTS = {"gemini": (".gemini/settings.json", ["AfterAgent"]),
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
    support = home / "Library/Application Support/Sonori"
    support.mkdir(parents=True, exist_ok=True, mode=0o700)
    if support.resolve() != support:
        raise ValueError("refusing symlink support directory")
    result = []
    with (support / "hooks-install.lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        token = support / "hook-token"
        if action == "install" and not token.exists():
            write_checked(token, None, secrets.token_hex(32).encode())
        script = support / "bin/sonori-hook.sh"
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
            if action == "uninstall" and container not in after: continue
            if agent == "cursor" and action == "install": after.setdefault("version", 1)
            hooks = after.setdefault(container, {})
            if agent == "zcode":
                # ZCode runs nothing while hooks.enabled is false. Turning the switch on is part
                # of installing; an explicit off is the user's word and stops the install.
                if action == "install" and hooks.get("enabled") is False:
                    raise ValueError("zcode hooks are switched off (hooks.enabled: false); turn them on first")
                if action == "install" and "enabled" not in hooks: hooks["enabled"] = True
                if action == "uninstall" and ZCODE_EVENTS_KEY not in hooks: continue
                hooks = hooks.setdefault(ZCODE_EVENTS_KEY, {})
            command = shlex.quote(str(script)) + " " + agent
            own = {"command": command} if agent == "cursor" else {"type": "command", "command": command}
            if agent == "zcode": own = {"type": "process", "command": str(script), "args": [agent], "timeoutMs": 10000}
            legacy = {"type": "command", "command": command} if agent == "zcode" else None
            for event in events:
                if action == "uninstall" and event not in hooks: continue
                entries = hooks.setdefault(event, [])
                if legacy is not None and action == "install":
                    # Migrate only our earlier shell entry, preserving unrelated hooks.
                    for entry in entries:
                        entry["hooks"] = [own.copy() if h == legacy else h for h in entry.get("hooks", [])]
                if agent == "antigravity":
                    flat = {"type": "command", "command": command + " " + event, "timeout": 10}
                    if action == "install" and not any(e.get("command") == flat["command"] for e in entries): entries.append(flat)
                    if action == "uninstall":
                        hooks[event] = [e for e in entries if e.get("command") != flat["command"]]
                        if not hooks[event]: del hooks[event]
                elif agent == "cursor":
                    if action == "install" and not any(e.get("command") == command for e in entries): entries.append(own.copy())
                    if action == "uninstall": hooks[event] = [e for e in entries if e != own]
                else:
                    if action == "install" and not any(h == own for e in entries for h in e.get("hooks", [])):
                        entries.append({"hooks": [own.copy()]})
                    if action == "uninstall":
                        kept = []
                        for entry in entries:
                            owned = [h for h in entry.get("hooks", []) if h != own and h != legacy]
                            if len(owned) == len(entry.get("hooks", [])):
                                kept.append(entry)
                                continue
                            value = copy.deepcopy(entry)
                            value["hooks"] = owned
                            if value["hooks"] or set(value) - {"hooks", "matcher"}: kept.append(value)
                        hooks[event] = kept
                        if agent == "zcode" and not kept: del hooks[event]
            if agent == "zcode" and action == "uninstall" and not after[container].get(ZCODE_EVENTS_KEY):
                after[container].pop(ZCODE_EVENTS_KEY, None)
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
