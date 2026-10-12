#!/usr/bin/env python3
"""Exercise the actual launcher without reading credentials or launching AppKit."""
import json
import os
from pathlib import Path
import plistlib
import shutil
import subprocess
import tempfile

with tempfile.TemporaryDirectory(prefix="sonori launcher ") as directory:
    root = Path(directory)
    contents = root / "Sonori.app/Contents"
    (contents / "MacOS").mkdir(parents=True)
    (contents / "Resources").mkdir()
    launcher = contents / "MacOS/SonoriDevelopmentLauncher"
    shutil.copyfile(Path(__file__).with_name("development-launcher.sh"), launcher)
    runtime = contents / "MacOS/Sonori"
    runtime.write_text('''#!/bin/bash
[[ ${SONORI_DEVELOPMENT_CREDENTIALS:-} == 1 ]] || exit 20
[[ ${XAI_API_KEY:-} == "$1" ]] || exit 21
[[ "$2" == 'argument with spaces' ]] || exit 22
[[ -z ${DIRENV_DIFF:-} ]] || exit 23
''')
    runtime.chmod(0o755)
    fake = root / "fake direnv"
    config = {"ProjectDirectory": str(root), "DirenvExecutable": str(fake)}
    with (contents / "Resources/DevelopmentEnvironment.plist").open("wb") as f:
        plistlib.dump(config, f)
    environment = dict(os.environ, XAI_API_KEY="stale-inherited", DIRENV_DIFF="stale", SONORI_DEVELOPMENT_CREDENTIALS="0")
    for label, command, expected in [
        ("loaded", "printf 'export XAI_API_KEY=stub-fresh\\n'", "stub-fresh"),
        ("locked-or-unapproved", "exit 1", ""),
        ("missing-key", "exit 0", ""),
    ]:
        fake.write_text('#!/bin/bash\n' + command + '\n')
        fake.chmod(0o755)
        result = subprocess.run(["/bin/bash", str(launcher), expected, "argument with spaces"], env=environment, capture_output=True)
        assert result.returncode == 0, (label, result.returncode)
        assert not result.stdout and not result.stderr, "launcher must not print credential exports"
        print(label + ": passed")
    # Missing project/CLI still starts the UI in managed mode, never Keychain.
    fake.unlink()
    subprocess.run(["/bin/bash", str(launcher), "", "argument with spaces"], env=environment, check=True)
    print("missing-cli: passed")
