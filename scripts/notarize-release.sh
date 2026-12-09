#!/bin/bash
# Usage: bash scripts/notarize-release.sh [--app /absolute/VibeBuddy.app]
# Uses a notarytool keychain profile (`xcrun notarytool store-credentials`);
# SONORI_NOTARY_PROFILE overrides the default (`xw-notary`).
set -euo pipefail
cd "$(dirname "$0")/.."
source_app="$PWD/dist/VibeBuddy.app"
if [[ "${1:-}" == --app && $# == 2 ]]; then
  source_app="$2"
elif [[ $# != 0 ]]; then
  echo "Usage: $0 [--app /absolute/VibeBuddy.app]" >&2; exit 2
fi
[[ "$source_app" == /* && -d "$source_app" ]] || { echo 'Expected an absolute App bundle path' >&2; exit 2; }
profile="${SONORI_NOTARY_PROFILE:-xw-notary}"

entitlements_dir=""
cleanup_entitlements() {
  if [[ -n "$entitlements_dir" && -d "$entitlements_dir" ]]; then
    rm -rf "$entitlements_dir"
  fi
}
trap cleanup_entitlements EXIT
entitlements_dir="$(mktemp -d "${TMPDIR:-/tmp}/vibebuddy-release-entitlements.XXXXXX")"
entitlements_plist="$entitlements_dir/entitlements.plist"

resolved_tsv="$(python3 -B scripts/resolve-signing.py \
  --identity "${SONORI_NOTARY_SIGN_IDENTITY:-auto-developer-id}" \
  --require-profile \
  --write-entitlements "$entitlements_plist" \
  --format tsv)"
identity="${resolved_tsv%%$'\t'*}"
rest="${resolved_tsv#*$'\t'}"
identity_sha1="${rest%%$'\t'*}"
rest="${rest#*$'\t'}"
profile_match="${rest%%$'\t'*}"
[[ -n "$identity" && -n "$identity_sha1" && -n "$profile_match" && -f "$profile_match" && -s "$entitlements_plist" ]] || {
  echo 'No Developer ID Application identity with matching Direct provisioning profile.' >&2
  exit 2
}
[[ "$identity" == "Developer ID Application:"* ]] || {
  echo "Release notarization requires a Developer ID Application identity, got: $identity" >&2
  exit 2
}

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

verify_release_entitlements() {
  local target="$1"
  codesign --verify --strict "$target"
  codesign -d --entitlements :- "$target" 2>/dev/null | python3 -B -c '
import plistlib, sys

target = sys.argv[1]
raw = sys.stdin.buffer.read()
xml_start = raw.find(b"<?xml")
payload = raw[xml_start:] if xml_start != -1 else raw
try:
    ent = plistlib.loads(payload)
except Exception as error:
    print(f"Unable to parse XML entitlements on {target}: {error}", file=sys.stderr)
    sys.exit(1)
if not isinstance(ent, dict):
    print(f"Entitlements on {target} is not a plist dictionary", file=sys.stderr)
    sys.exit(1)
containers = ent.get("com.apple.developer.icloud-container-identifiers")
services = ent.get("com.apple.developer.icloud-services")
env = ent.get("com.apple.developer.icloud-container-environment")
keychain = ent.get("keychain-access-groups")
errors = []
if not isinstance(containers, list) or "iCloud.com.vibebuddy.app" not in containers:
    errors.append("com.apple.developer.icloud-container-identifiers missing iCloud.com.vibebuddy.app")
if not isinstance(services, list) or "CloudKit" not in services:
    errors.append("com.apple.developer.icloud-services missing CloudKit")
if env != "Production":
    errors.append(f"com.apple.developer.icloud-container-environment={env!r} (expected Production)")
if not isinstance(keychain, list) or not any(isinstance(item, str) and item for item in keychain):
    errors.append("keychain-access-groups empty or missing")
if errors:
    joined = "; ".join(errors)
    print(f"Invalid entitlements on {target}: {joined}", file=sys.stderr)
    sys.exit(1)
' "$target"
}

run_cleanup_app_registrations --remove "$work"
mkdir -p "$work"
app="$work/VibeBuddy.app"
ditto "$source_app" "$app"
rm -f "$app/Contents/embedded.provisionprofile"
cp "$profile_match" "$app/Contents/embedded.provisionprofile"
codesign --force --options runtime --timestamp --entitlements "$entitlements_plist" --sign "$identity_sha1" "$app"
verify_release_entitlements "$app"
ditto -c -k --keepParent "$app" "$work/submit.zip"
xcrun notarytool submit "$work/submit.zip" --keychain-profile "$profile" --wait
xcrun stapler staple "$app"
verify_release_entitlements "$app"
bash scripts/package-distribution.sh --release --app "$app"
