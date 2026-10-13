#!/bin/bash
# Offline checks: package-distribution.sh must refuse development bundles before
# signing, packaging or touching dist/. No real App, signing identity or network.
set -euo pipefail
cd "$(dirname "$0")/.."
tmp=$(mktemp -d "${TMPDIR:-/tmp}/sonori-pkgtest.XXXXXX")
trap 'rm -rf "$tmp"' EXIT
fail=0
make_app() { # $1 path, $2 executable text
  mkdir -p "$1/Contents/MacOS" "$1/Contents/Resources"
  printf '%s' "$2" > "$1/Contents/MacOS/Sonori"
}
expect_reject() { # $1 name, $2 app, $3 expected message
  local out
  if out=$(bash scripts/package-distribution.sh --app "$2" 2>&1); then
    echo "FAIL $1: accepted"; fail=1
  elif [[ "$out" != *"$3"* ]]; then
    echo "FAIL $1: wrong reason: $out"; fail=1
  else echo "ok   $1"; fi
}
make_app "$tmp/plist/Sonori.app" "clean"
touch "$tmp/plist/Sonori.app/Contents/Resources/DevelopmentEnvironment.plist"
expect_reject "DevelopmentEnvironment.plist is rejected" "$tmp/plist/Sonori.app" "Local development bundle cannot be distributed"
make_app "$tmp/code/Sonori.app" "x 1Password x"
expect_reject "development credential code is rejected" "$tmp/code/Sonori.app" "development credential code"
exit $fail
