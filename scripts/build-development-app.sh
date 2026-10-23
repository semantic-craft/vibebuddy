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
app="$PWD/dist/development/Sonori.app"
mkdir -p "$(dirname "$app")"
# Stage a fresh bundle; stale signed resources must not survive a rebuild.
stage=$(mktemp -d "$PWD/dist/development/stage.XXXXXX")
cleanup_stage() {
  local status=$?
  trap - EXIT
  if ! python3 "scripts/cleanup_app_registrations.py" --remove "$stage"; then
    echo "cleanup: retained $stage; unregister failed or the build is running" >&2
    [[ "$status" != 0 ]] || status=1
  fi
  exit "$status"
}
trap cleanup_stage EXIT
# Building must not inherit the development key. The development code path
# (1Password/direnv credentials) is compiled in only with -DSONORI_DEVELOPMENT,
# in a separate build directory, so dist/Sonori.app stays release-clean.
SONORI_APP_DIR="$stage/Sonori.app" env -u XAI_API_KEY bash scripts/build-app.sh \
  --build-path .build/development -Xswiftc -DSONORI_DEVELOPMENT
contents="$stage/Sonori.app/Contents"
python3 - "$contents" "$project" "$direnv_binary" <<'PY'
import plistlib, sys
from pathlib import Path
contents = Path(sys.argv[1])
config = {"ProjectDirectory": sys.argv[2], "DirenvExecutable": sys.argv[3]}
with (contents / 'Resources/DevelopmentEnvironment.plist').open('wb') as f:
    plistlib.dump(config, f)
PY
# Sonori stays the bundle executable (no exec launcher): macOS ties the status
# item to the process LaunchServices started. The App reads this config itself.
# Sign with a stable identity so the designated requirement survives rebuilds
# and Keychain "Always Allow" keeps working. Ad hoc (cdhash) changes every build.
codesign --force --sign "$(bash scripts/stable-sign-identity.sh)" "$stage/Sonori.app"
codesign --verify --strict "$stage/Sonori.app"
# Only replace the generated development output, never an installed App.
python3 scripts/cleanup_app_registrations.py --remove "$app"
python3 scripts/cleanup_app_registrations.py "$stage"
mv "$stage/Sonori.app" "$app"
if ! python3 scripts/finish-app-registration.py --generated development; then
  echo "warning: Development App built and signed; launch-entry cleanup incomplete. Retry registration cleanup after validation." >&2
fi
printf '%s\n' "$app"
