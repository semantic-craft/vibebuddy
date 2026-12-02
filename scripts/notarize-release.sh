#!/bin/bash
# Re-signs a built App with Developer ID (hardened runtime, secure timestamp),
# notarizes and staples it, then hands it to package-distribution.sh --release.
# Notary credentials come from a notarytool keychain profile the publisher set up
# (`xcrun notarytool store-credentials`); this script never reads or prints them.
#   bash scripts/notarize-release.sh [--app /absolute/Sonori.app]
# SONORI_NOTARY_PROFILE overrides the profile name (default xw-notary).
set -euo pipefail
cd "$(dirname "$0")/.."
source_app="$PWD/dist/Sonori.app"
if [[ "${1:-}" == --app && $# == 2 ]]; then
  source_app="$2"
elif [[ $# != 0 ]]; then
  echo "Usage: $0 [--app /absolute/Sonori.app]" >&2; exit 2
fi
[[ "$source_app" == /* && -d "$source_app" ]] || { echo 'Expected an absolute App bundle path' >&2; exit 2; }
profile="${SONORI_NOTARY_PROFILE:-xw-notary}"
identity=$(security find-identity -v -p codesigning | sed -nE 's/.*"(Developer ID Application: [^"]+)".*/\1/p' | head -1)
[[ -n "$identity" ]] || { echo 'No Developer ID Application identity in the keychain.' >&2; exit 2; }

work="$PWD/dist/notarize"
run_cleanup_app_registrations() {
  local bin="${CLEANUP_APP_REGISTRATIONS:-}"
  if [[ -z "$bin" ]] && command -v cleanup-app-registrations >/dev/null 2>&1; then
    bin="$(command -v cleanup-app-registrations)"
  elif [[ -z "$bin" && -x "${HOME:-}/.local/bin/cleanup-app-registrations" ]]; then
    bin="${HOME}/.local/bin/cleanup-app-registrations"
  elif [[ -z "$bin" && -x "${HOME:-}/Projects/agent-home/bin/cleanup-app-registrations" ]]; then
    bin="${HOME}/Projects/agent-home/bin/cleanup-app-registrations"
  elif [[ -z "$bin" && -x "/Volumes/Data/Projects/agent-home/bin/cleanup-app-registrations" ]]; then
    bin="/Volumes/Data/Projects/agent-home/bin/cleanup-app-registrations"
  fi
  if [[ -n "$bin" && -x "$bin" ]]; then
    "$bin" "$@"
  elif [[ -f "${HOME:-}/Projects/agent-home/lib/cleanup_app_registrations.py" ]]; then
    python3 -B "${HOME}/Projects/agent-home/lib/cleanup_app_registrations.py" "$@"
  else
    echo "error: cleanup-app-registrations not found on PATH or ~/.local/bin" >&2
    return 1
  fi
}
run_cleanup_app_registrations --remove "$work"
mkdir -p "$work"
app="$work/Sonori.app"
ditto "$source_app" "$app"
codesign --force --options runtime --timestamp --sign "$identity" "$app"
codesign --verify --strict "$app"
ditto -c -k --keepParent "$app" "$work/submit.zip"
xcrun notarytool submit "$work/submit.zip" --keychain-profile "$profile" --wait
xcrun stapler staple "$app"
bash scripts/package-distribution.sh --release --app "$app"
