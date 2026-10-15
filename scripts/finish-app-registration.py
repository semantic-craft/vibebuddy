#!/usr/bin/env python3
"""Remove only Sonori's known build/rollback launch entries; never edit bundles."""
import argparse
from pathlib import Path
import plistlib
import subprocess
import sys

ROOT = Path(__file__).resolve().parent.parent
LSREGISTER = "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister"
BUNDLE_ID = "com.sonori.agentvoice"


def require_sonori(path):
    with (path / "Contents/Info.plist").open("rb") as source:
        info = plistlib.load(source)
    if info.get("CFBundleIdentifier") != BUNDLE_ID:
        raise ValueError(f"Not a Sonori bundle: {path}")


def finish(generated=None, installed=None, retired=(), dry_run=False):
    outputs = [ROOT / "dist/Sonori.app", ROOT / "dist/development/Sonori.app"]
    if generated:
        outputs = [outputs[0 if generated == "standard" else 1]]
    # Refuse symlinked output directories that could point at an installed App.
    for path in outputs:
        if path.resolve() != path:
            raise ValueError(f"Refusing redirected output: {path}")
    installed_path = None
    if installed:
        installed_path = Path(installed).expanduser().resolve()
        allowed = [Path("/Applications/Sonori.app"), Path.home().resolve() / "Applications/Sonori.app"]
        if installed_path not in allowed:
            raise ValueError("Installed path must be /Applications/Sonori.app or ~/Applications/Sonori.app")
        require_sonori(installed_path)
    backup_root = Path.home().resolve() / "Applications/.Sonori-backups"
    for value in retired:
        path = Path(value).expanduser().resolve()
        if path.name != "Sonori.app" or backup_root not in path.parents:
            raise ValueError(f"Not an explicit Sonori rollback bundle: {path}")
        require_sonori(path)
        outputs.append(path)
    outputs = list(dict.fromkeys(path for path in outputs if path.exists()))
    for path in outputs:
        require_sonori(path)
    # Fail closed when process inspection is denied. Never stop a running App.
    processes = subprocess.check_output(["/bin/ps", "-axo", "comm="], text=True).splitlines()
    busy = {path for path in outputs if any(line.strip().startswith(str(path) + "/Contents/") for line in processes)}
    commands = []
    if installed_path:
        commands.append([LSREGISTER, "-f", str(installed_path)])
    commands.extend([LSREGISTER, "-u", str(path)] for path in outputs if path not in busy)
    failure = None
    for command in commands:
        print(("Would run: " if dry_run else "Running: ") + repr(command), flush=True)
        if not dry_run:
            try:
                subprocess.run(command, check=True)
            except (OSError, subprocess.CalledProcessError) as error:
                if failure is None:
                    failure = error
    for path in sorted(busy):
        print(f"Kept running acceptance entry: {path}", file=sys.stderr)
    if failure is not None:
        raise failure
    # A retained running entry is normal for a build hook, not a build failure.
    return 2 if busy and installed_path else 0


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--generated", choices=["standard", "development"], help="Build hook: unregister only this generated output")
    mode.add_argument("--installed", help="Installation/acceptance finish: register this installed App and unregister this checkout's outputs")
    parser.add_argument("--retired-app", action="append", default=[], help="Explicit historical bundle under ~/Applications/.Sonori-backups; no discovery or deletion")
    parser.add_argument("--dry-run", action="store_true")
    args = parser.parse_args()
    if args.retired_app and not args.installed:
        parser.error("--retired-app requires --installed")
    try:
        return finish(args.generated, args.installed, args.retired_app, args.dry_run)
    except (OSError, ValueError, subprocess.CalledProcessError, plistlib.InvalidFileException) as error:
        print(f"Registration cleanup incomplete: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
