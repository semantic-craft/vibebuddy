#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
version="${SONORI_VERSION:-2.0.0}"
build="${SONORI_BUILD:-75}"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ && "$build" =~ ^[0-9]+$ ]] || { echo "Invalid version or build" >&2; exit 2; }
cargo build --release -p sonori-host-api
if [[ -n "${FIXTURE_PRODUCTS:-}" ]]; then
  bin_dir="$FIXTURE_PRODUCTS"
else
  bin_dir="$(swift build -c release --package-path platforms/macos --show-bin-path)"
  rm -f "$bin_dir/Sonori"
  swift build -c release --package-path platforms/macos --product Sonori
fi
app_dir="${SONORI_APP_DIR:-$PWD/dist/VibeBuddy.app}"
mkdir -p "$app_dir/Contents/MacOS" "$app_dir/Contents/Resources"
cp "$bin_dir/Sonori" "$app_dir/Contents/MacOS/VibeBuddy"
rm -f "$app_dir/Contents/MacOS/Sonori"
rm -rf "$app_dir/Contents/Resources/SonoriMacOS_SonoriMacOS.bundle"
cp -R "$bin_dir/SonoriMacOS_SonoriMacOS.bundle" "$app_dir/Contents/Resources/"
cat > "$app_dir/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>com.vibebuddy.mac</string>
<key>CFBundleName</key><string>VibeBuddy</string>
<key>CFBundleDisplayName</key><string>VibeBuddy</string>
<key>CFBundleExecutable</key><string>VibeBuddy</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$build</string>
<key>LSMinimumSystemVersion</key><string>14.0</string>
<key>CFBundleIconFile</key><string>AppIcon</string>
<key>LSUIElement</key><true/>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
if [ -f Resources/AppIcon.icns ]; then cp Resources/AppIcon.icns "$app_dir/Contents/Resources/AppIcon.icns"; fi
cp LICENSE "$app_dir/Contents/Resources/LICENSE"
rm -f "$app_dir/Contents/embedded.provisionprofile"

entitlements_dir=""
cleanup_entitlements() {
  if [[ -n "$entitlements_dir" && -d "$entitlements_dir" ]]; then
    rm -rf "$entitlements_dir"
  fi
}
trap cleanup_entitlements EXIT

if [[ -n "${SONORI_SIGN_IDENTITY:-}" ]]; then
  entitlements_dir="$(mktemp -d "${TMPDIR:-/tmp}/vibebuddy-entitlements.XXXXXX")"
  entitlements_plist="$entitlements_dir/entitlements.plist"
  resolved_tsv="$(python3 -B scripts/resolve-signing.py --identity "$SONORI_SIGN_IDENTITY" --write-entitlements "$entitlements_plist" --format tsv)"
  sign_identity_name="${resolved_tsv%%$'\t'*}"
  rest="${resolved_tsv#*$'\t'}"
  sign_identity_sha1="${rest%%$'\t'*}"
  rest="${rest#*$'\t'}"
  profile_match="${rest%%$'\t'*}"
  rest="${rest#*$'\t'}"
  team_id="${rest%%$'\t'*}"

  if [[ -n "$profile_match" && -f "$profile_match" && -n "$team_id" && -s "$entitlements_plist" ]]; then
    cp "$profile_match" "$app_dir/Contents/embedded.provisionprofile"
    if [[ "$sign_identity_name" == "Developer ID Application:"* ]]; then
      codesign --force --options runtime --timestamp --entitlements "$entitlements_plist" --sign "$sign_identity_sha1" "$app_dir"
    else
      codesign --force --entitlements "$entitlements_plist" --sign "$sign_identity_sha1" "$app_dir"
    fi
  else
    codesign --force --sign "$sign_identity_sha1" "$app_dir"
  fi
else
  codesign --force --sign - "$app_dir"
fi
codesign --verify --strict "$app_dir"
if [[ -z "${SONORI_APP_DIR:-}" ]] && ! python3 -B scripts/finish-app-registration.py --generated standard; then
  echo "warning: App built and signed; launch-entry cleanup incomplete. Retry registration cleanup after validation." >&2
fi
echo "$app_dir"
