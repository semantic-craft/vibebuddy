#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
version="${SONORI_VERSION:-0.18.0}"
build="${SONORI_BUILD:-37}"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ && "$build" =~ ^[0-9]+$ ]] || { echo "Invalid version or build" >&2; exit 2; }
cargo build --release -p sonori-host-api
if [[ -n "${FIXTURE_PRODUCTS:-}" ]]; then
  bin_dir="$FIXTURE_PRODUCTS"
else
  bin_dir="$(swift build -c release --package-path platforms/macos --show-bin-path)"
  rm -f "$bin_dir/Sonori"
  swift build -c release --package-path platforms/macos --product Sonori
fi
app_dir="${SONORI_APP_DIR:-$PWD/dist/Sonori.app}"
mkdir -p "$app_dir/Contents/MacOS" "$app_dir/Contents/Resources"
cp "$bin_dir/Sonori" "$app_dir/Contents/MacOS/Sonori"
cp -R "$bin_dir/SonoriMacOS_SonoriMacOS.bundle" "$app_dir/Contents/Resources/"
cat > "$app_dir/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>com.sonori.agentvoice</string>
<key>CFBundleName</key><string>Sonori</string>
<key>CFBundleDisplayName</key><string>Sonori Agent Voice</string>
<key>CFBundleExecutable</key><string>Sonori</string>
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
if [ -d LICENSES ]; then cp -R LICENSES "$app_dir/Contents/Resources/"; fi
if [[ -n "${SONORI_SIGN_IDENTITY:-}" ]]; then
  codesign --force --sign "$(bash scripts/stable-sign-identity.sh)" "$app_dir"
else
  codesign --force --sign - "$app_dir"
fi
codesign --verify --strict "$app_dir"
if [[ -z "${SONORI_APP_DIR:-}" ]] && ! python3 -B scripts/finish-app-registration.py --generated standard; then
  echo "warning: App built and signed; launch-entry cleanup incomplete. Retry registration cleanup after validation." >&2
fi
echo "$app_dir"
