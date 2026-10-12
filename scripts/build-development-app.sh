#!/bin/bash
# Build a local-only App that can load its approved 1Password environment
# when launched by Finder/Dock. The normal distribution bundle is unchanged.
set -euo pipefail
cd "$(dirname "$0")/.."
[[ $# == 1 && "$1" == /* && -f "$1/.envrc" ]] || {
  echo "Usage: bash scripts/build-development-app.sh /absolute/approved/project" >&2
  exit 2
}
project="$1"
direnv_binary=$(command -v direnv)
[[ "$direnv_binary" == /* ]] || exit 2
# Building must not inherit the development key.
env -u XAI_API_KEY bash scripts/build-app.sh
app="$PWD/dist/development/Sonori.app"
mkdir -p "$(dirname "$app")"
# Stage a fresh bundle; stale signed resources must not survive a rebuild.
stage=$(mktemp -d "$PWD/dist/development/stage.XXXXXX")
trap 'rm -rf "$stage"' EXIT
ditto "$PWD/dist/Sonori.app" "$stage/Sonori.app"
contents="$stage/Sonori.app/Contents"
cp scripts/development-launcher.sh "$contents/MacOS/SonoriDevelopmentLauncher"
chmod 755 "$contents/MacOS/SonoriDevelopmentLauncher"
python3 - "$contents" "$project" "$direnv_binary" <<'PY'
import plistlib, sys
from pathlib import Path
contents = Path(sys.argv[1])
config = {"ProjectDirectory": sys.argv[2], "DirenvExecutable": sys.argv[3]}
with (contents / 'Resources/DevelopmentEnvironment.plist').open('wb') as f:
    plistlib.dump(config, f)
p = contents / 'Info.plist'
with p.open('rb') as f:
    info = plistlib.load(f)
info['CFBundleExecutable'] = 'SonoriDevelopmentLauncher'
with p.open('wb') as f:
    plistlib.dump(info, f)
PY
# The original Mach-O is now a nested executable, so drop its old Info.plist
# seal and sign it in that role before sealing the launcher bundle.
codesign --remove-signature "$contents/MacOS/Sonori"
codesign --force --sign - "$contents/MacOS/Sonori"
codesign --force --sign - "$stage/Sonori.app"
codesign --verify --strict "$stage/Sonori.app"
# Only replace the generated development output, never an installed App.
if [[ -d "$app" ]]; then rm -rf "$app"; fi
mv "$stage/Sonori.app" "$app"
printf '%s\n' "$app"
