#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
mode=preview
app="$PWD/dist/VibeBuddy.app"
if [[ "${1:-}" == --release ]]; then
  mode=release; shift
fi
if [[ "${1:-}" == --app && $# == 2 ]]; then
  app="$2"
elif [[ $# == 0 && "$mode" == preview ]]; then
  bash scripts/build-app.sh
else
  echo "Usage: $0 [--app /absolute/VibeBuddy.app] | --release --app /absolute/notarized/VibeBuddy.app" >&2
  exit 2
fi
[[ "$app" == /* && -d "$app" ]] || { echo 'Expected an absolute App bundle path' >&2; exit 2; }
[[ ! -e "$app/Contents/Resources/DevelopmentEnvironment.plist" ]] || {
  echo 'Local development bundle cannot be distributed. Build the normal App first.' >&2
  exit 2
}
# Development code (1Password/with-secrets credentials) must not be compiled in.
if /usr/bin/strings "$app/Contents/MacOS/VibeBuddy" | /usr/bin/grep -Eq '1Password|DevelopmentEnvironment|SONORI_DEVELOPMENT_CREDENTIALS'; then
  echo 'Bundle executable contains development credential code. Build with scripts/build-app.sh.' >&2
  exit 2
fi
plist="$app/Contents/Info.plist"
identity=$(/usr/libexec/PlistBuddy -c 'Print CFBundleIdentifier' "$plist")
version=$(/usr/libexec/PlistBuddy -c 'Print CFBundleShortVersionString' "$plist")
[[ "$identity" == com.vibebuddy.mac && "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo 'Unexpected bundle identity/version' >&2; exit 2; }
codesign --verify --strict "$app"
architecture=$(lipo -archs "$app/Contents/MacOS/VibeBuddy" | tr ' ' '-')
[[ "$architecture" =~ ^(arm64|x86_64|arm64-x86_64|x86_64-arm64)$ ]] || exit 2
# No development checkout, package manager or private library is required at runtime.
while IFS= read -r dependency; do
  case "$dependency" in /System/Library/*|/usr/lib/*|@rpath/libswift*) ;;
    *) echo "Unsupported runtime dependency: $dependency" >&2; exit 1;;
  esac
done < <(otool -L "$app/Contents/MacOS/VibeBuddy" | tail -n +2 | awk '{print $1}')
if [[ "$mode" == release ]]; then
  # Capture first: grep -q exits on the first match and, under pipefail, codesign's SIGPIPE fails the pipeline.
  signature=$(codesign -dv --verbose=4 "$app" 2>&1)
  if ! /usr/bin/grep -q '^Authority=Developer ID Application:' <<<"$signature"; then
    echo 'Release requires a Developer ID Application signature; preview bundle rejected.' >&2
    exit 1
  fi
  xcrun stapler validate "$app"
  spctl --assess --type execute "$app"
fi
stage=$(mktemp -d "${TMPDIR:-/tmp}/sonori-package.XXXXXX")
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

cleanup_stage() {
  local status=$?
  trap - EXIT
  if ! run_cleanup_app_registrations --remove "$stage"; then
    echo "cleanup: retained $stage; unregister failed or the build is running" >&2
    [[ "$status" != 0 ]] || status=1
  fi
  exit "$status"
}
trap cleanup_stage EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
package="VibeBuddy-$version-$architecture-$mode"
mkdir -p "$stage/$package" dist
# ditto preserves the signed bundle and its resource metadata.
ditto "$app" "$stage/$package/VibeBuddy.app"
cp docs/INSTALL.md "$stage/$package/安装与卸载说明.md"
printf '版本: %s\n架构: %s\n类型: %s\n' "$version" "$architecture" "$mode" > "$stage/$package/构建状态.txt"
if [[ "$mode" == preview ]]; then
  printf '未作为 Developer ID 签名、公证发行版验收；不保证通过 Gatekeeper。\n' >> "$stage/$package/构建状态.txt"
else
  printf 'Developer ID、stapler 与 Gatekeeper 本机检查通过；跨账号验收见发布记录。\n' >> "$stage/$package/构建状态.txt"
fi
ditto -c -k --sequesterRsrc --keepParent "$stage/$package" "$PWD/dist/$package.zip"
(cd dist && shasum -a 256 "$package.zip" > "$package.zip.sha256")
printf '%s\n' "$PWD/dist/$package.zip"
